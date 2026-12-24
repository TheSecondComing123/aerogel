//! Default-off bounded static refresh policy. No capture, timer, or network.
//! The caller serializes this state with the publication lease and generation gate.
#![allow(dead_code)]
use std::time::Duration;
use std::sync::{Mutex, atomic::{AtomicU64, Ordering}};

#[cfg(all(target_os = "macos", feature = "sck-proof"))]
#[path = "sck_refresh_copy.rs"]
pub(super) mod copy;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Status { Started, Complete, Idle, Terminal, Unknown }

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Decision { Frame, Idle, Revoke, Ignore }

/// Apple's sample only treats Complete as a new frame. Started is a stream
/// status, not proof a safe image is present. Explicitly reject it for now;
/// measure on a real still screen whether Complete follows. Idle has no IOSurface.
pub(super) fn classify(status: Status, data_ready: bool, validated_payload: bool) -> Decision {
    match status {
        Status::Complete if data_ready && validated_payload => Decision::Frame,
        Status::Idle => Decision::Idle,
        Status::Terminal => Decision::Revoke,
        _ => Decision::Ignore,
    }
}

const REFRESH: Duration = Duration::from_secs(1);

/// Callback-side watermark, independent of mailbox admission. A Complete that
/// loses the mailbox race is still newer than the cached image. The callback
/// writes no pixels and takes no lock here. Idle identifies the exact latest
/// sequence, not just a boolean that can leak across an update.
pub(super) struct Signals {
    id: u64,
    seq: AtomicU64,
    idle_seq: AtomicU64,
    uncertain_through: AtomicU64,
    cue: Mutex<TrackCue>,
}

#[derive(Default)]
struct TrackCue {
    track: Option<String>,
    subscribed: bool,
}

impl Signals {
    pub(super) fn new(id: u64) -> Self {
        Self { id, seq: AtomicU64::new(0), idle_seq: AtomicU64::new(0), uncertain_through: AtomicU64::new(0), cue: Mutex::new(TrackCue::default()) }
    }

    pub(super) fn complete(&self, id: u64) -> Option<u64> {
        if id != self.id { return None; }
        Some(self.seq.fetch_add(1, Ordering::AcqRel) + 1)
    }

    pub(super) fn idle(&self, id: u64) {
        if id == self.id { self.idle_seq.store(self.seq.load(Ordering::Acquire), Ordering::Release); }
    }

    pub(super) fn current(&self, id: u64, seq: u64) -> bool {
        id == self.id && seq != 0 && self.seq.load(Ordering::Acquire) == seq
    }

    /// Quarantine earlier queued originals after a malformed or unknown
    /// observation. Unlike the exact replay watermark, this does NOT move
    /// on valid Complete callbacks: motion may legitimately outrun the worker.
    pub(super) fn quarantine(&self, id: u64, seq: u64) {
        if id == self.id { self.uncertain_through.fetch_max(seq, Ordering::AcqRel); }
    }

    pub(super) fn may_submit(&self, id: u64, seq: u64) -> bool {
        id == self.id && seq != 0 && seq > self.uncertain_through.load(Ordering::Acquire)
    }

    /// Only the explicit, currently authorized SDK grant may post this.
    pub(super) fn grant(&self, id: u64, track: &str) {
        if id != self.id || track.is_empty() { return; }
        let mut cue = self.cue.lock().unwrap();
        if cue.track.is_none() { cue.track = Some(track.to_owned()); }
    }

    pub(super) fn subscriber(&self, id: u64, track: &str) {
        if id != self.id { return; }
        let mut cue = self.cue.lock().unwrap();
        if cue.track.as_deref() == Some(track) { cue.subscribed = true; }
    }

    /// Run exclusively on the ingress worker. Ordering latest before cache
    /// install/replay catches newer callbacks, including dropped ones.
    pub(super) fn sync<T>(&self, refresh: &mut Refresh<T>) {
        let seq = self.seq.load(Ordering::Acquire);
        if seq != 0 {
            refresh.complete(self.id, seq);
            if self.idle_seq.load(Ordering::Acquire) == seq { refresh.idle(self.id); }
        }
        let mut cue = self.cue.lock().unwrap();
        if let Some(track) = &cue.track {
            refresh.publication_ack(self.id, track);
            if cue.subscribed {
                refresh.subscriber(self.id, track);
                cue.subscribed = false;
            }
        }
    }
}


/// Store only a separately owned copy of the latest admitted frame. No SCK
/// surface may be retained here. T is an independent copy created by the
/// isolated native copy helper, not a borrowed sample-image reference.
///
/// One generation, one stable publication identity, one cached picture, one
/// pending refresh. Host MUST serialize submit with its revocation gate.
pub(super) struct Refresh<T> {
    id: u64,
    open: bool,
    latest_seq: Option<u64>,
    owned: Option<T>,
    first_frame_ready: bool,
    track: Option<String>,
    static_now: bool,
    pending: bool,
    last_attempt: Option<Duration>,
}

impl<T> Refresh<T> {
    pub(super) fn new(id: u64) -> Self {
        Self { id, open: true, latest_seq: None, owned: None, first_frame_ready: false, track: None,
            static_now: false, pending: false, last_attempt: None }
    }

    /// Call for EVERY new validated Complete callback, even when mailbox busy
    /// and the frame will be dropped. Old cache must not be offered as current.
    /// Copy outside this transition; install only if frame is still newest.
    pub(super) fn complete(&mut self, id: u64, seq: u64) -> bool {
        if !self.open || self.id != id || self.latest_seq.is_some_and(|previous| seq <= previous) { return false; }
        self.latest_seq = Some(seq);
        self.owned.take();
        self.static_now = false;
        true
    }

    /// Takes a separately owned surface. A newer callback can invalidate a
    /// copy still in progress. On copy failure do not reinstall older image.
    pub(super) fn install_copy(&mut self, id: u64, seq: u64, copy: T) -> bool {
        if !self.open || self.id != id || self.latest_seq != Some(seq) { return false; }
        self.owned = Some(copy);
        self.first_frame_ready = true;
        true
    }

    pub(super) fn idle(&mut self, id: u64) {
        if self.open && self.id == id { self.static_now = true; }
    }

    /// Called only AFTER successful, currently authorized publication (and
    /// unmute authorization). The RTC track id stays stable across republish.
    /// Do not call with a stale SID or on merely creating NativeVideoSource.
    pub(super) fn publication_ack(&mut self, id: u64, stable_track: &str) -> bool {
        if !self.open || id != self.id || stable_track.is_empty() || self.track.is_some() || !self.first_frame_ready {
            return false;
        }
        self.track = Some(stable_track.to_owned());
        self.pending = true;
        true
    }

    /// Use matching SDK LocalTrackSubscribed. Duplicate notifications collapse.
    pub(super) fn subscriber(&mut self, id: u64, stable_track: &str) {
        if self.matches(id, stable_track) { self.pending = true; }
    }

    fn matches(&self, id: u64, track: &str) -> bool {
        self.open && self.id == id && self.track.as_deref() == Some(track)
    }

    /// Replay under the synchronous publisher/generation gate, not an async
    /// detached snapshot. At most 1 attempt/second even if adapter drops.
    /// First authorized publication ack attempts immediately. Idle keeps rare
    /// refresh eligible for a later subscriber/PLI; moving frames flow normally.
    /// A fresh native capture timestamp must be generated on replay; optical
    /// age/PTS of copied content remains original and is NOT a new acquisition.
    pub(super) fn refresh(&mut self, id: u64, stable_track: &str, now: Duration,
        submit: impl FnOnce(&T) -> bool) -> bool {
        if !self.matches(id, stable_track) || !(self.pending || self.static_now) ||
            self.last_attempt.is_some_and(|t| now.saturating_sub(t) < REFRESH) {
            return false;
        }
        let Some(frame) = &self.owned else { return false };
        self.last_attempt = Some(now);
        self.pending = !submit(frame); // false means adapter did not forward, retry later
        true // attempt, not proof encoder or browser decoded
    }

    /// A validated original native frame reached the synchronous source
    /// handoff. This permits publication even if the static copy failed or
    /// was superseded; replay still requires a separately owned current copy.
    pub(super) fn fresh_handoff(&mut self, id: u64) {
        if self.open && self.id == id { self.first_frame_ready = true; }
    }

    /// Keep the latest watermark check at the actual handoff boundary.
    /// The source gate must additionally be active. A Complete racing after
    /// this check is an update after the handoff linearization point.
    pub(super) fn refresh_signaled(&mut self, signals: &Signals, now: Duration,
        submit: impl FnOnce(u64, &T) -> bool) -> bool {
        signals.sync(self);
        let Some(seq) = self.latest_seq else { return false };
        let Some(track) = self.track.clone() else { return false };
        let id = self.id;
        if !signals.current(id, seq) { return false; }
        self.refresh(id, &track, now, |copy| signals.current(id, seq) && submit(seq, copy))
    }

    /// Revocation releases the cache immediately; no stale track event or
    /// completion may recreate it. A later selection constructs a new instance.
    pub(super) fn revoke(&mut self, id: u64) {
        if id != self.id { return; }
        self.open = false;
        self.owned.take();
        self.first_frame_ready = false;
        self.track.take();
        self.pending = false;
        self.static_now = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sec(n: u64) -> Duration { Duration::from_secs(n) }

    #[test]
    fn uncertainty_blocks_earlier_queued_originals_but_not_normal_newer_motion() {
        let signals = Signals::new(7);
        let first = signals.complete(7).unwrap();
        let ambiguous = signals.complete(7).unwrap();
        assert!(signals.may_submit(7,first)); // valid motion may coalesce
        assert!(!signals.current(7,first)); // stricter cache/replay watermark
        signals.quarantine(7,ambiguous);
        assert!(!signals.may_submit(7,first));
        assert!(!signals.may_submit(7,ambiguous));
        let next = signals.complete(7).unwrap();
        let latest = signals.complete(7).unwrap();
        assert!(signals.may_submit(7,next) && signals.may_submit(7,latest));
        signals.quarantine(7,next);
        signals.quarantine(7,first); // late invalid observation cannot lower floor
        signals.quarantine(99,latest);
        assert!(!signals.may_submit(7,next) && signals.may_submit(7,latest));
    }

    #[test]
    fn status_never_treats_started_or_invalid_complete_as_frame() {
        assert_eq!(classify(Status::Started,true,true),Decision::Ignore);
        assert_eq!(classify(Status::Complete,false,true),Decision::Ignore);
        assert_eq!(classify(Status::Complete,true,false),Decision::Ignore);
        assert_eq!(classify(Status::Complete,true,true),Decision::Frame);
        assert_eq!(classify(Status::Idle,false,false),Decision::Idle);
        assert_eq!(classify(Status::Terminal,false,false),Decision::Revoke);
        assert_eq!(classify(Status::Unknown,true,true),Decision::Ignore);
    }

    #[test]
    fn still_first_picture_replays_only_after_publication_ack() {
        let mut c = Refresh::new(7);
        assert!(c.complete(7,1) && c.install_copy(7,1,42));
        c.idle(7);
        assert!(!c.refresh(7,"stable",sec(0),|_| panic!()));
        assert!(c.publication_ack(7,"stable"));
        assert!(c.refresh(7,"stable",sec(0),|v| { assert_eq!(*v,42); true }));
        assert!(!c.refresh(7,"stable",Duration::from_millis(999),|_| panic!()));
        c.subscriber(7,"stable");
        assert!(c.refresh(7,"stable",sec(1),|v| { assert_eq!(*v,42); true }));
    }

    #[test]
    fn publication_ack_during_newer_copy_waits_without_replaying_old_pixels() {
        let mut c = Refresh::new(1);
        assert!(!c.publication_ack(1,"a")); // first independently owned image is required
        c.complete(1,1); c.install_copy(1,1,1);
        c.complete(1,2);
        assert!(c.publication_ack(1,"a")); // first image existed when publishing began
        assert!(!c.refresh(1,"a",sec(0),|_| panic!()));
        assert!(c.install_copy(1,2,2));
        assert!(c.refresh(1,"a",sec(0),|v| { assert_eq!(*v,2); true }));
    }

    #[test]
    fn adapter_drop_retries_boundedly_even_before_idle() {
        let mut c = Refresh::new(1);
        c.complete(1,1); c.install_copy(1,1,0);
        assert!(c.publication_ack(1,"a"));
        assert!(c.refresh(1,"a",sec(0),|_| false));
        assert!(!c.refresh(1,"a",Duration::from_millis(10),|_| panic!()));
        assert!(c.refresh(1,"a",sec(1),|_| true));
        assert!(!c.refresh(1,"a",sec(2),|_| panic!()));
    }

    #[test]
    fn newer_frame_invalidates_not_copied_old_cache_and_stale_copy() {
        let mut c = Refresh::new(1);
        c.complete(1,1); c.install_copy(1,1,1); c.publication_ack(1,"a");
        assert!(c.complete(1,2));
        assert!(!c.install_copy(1,1,9));
        c.idle(1);
        assert!(!c.refresh(1,"a",sec(3),|_| panic!("stale picture")));
        assert!(c.complete(1,3) && c.install_copy(1,3,3));
        c.idle(1);
        assert!(c.refresh(1,"a",sec(3),|p| { assert_eq!(*p,3); true }));
    }

    #[test]
    fn revoke_drops_owned_picture_and_blocks_late_callbacks_and_track_events() {
        use std::sync::Arc;
        let mut c = Refresh::new(4);
        let memory = Arc::new(1);
        c.complete(4,1); c.install_copy(4,1,memory.clone());
        assert_eq!(Arc::strong_count(&memory),2);
        assert!(c.publication_ack(4,"a"));
        c.revoke(4);
        assert_eq!(Arc::strong_count(&memory),1);
        assert!(!c.install_copy(4,1,memory.clone()));
        assert!(!c.complete(4,2) && !c.publication_ack(4,"b"));
        c.subscriber(4,"a"); c.idle(4);
        assert!(!c.refresh(4,"a",sec(5),|_| panic!()));
    }

    #[test]
    fn wrong_generation_or_track_never_schedules_refresh() {
        let mut c = Refresh::new(3);
        c.complete(3,1); c.install_copy(3,1,1);
        assert!(!c.publication_ack(2,"a"));
        assert!(c.publication_ack(3,"stable"));
        assert!(c.refresh(3,"stable",sec(0),|_| true));
        c.subscriber(3,"new-sid");
        c.subscriber(2,"stable");
        assert!(!c.refresh(3,"stable",sec(1),|_| panic!()));
    }

    #[test]
    fn watermark_invalidates_dropped_complete_then_idle() {
        let signals = Signals::new(7);
        let mut cache = Refresh::new(7);
        let a = signals.complete(7).unwrap();
        signals.sync(&mut cache);
        assert!(cache.install_copy(7,a,10));
        signals.grant(7,"stable");
        signals.idle(7);
        assert!(cache.refresh_signaled(&signals,sec(0),|_,p| { assert_eq!(*p,10); true }));
        let b = signals.complete(7).unwrap(); // Latest::offer can reject this frame
        signals.idle(7);
        signals.subscriber(7,"stable");
        assert!(!cache.refresh_signaled(&signals,sec(1),|_,_| panic!("must not replay A")));
        assert!(!cache.install_copy(7,a,9));
        assert!(cache.install_copy(7,b,20));
        assert!(cache.refresh_signaled(&signals,sec(1),|_,p| { assert_eq!(*p,20); true }));
    }

    #[test]
    fn signal_generation_and_track_must_match_and_revoke_is_terminal() {
        let signals = Signals::new(7);
        let mut cache = Refresh::new(7);
        assert!(signals.complete(8).is_none());
        let seq = signals.complete(7).unwrap();
        signals.sync(&mut cache);
        assert!(cache.install_copy(7,seq,1));
        signals.grant(8,"wrong");
        assert!(!cache.refresh_signaled(&signals,sec(0),|_,_| panic!()));
        signals.grant(7,"stable");
        assert!(cache.refresh_signaled(&signals,sec(0),|_,_| true));
        signals.subscriber(7,"wrong");
        signals.idle(8);
        assert!(!cache.refresh_signaled(&signals,sec(1),|_,_| panic!()));
        cache.revoke(7);
        signals.subscriber(7,"stable");
        signals.idle(7);
        assert!(!cache.refresh_signaled(&signals,sec(2),|_,_| panic!()));
    }

    #[test]
    fn grant_motion_even_without_independent_copy_but_no_unsafe_replay() {
        let signals = Signals::new(1);
        let mut cache = Refresh::new(1);
        let seq = signals.complete(1).unwrap();
        signals.sync(&mut cache);
        cache.fresh_handoff(1);
        signals.grant(1,"stable");
        signals.idle(1);
        assert!(!cache.refresh_signaled(&signals,sec(0),|_,_| panic!("no owned copy")));
        assert!(cache.install_copy(1,seq,123));
        assert!(cache.refresh_signaled(&signals,sec(0),|n,p| { assert_eq!((n,*p),(seq,123)); true }));
    }
}
