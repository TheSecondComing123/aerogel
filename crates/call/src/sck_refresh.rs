//! Default-off bounded static refresh policy. No capture, timer, or network.
//! The caller serializes this state with the publication lease and generation gate.
#![allow(dead_code)]
use std::time::Duration;

#[cfg(all(target_os = "macos", feature = "sck-proof"))]
#[path = "sck_refresh_copy.rs"]
mod copy;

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
    first_copy_ready: bool,
    track: Option<String>,
    static_now: bool,
    pending: bool,
    last_attempt: Option<Duration>,
}

impl<T> Refresh<T> {
    pub(super) fn new(id: u64) -> Self {
        Self { id, open: true, latest_seq: None, owned: None, first_copy_ready: false, track: None,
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
        self.first_copy_ready = true;
        true
    }

    pub(super) fn idle(&mut self, id: u64) {
        if self.open && self.id == id { self.static_now = true; }
    }

    /// Called only AFTER successful, currently authorized publication (and
    /// unmute authorization). The RTC track id stays stable across republish.
    /// Do not call with a stale SID or on merely creating NativeVideoSource.
    pub(super) fn publication_ack(&mut self, id: u64, stable_track: &str) -> bool {
        if !self.open || id != self.id || stable_track.is_empty() || self.track.is_some() || !self.first_copy_ready {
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

    /// Revocation releases the cache immediately; no stale track event or
    /// completion may recreate it. A later selection constructs a new instance.
    pub(super) fn revoke(&mut self, id: u64) {
        if id != self.id { return; }
        self.open = false;
        self.owned.take();
        self.first_copy_ready = false;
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
}
