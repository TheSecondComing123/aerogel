//! Bounded, payload-free timings for the opt-in native developer probe.
//! All samples are monotonic host time, not camera/display PTS. Each write is
//! fixed-size and nonblocking; formatting happens only when status is requested.
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::time::{Duration, Instant};

// Inclusive upper bounds in microseconds, with one overflow bucket.
// Distinguishes sub-ms handoff costs and periods around 30/60 fps.
const US_BOUNDS: [u64; 15] = [
    100, 250, 500, 1_000, 2_000, 4_000, 8_000, 12_000, 16_667, 20_000,
    33_334, 50_000, 100_000, 250_000, 1_000_000,
];
const BUCKETS: usize = US_BOUNDS.len() + 1;

#[derive(Default)]
struct Timing {
    bins: [AtomicU64; BUCKETS],
    max_us: AtomicU64,
}

impl Timing {
    fn record(&self, elapsed: Duration) {
        let us = elapsed.as_nanos().div_ceil(1_000).min(u64::MAX as u128) as u64;
        let i = US_BOUNDS.partition_point(|&upper| us > upper);
        self.max_us.fetch_max(us, Relaxed);
        self.bins[i].fetch_add(1, Relaxed);
    }

    fn snapshot(&self) -> TimingSnapshot {
        let bins = std::array::from_fn(|i| self.bins[i].load(Relaxed));
        TimingSnapshot { bins, max_us: self.max_us.load(Relaxed) }
    }
}

struct TimingSnapshot {
    bins: [u64; BUCKETS],
    max_us: u64,
}

impl TimingSnapshot {
    fn count(&self) -> u64 { self.bins.iter().sum() }

    // Return a conservative inclusive upper bound; the last bucket is open.
    fn percentile_upper(&self, percentile: u64) -> Option<Option<u64>> {
        let count = self.count();
        if count == 0 { return None; }
        let rank = ((count as u128 * percentile as u128 + 99) / 100).max(1);
        let mut total = 0;
        for (i, n) in self.bins.iter().enumerate() {
            total += *n as u128;
            if total >= rank { return Some(US_BOUNDS.get(i).copied()); }
        }
        None
    }
}

impl std::fmt::Display for TimingSnapshot {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let upper = |p| match self.percentile_upper(p) {
            None => "n/a".into(),
            Some(None) => format!(">{}", US_BOUNDS.last().unwrap()),
            Some(Some(n)) => n.to_string(),
        };
        write!(f, "n={} p50_upper_us={} p95_upper_us={} max_us={}",
            self.count(), upper(50), upper(95),
            if self.count() == 0 { "n/a".into() } else { self.max_us.to_string() })
    }
}

// Timestamps are relative to this session only. Zero denotes no complete
// callback; encode real offset as ns+1, so the first event may occur at zero.
pub(super) struct Timings {
    origin: Instant,
    first_complete: AtomicU64,
    last_complete: AtomicU64,
    complete_interval: Timing,
    mailbox_wait: Timing,
    callback_to_sdk: Timing,
    sdk_call: Timing,
    cache_copy: Timing,
}

impl Default for Timings {
    fn default() -> Self { Self::new_at(Instant::now()) }
}

impl Timings {
    fn new_at(origin: Instant) -> Self {
        Self {
            origin, first_complete: AtomicU64::new(0), last_complete: AtomicU64::new(0),
            complete_interval: Timing::default(), mailbox_wait: Timing::default(),
            callback_to_sdk: Timing::default(), sdk_call: Timing::default(), cache_copy: Timing::default(),
        }
    }

    fn offset_ns(&self, at: Instant) -> u64 {
        at.saturating_duration_since(self.origin).as_nanos().min((u64::MAX-1) as u128) as u64
    }

    /// Call only from the serial SCStream sample queue for valid-sample Complete.
    pub(super) fn complete(&self, at: Instant) {
        let tick = self.offset_ns(at) + 1;
        let old = self.last_complete.swap(tick, Relaxed);
        if old == 0 {
            self.first_complete.store(tick, Relaxed);
        } else if let Some(interval) = tick.checked_sub(old) {
            self.complete_interval.record(Duration::from_nanos(interval));
        }
    }

    pub(super) fn handoff(&self, at: Instant, received: Instant) {
        self.mailbox_wait.record(at.saturating_duration_since(received));
    }

    pub(super) fn before_sdk(&self, at: Instant, received: Instant) {
        self.callback_to_sdk.record(at.saturating_duration_since(received));
    }

    pub(super) fn sdk_call(&self, elapsed: Duration) { self.sdk_call.record(elapsed); }
    pub(super) fn cache_copy(&self, elapsed: Duration) { self.cache_copy.record(elapsed); }

    pub(super) fn summary(&self, now: Instant) -> String {
        let first = self.first_complete.load(Relaxed).checked_sub(1);
        let last = self.last_complete.load(Relaxed).checked_sub(1);
        let interval = self.complete_interval.snapshot();
        let fps = if let (Some(first), Some(last)) = (first, last) {
            if last > first { format!("{:.2}", interval.count() as f64 * 1e9 / (last-first) as f64) }
            else { "n/a".into() }
        } else { "n/a".into() };
        let milliseconds = |ns: Option<u64>| ns.map(|n| format!("{:.3}", n as f64 / 1e6)).unwrap_or_else(|| "n/a".into());
        format!("clock_ms={} first_complete_ms={} last_complete_ms={} complete_callback_span_fps={} complete_interval=[{}] callback_to_worker=[{}] callback_to_sdk=[{}] sdk_sync_call=[{}] static_cache_copy=[{}]",
            milliseconds(Some(self.offset_ns(now))), milliseconds(first), milliseconds(last), fps,
            interval, self.mailbox_wait.snapshot(), self.callback_to_sdk.snapshot(), self.sdk_call.snapshot(), self.cache_copy.snapshot())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn buckets_report_conservative_upper_bounds_and_overflow() {
        let timing = Timing::default();
        for us in [100, 101, 250, 1_000, 15_000, 2_000_000] {
            timing.record(Duration::from_micros(us));
        }
        let s = timing.snapshot();
        assert_eq!(s.count(), 6);
        assert_eq!(s.bins[0], 1);
        assert_eq!(s.bins[1], 2);
        assert_eq!(s.percentile_upper(50), Some(Some(250)));
        assert_eq!(s.percentile_upper(95), Some(None));
        assert_eq!(s.max_us, 2_000_000);
        assert!(s.to_string().contains("p95_upper_us=>1000000"));

        let sub_us = Timing::default();
        sub_us.record(Duration::from_nanos(100_001));
        assert_eq!(sub_us.snapshot().percentile_upper(50), Some(Some(250)));
        assert_eq!(sub_us.snapshot().max_us, 101);
    }

    #[test]
    fn no_callbacks_or_single_callback_are_not_fake_fps() {
        let origin = Instant::now();
        let t = Timings::new_at(origin);
        assert!(t.summary(origin).contains("first_complete_ms=n/a last_complete_ms=n/a complete_callback_span_fps=n/a"));
        t.complete(origin);
        let report = t.summary(origin + Duration::from_secs(1));
        assert!(report.contains("first_complete_ms=0.000 last_complete_ms=0.000 complete_callback_span_fps=n/a"));
        assert!(report.contains("complete_interval=[n=0 p50_upper_us=n/a p95_upper_us=n/a max_us=n/a]"));
    }

    #[test]
    fn measures_callback_cadence_and_independent_sender_stages() {
        let origin = Instant::now();
        let t = Timings::new_at(origin);
        for i in 0..=60 { t.complete(origin + Duration::from_nanos(i * 1_000_000_000 / 60)); }
        t.handoff(origin + Duration::from_micros(500), origin);
        t.before_sdk(origin + Duration::from_micros(750), origin);
        t.sdk_call(Duration::from_micros(5_000));
        t.cache_copy(Duration::from_micros(1_100));
        let report = t.summary(origin + Duration::from_secs(2));
        assert!(report.contains("clock_ms=2000.000 first_complete_ms=0.000 last_complete_ms=1000.000 complete_callback_span_fps=60.00"));
        assert!(report.contains("complete_interval=[n=60"));
        assert!(report.contains("callback_to_worker=[n=1 p50_upper_us=500 p95_upper_us=500 max_us=500]"));
        assert!(report.contains("callback_to_sdk=[n=1 p50_upper_us=1000 p95_upper_us=1000 max_us=750]"));
        assert!(report.contains("sdk_sync_call=[n=1 p50_upper_us=8000 p95_upper_us=8000 max_us=5000]"));
        assert!(report.contains("static_cache_copy=[n=1 p50_upper_us=2000 p95_upper_us=2000 max_us=1100]"));
    }
}
