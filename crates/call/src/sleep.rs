// Keeps the Mac awake during a call, and tells how long it slept if it did anyway.
use std::time::Duration;

use objc2::rc::Retained;
use objc2::runtime::{NSObjectProtocol, ProtocolObject};
use objc2_foundation::{NSActivityOptions, NSProcessInfo, ns_string};

/// Keeps the screen on until dropped. Nobody touches anything while they only talk.
pub struct Awake(Retained<ProtocolObject<dyn NSObjectProtocol>>);

impl Awake {
    pub fn start() -> Self {
        let options = NSActivityOptions::UserInitiated | NSActivityOptions::IdleDisplaySleepDisabled;
        Self(NSProcessInfo::processInfo().beginActivityWithOptions_reason(options, ns_string!("in a call")))
    }
}

impl Drop for Awake {
    fn drop(&mut self) {
        unsafe { NSProcessInfo::processInfo().endActivity(&self.0) };
    }
}

/// Instant stands still while the Mac sleeps, so it can't tell.
pub struct Sleep(Duration);

impl Sleep {
    pub fn start() -> Self {
        Self(asleep_since_boot())
    }

    /// How long it slept since we last asked: two short naps aren't one long one.
    pub fn lately(&mut self) -> Duration {
        // Dev only: as if it had slept this many seconds by now.
        #[cfg(feature = "fake-camera")]
        if let Some(seconds) = std::env::var("AEROGEL_FAKE_SLEEP").ok().and_then(|seconds| seconds.parse().ok()) {
            return Duration::from_secs(seconds);
        }
        let asleep = asleep_since_boot();
        asleep.saturating_sub(std::mem::replace(&mut self.0, asleep))
    }
}

fn asleep_since_boot() -> Duration {
    let awake = clock(libc::CLOCK_UPTIME_RAW);
    clock(libc::CLOCK_MONOTONIC_RAW).saturating_sub(awake)
}

fn clock(id: libc::clockid_t) -> Duration {
    let mut time = libc::timespec { tv_sec: 0, tv_nsec: 0 };
    unsafe { libc::clock_gettime(id, &mut time) };
    Duration::new(time.tv_sec as u64, time.tv_nsec as u32)
}
