//! Opt-in developer-harness room host. No caller in the native app.
//! The caller must supply a source approved by Prototype::source_ready.
use std::collections::HashMap;
use std::sync::Arc;

use livekit::e2ee::{E2eeOptions, EncryptionType};
use livekit::e2ee::key_provider::{KeyProvider, KeyProviderOptions};
use livekit::prelude::{LocalTrack, LocalVideoTrack, Room, RoomEvent, RoomOptions, TrackSid, TrackSource};
use livekit::webrtc::{video_source::RtcVideoSource, video_source::native::NativeVideoSource};
use tokio::sync::mpsc;

use super::{control::Mode, dev_options::RunOptions, encoder, latest::Latest, lease::{Action, Book}, publish_options};
use super::Captured;

fn encrypted(room: &Room) -> bool {
    room.e2ee_manager().enabled() && room.e2ee_manager().encryption_type() == EncryptionType::Gcm
}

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

type Gate = Arc<Latest<Captured>>;

pub(super) struct Host {
    room: Arc<Room>,
    runtime: tokio::runtime::Handle,
    book: Book,
    tracks: HashMap<String, LocalVideoTrack>,
    gates: HashMap<String, Gate>,
    tx: mpsc::UnboundedSender<Completion>,
    encoder_probe: Option<encoder::Probe>,
    settings: RunOptions,
}

impl Host {
    pub(super) fn new(room: Arc<Room>, runtime: tokio::runtime::Handle, settings: RunOptions) -> (Self, mpsc::UnboundedReceiver<Completion>) {
        let (tx, rx) = mpsc::unbounded_channel();
        (Self { room, runtime, book: Book::default(), tracks: HashMap::new(), gates: HashMap::new(), tx, encoder_probe: None, settings }, rx)
    }

    /// Owner alone calls this after explicit selection, native start success and first frame.
    /// A rejected begin does not revoke a potentially unrelated current gate; owner stops that selection.
    /// The SDK publication future is detached deliberately: cancelling after AddTrack can leave
    /// server-side state without a local publication. A dropped host triggers fail-closed cleanup.
    pub(super) fn begin(&mut self, generation: u64, source: NativeVideoSource, mode: Mode, gate: Gate) -> Option<String> {
        if !gate.active() || !encrypted(&self.room) { return None; }
        let track = muted_track(source);
        let id = track.rtc_track().id();
        if !self.book.begin(generation, id.clone()) { return None; }
        self.tracks.insert(id.clone(), track.clone());
        self.gates.insert(id.clone(), gate);
        let (room, tx, id_copy) = (self.room.clone(), self.tx.clone(), id.clone());
        let settings = self.settings;
        self.runtime.spawn(async move {
            let publication = room.local_participant().publish_track(LocalTrack::Video(track.clone()), publish_options(mode, settings)).await;
            // Do not unmute here, including on success: owner must grant this exact lease.
            mute(&track);
            let success = publication.as_ref().is_ok_and(|p|
                p.encryption_type() == EncryptionType::Gcm && encrypted(&room));
            if publication.is_ok() && !success {
                // A mismatched publication is never granted, even if the room requested GCM.
                let _ = room.local_participant().unpublish_track(&track.sid()).await;
            }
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
        let sealed = encrypted(&self.room) && self.room.local_participant().track_publications()
            .get(&track.sid()).is_some_and(|p| p.encryption_type() == EncryptionType::Gcm);
        if !sealed { self.leave(); return None; }
        if !gate.active() {
            self.revoke(generation);
            return None;
        }
        if !self.book.grant(generation, id) { return None; }
        track.unmute();
        if !gate.active() || !track.is_enabled() || track.is_muted() {
            // Terminal native event racing this grant: immediately disable and revoke.
            self.revoke(generation);
            return None;
        }
        let gate = Arc::downgrade(&gate);
        self.encoder_probe = Some(encoder::start(&self.runtime, track, generation, self.settings.encoder, self.settings.fec,
            move || gate.upgrade().is_some_and(|gate| gate.active())));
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
        if publication.encryption_type() != EncryptionType::Gcm || !encrypted(&self.room) {
            mute(track);
            return self.leave();
        }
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
                    self.encoder_probe.take();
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

// This transport is owned by the standalone main-thread picker harness.
// Production call::run and its camera/mic paths do not invoke it.
pub(super) enum WorkerCommand {
    Join { url: String, token: String, key: String },
    Begin { generation: u64, source: NativeVideoSource, mode: Mode, gate: Gate },
    Grant { generation: u64, id: String },
    Revoke(u64),
    Leave,
}

#[derive(Debug)]
pub(super) enum WorkerNotice {
    Joined,
    JoinFailed,
    Begin { generation: u64, id: Option<String> },
    Transport(Notice),
    Granted { generation: u64, id: Option<String> },
    Subscribed { generation: u64, id: String },
    Disconnected,
    Closed(bool),
}

pub(super) struct HarnessWorker(mpsc::UnboundedSender<WorkerCommand>);

struct Connected {
    host: Host,
    completions: mpsc::UnboundedReceiver<Completion>,
    events: mpsc::UnboundedReceiver<RoomEvent>,
    events_open: bool,
}

impl HarnessWorker {
    pub(super) fn spawn(runtime: &tokio::runtime::Handle, settings: RunOptions) -> (Self, mpsc::UnboundedReceiver<WorkerNotice>) {
        let (commands, rx) = mpsc::unbounded_channel();
        let (tx, notices) = mpsc::unbounded_channel();
        runtime.spawn(worker(rx, tx, settings));
        (Self(commands), notices)
    }

    pub(super) fn send(&self, command: WorkerCommand) -> bool { self.0.send(command).is_ok() }
}

fn allowed_join(url: &str, token: &str, key: &str) -> bool {
    let port = url.strip_prefix("ws://127.0.0.1:").or_else(|| url.strip_prefix("ws://localhost:"));
    port.and_then(|p| p.parse::<u16>().ok()).is_some_and(|p| p >= 1024)
        && !token.is_empty() && key.len() >= 16
}

/// Same encrypted room settings as the existing app. No platform audio, camera,
/// auto-subscriptions, or join on construction. The harness is loopback-only.
async fn connect(url: String, token: String, key: String, settings: RunOptions) -> Result<Connected, ()> {
    if !allowed_join(&url, &token, &key) { return Err(()); }
    let mut options = RoomOptions::default();
    options.dynacast = true;
    options.auto_subscribe = false;
    options.single_peer_connection = false;
    options.encryption = Some(E2eeOptions {
        encryption_type: EncryptionType::Gcm,
        key_provider: KeyProvider::with_shared_key(KeyProviderOptions::default(), key.into_bytes()),
    });
    let (room, events) = Room::connect(&url, &token, options).await.map_err(|_| ())?;
    if !encrypted(&room) { let _ = room.close().await; return Err(()); }
    let (host, completions) = Host::new(Arc::new(room), tokio::runtime::Handle::current(), settings);
    Ok(Connected { host, completions, events, events_open: true })
}

enum Input {
    Command(Option<WorkerCommand>),
    JoinResult(Result<Connected, ()>),
    Room(Option<RoomEvent>),
    Completion(Option<Completion>),
}

fn report(notices: Vec<Notice>, out: &mpsc::UnboundedSender<WorkerNotice>, ending: &mut bool) -> Option<bool> {
    let mut closed = None;
    for notice in notices {
        match &notice {
            Notice::Closing => *ending = true,
            Notice::Closed(success) => closed = Some(*success),
            _ => {}
        }
        let _ = out.send(WorkerNotice::Transport(notice));
    }
    closed
}

async fn worker(mut commands: mpsc::UnboundedReceiver<WorkerCommand>, out: mpsc::UnboundedSender<WorkerNotice>, settings: RunOptions) {
    let (joins, mut joined) = mpsc::unbounded_channel();
    let mut joining = false;
    let mut ending = false;
    let mut connected: Option<Connected> = None;
    let mut deferred_close=None;
    loop {
        let input = if let Some(c) = &mut connected {
            tokio::select! {
                command = commands.recv(), if !ending => Input::Command(command),
                _ = out.closed(), if !ending => Input::Command(None),
                event = c.events.recv(), if c.events_open => Input::Room(event),
                completion = c.completions.recv() => Input::Completion(completion),
            }
        } else if joining {
            tokio::select! {
                command = commands.recv(), if !ending => Input::Command(command),
                _ = out.closed(), if !ending => Input::Command(None),
                result = joined.recv() => Input::JoinResult(result.unwrap_or(Err(()))),
            }
        } else {
            tokio::select! {
                command = commands.recv() => Input::Command(command),
                _ = out.closed() => Input::Command(None),
            }
        };
        let closed = match input {
            Input::Command(Some(WorkerCommand::Join { url, token, key })) => {
                if joining || connected.is_some() || ending || !allowed_join(&url, &token, &key) {
                    let _ = out.send(WorkerNotice::JoinFailed);
                } else {
                    joining = true;
                    // Do not drop a pending connection future on Leave. Dispose of a late room.
                    let joins = joins.clone();
                    tokio::spawn(async move {
                        if let Err(err) = joins.send(connect(url, token, key, settings).await) {
                            if let Ok(mut room) = err.0 { room.host.leave(); }
                        }
                    });
                }
                None
            }
            Input::JoinResult(result) => {
                joining = false;
                match result {
                    Ok(mut c) if ending => {
                        report(c.host.leave(), &out, &mut ending);
                        connected = Some(c);
                        None
                    }
                    Ok(c) => {
                        connected = Some(c);
                        let _ = out.send(WorkerNotice::Joined);
                        None
                    }
                    Err(()) if ending => Some(true),
                    Err(()) => { let _ = out.send(WorkerNotice::JoinFailed); None }
                }
            }
            Input::Command(Some(WorkerCommand::Begin { generation, source, mode, gate })) => {
                let id = connected.as_mut().and_then(|c| c.host.begin(generation, source, mode, gate));
                let _ = out.send(WorkerNotice::Begin { generation, id });
                None
            }
            Input::Command(Some(WorkerCommand::Grant { generation, id })) => {
                let granted = connected.as_mut().and_then(|c| c.host.grant(generation, &id)).map(|(_, id)| id);
                let _ = out.send(WorkerNotice::Granted { generation, id: granted });
                None
            }
            Input::Command(Some(WorkerCommand::Revoke(generation))) => {
                connected.as_mut().and_then(|c| report(c.host.revoke(generation), &out, &mut ending))
            }
            Input::Command(Some(WorkerCommand::Leave) | None) => {
                ending = true;
                if let Some(c) = &mut connected { report(c.host.leave(), &out, &mut ending) }
                else if joining { None } else { Some(true) }
            }
            Input::Room(Some(RoomEvent::LocalTrackSubscribed { track: LocalTrack::Video(track) })) => {
                let id = track.rtc_track().id();
                let c = connected.as_ref().unwrap();
                if let Some(generation) = c.host.book.generation(&id).filter(|g| c.host.authorized(*g, &id)) {
                    let _ = out.send(WorkerNotice::Subscribed { generation, id });
                }
                None
            }
            Input::Room(Some(RoomEvent::Disconnected { .. }) | None) => {
                let _ = out.send(WorkerNotice::Disconnected);
                let c = connected.as_mut().unwrap();
                c.events_open = false;
                ending = true;
                report(c.host.leave(), &out, &mut ending)
            }
            Input::Room(Some(event)) => {
                let c = connected.as_mut().unwrap();
                report(c.host.room_event(&event), &out, &mut ending)
            }
            Input::Completion(Some(completion)) => {
                let c = connected.as_mut().unwrap();
                report(c.host.completion(completion), &out, &mut ending)
            }
            Input::Completion(None) => {
                // No controller should lose its own completion channel. Fail closed.
                let c = connected.as_mut().unwrap();
                report(c.host.leave(), &out, &mut ending);
                Some(false)
            }
        };
        // Room close may finish while an asynchronous publication is still
        // pending. Deliver its actual outcome before terminal Closed; a
        // fabricated acknowledgment could drop the still-running task.
        if closed.is_some() { deferred_close=closed; }
        if let Some(success) = deferred_close.filter(|_| connected.as_ref().is_none_or(|c| !c.host.book.publishing())) {
            let _ = out.send(WorkerNotice::Closed(success));
            return;
        }
    }
}

#[cfg(test)]
mod harness_tests {
    use super::*;

    #[test]
    fn explicit_loopback_only_and_nonempty_token_and_key() {
        let key = "authorized-dev-key";
        assert!(allowed_join("ws://127.0.0.1:7880", "token", key));
        assert!(allowed_join("ws://localhost:17880", "token", key));
        for url in ["wss://example.com:7880", "ws://localhost.attacker:7880", "ws://127.0.0.1:7880/path", "ws://127.0.0.1:80"] {
            assert!(!allowed_join(url, "token", key));
        }
        assert!(!allowed_join("ws://127.0.0.1:7880", "", key));
        assert!(!allowed_join("ws://127.0.0.1:7880", "token", ""));
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn worker_never_connects_until_join_and_rejects_remote_join() {
        let (worker, mut notices) = HarnessWorker::spawn(&tokio::runtime::Handle::current(), RunOptions::default());
        assert!(notices.try_recv().is_err());
        assert!(worker.send(WorkerCommand::Join {url:"wss://example.com:7880".into(),token:"test".into(),key:"authorized-dev-key".into()}));
        assert!(matches!(notices.recv().await, Some(WorkerNotice::JoinFailed)));
        assert!(worker.send(WorkerCommand::Leave));
        assert!(matches!(notices.recv().await, Some(WorkerNotice::Closed(true))));
    }
}
