//! Compile-only, room-scoped host for the SCK proof. No caller in the native app.
//! The caller must supply a source approved by Prototype::source_ready.
use std::collections::HashMap;
use std::sync::Arc;

use livekit::prelude::{LocalTrack, LocalVideoTrack, Room, RoomEvent, TrackSid, TrackSource};
use livekit::webrtc::{video_source::RtcVideoSource, video_source::native::NativeVideoSource};
use tokio::sync::mpsc;

use super::{control::Mode, latest::Latest, lease::{Action, Book}, publish_options};
use crate::camera::Picture;

fn mute(track: &LocalVideoTrack) {
    track.mute();
    // complete_publish may have raced a prior mute; ensure the RTC track is disabled too.
    track.disable();
}

fn muted_track(source: NativeVideoSource) -> LocalVideoTrack {
    let track = LocalVideoTrack::create_video_track("screen", RtcVideoSource::Native(source));
    mute(&track);
    track
}

#[derive(Debug)]
pub(super) enum Completion {
    Published { id: String, success: bool },
    Removed { id: String, sid: String, success: bool },
    Closed(bool),
}

#[derive(Debug)]
pub(super) enum Notice {
    /// Always reported, even for late success/failure after Stop. Native Control must settle it.
    PublicationFinished { generation: u64, id: String, success: bool },
    Ready { generation: u64, id: String },
    Settled { generation: u64, id: String },
    Closing,
    Closed(bool),
}

type Gate = Arc<Latest<Picture>>;

pub(super) struct Host {
    room: Arc<Room>,
    runtime: tokio::runtime::Handle,
    book: Book,
    tracks: HashMap<String, LocalVideoTrack>,
    gates: HashMap<String, Gate>,
    tx: mpsc::UnboundedSender<Completion>,
}

impl Host {
    pub(super) fn new(room: Arc<Room>, runtime: tokio::runtime::Handle) -> (Self, mpsc::UnboundedReceiver<Completion>) {
        let (tx, rx) = mpsc::unbounded_channel();
        (Self { room, runtime, book: Book::default(), tracks: HashMap::new(), gates: HashMap::new(), tx }, rx)
    }

    /// Owner alone calls this after explicit selection, native start success and first frame.
    /// A rejected begin does not revoke a potentially unrelated current gate; owner stops that selection.
    /// The SDK publication future is detached deliberately: cancelling after AddTrack can leave
    /// server-side state without a local publication. A dropped host triggers fail-closed cleanup.
    pub(super) fn begin(&mut self, generation: u64, source: NativeVideoSource, mode: Mode, gate: Gate) -> Option<String> {
        if !gate.active() { return None; }
        let track = muted_track(source);
        let id = track.rtc_track().id();
        if !self.book.begin(generation, id.clone()) { return None; }
        self.tracks.insert(id.clone(), track.clone());
        self.gates.insert(id.clone(), gate);
        let (room, tx, id_copy) = (self.room.clone(), self.tx.clone(), id.clone());
        self.runtime.spawn(async move {
            let success = room.local_participant().publish_track(LocalTrack::Video(track.clone()), publish_options(mode)).await.is_ok();
            // Do not unmute here, including on success: owner must grant this exact lease.
            mute(&track);
            if tx.send(Completion::Published { id: id_copy, success }).is_err() {
                if success { let _ = room.local_participant().unpublish_track(&track.sid()).await; }
                let _ = room.close().await; // publication error / lost owner is ambiguous
            }
        });
        Some(id)
    }

    /// Called only after Notice::Ready and the native controller also accepts publication.
    /// The returned identity is the static refresh acknowledgement; no hidden restart.
    pub(super) fn grant(&mut self, generation: u64, id: &str) -> Option<(u64, String)> {
        let track = self.tracks.get(id)?.clone();
        let gate = self.gates.get(id)?.clone();
        if self.book.generation(id) != Some(generation) { return None; }
        if !gate.active() {
            self.revoke(generation);
            return None;
        }
        if !self.book.grant(generation, id) { return None; }
        track.unmute();
        if !gate.active() {
            // Terminal native event racing this grant: immediately disable and revoke.
            self.revoke(generation);
            return None;
        }
        Some((generation, id.into()))
    }

    pub(super) fn authorized(&self, generation: u64, id: &str) -> bool {
        self.book.authorized(generation, id) && self.gates.get(id).is_some_and(|gate| gate.active())
    }

    pub(super) fn revoke(&mut self, generation: u64) -> Vec<Notice> {
        let actions = self.book.revoke(generation);
        self.apply(actions)
    }

    pub(super) fn leave(&mut self) -> Vec<Notice> {
        let actions = self.book.leave();
        self.apply(actions)
    }

    /// Route only exact local screen track republish events. SID changes, RTC identity does not.
    pub(super) fn room_event(&mut self, event: &RoomEvent) -> Vec<Notice> {
        let RoomEvent::LocalTrackRepublished { publication, track: LocalTrack::Video(track), .. } = event else { return vec![] };
        if publication.source() != TrackSource::Screenshare { return vec![]; }
        let id = track.rtc_track().id();
        if !self.book.contains(&id) { return vec![]; }
        // Read the same underlying track's current SID, not an older queued event's SID.
        let sid = track.sid().to_string();
        self.tracks.insert(id.clone(), track.clone());
        let mut actions = self.book.republished(&id, sid);
        if self.gates.get(&id).is_some_and(|gate| !gate.active()) {
            if let Some(generation) = self.book.generation(&id) { actions.extend(self.book.revoke(generation)); }
        }
        let notices = self.apply(actions);
        if self.book.settled(&id) { self.tracks.remove(&id); }
        notices
    }

    pub(super) fn completion(&mut self, completion: Completion) -> Vec<Notice> {
        let mut notices = vec![];
        let (id, actions) = match completion {
            Completion::Published { id, success } => {
                if let Some(generation) = self.book.generation(&id) {
                    notices.push(Notice::PublicationFinished { generation, id: id.clone(), success });
                }
                let sid = success.then(|| self.tracks.get(&id).map(|track| track.sid().to_string())).flatten();
                let actions = self.book.published(&id, sid);
                (id, actions)
            }
            Completion::Removed { id, sid, success } => {
                // The SDK may already have changed the underlying track's SID while the
                // republish event is still queued. Reconcile it before interpreting an
                // old unpublish failure as uncertainty about the latest publication.
                let mut actions = vec![];
                if let Some(track) = self.tracks.get(&id) {
                    let latest = track.sid().to_string();
                    if latest != sid { actions.extend(self.book.republished(&id, latest)); }
                }
                actions.extend(self.book.unpublished(&id, &sid, success));
                (id, actions)
            }
            Completion::Closed(ok) => return vec![Notice::Closed(ok)],
        };
        notices.extend(self.apply(actions));
        if self.book.settled(&id) && self.tracks.remove(&id).is_some() {
            // Keep the small ID/SID tombstone in the policy, not a retained video source.
            notices.push(Notice::Settled { generation: self.book.generation(&id).unwrap(), id });
        }
        notices
    }

    fn apply(&mut self, actions: Vec<Action>) -> Vec<Notice> {
        let mut notices = vec![];
        for action in actions {
            match action {
                // Pure policy orders these ahead of Mute, Unpublish and Room close.
                Action::RevokeCapture(id) => {
                    if let Some(gate) = self.gates.remove(&id) { gate.request_stop(); }
                }
                Action::Mute(id) => {
                    if let Some(track) = self.tracks.get(&id) { mute(track); }
                }
                Action::Remove { id, sid } => {
                    let (room, tx) = (self.room.clone(), self.tx.clone());
                    self.runtime.spawn(async move {
                        let success = if let Ok(track_sid) = TrackSid::try_from(sid.clone()) {
                            room.local_participant().unpublish_track(&track_sid).await.is_ok()
                        } else { false };
                        if tx.send(Completion::Removed { id, sid, success }).is_err() && !success {
                            let _ = room.close().await;
                        }
                    });
                }
                Action::Ready { generation, id } => notices.push(Notice::Ready { generation, id }),
                Action::Close => {
                    notices.push(Notice::Closing);
                    let (room, tx) = (self.room.clone(), self.tx.clone());
                    self.runtime.spawn(async move {
                        let success = room.close().await.is_ok();
                        let _ = tx.send(Completion::Closed(success));
                    });
                }
            }
        }
        notices
    }
}

impl Drop for Host {
    fn drop(&mut self) {
        // Room-scoped owner only; unexpected teardown must not leave capture running.
        if !self.tracks.is_empty() || !self.gates.is_empty() { self.leave(); }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use livekit::webrtc::video_source::VideoResolution;

    #[tokio::test(flavor = "multi_thread")]
    async fn prepared_local_track_is_muted_without_publishing_or_connecting() {
        let source = NativeVideoSource::new(VideoResolution { width: 64, height: 64 }, true);
        let track = muted_track(source);
        let clone = track.clone();
        assert!(track.is_muted());
        assert!(!track.is_enabled());
        assert_eq!(track.rtc_track().id(), clone.rtc_track().id());
        assert!(!track.rtc_track().id().is_empty());
    }
}
