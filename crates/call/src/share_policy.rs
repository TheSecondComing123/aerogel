//! Pure bookkeeping for the desktop capture loop; also testable without macOS.
use std::time::{Duration, Instant};

/// Spend the rest of this frame's interval waiting, rather than adding capture time
/// to every interval. A slow frame doesn't earn a burst of catch-up captures.
pub fn until_next_frame(period: Duration, spent: Duration) -> Duration {
    period.saturating_sub(spent)
}

/// Idle frames are cached and cheap to retry. A rejected adapter handoff
/// must not postpone the next possible still update for a full second.
/// At most one early retry per normal attempt; persistent rejection cannot
/// turn the idle path back into a 15-fps sender.
#[derive(Default)]
pub struct StillCadence {
    last_attempt: Option<Instant>,
    retry: bool,
}

impl StillCadence {
    pub fn due(&self, now: Instant, still: bool) -> bool {
        if !still { return true; }
        let wait = if self.retry { Duration::from_millis(150) } else { Duration::from_secs(1) };
        self.last_attempt.is_none_or(|at| now.saturating_duration_since(at) >= wait)
    }

    pub fn attempted(&mut self, now: Instant, still: bool, forwarded: bool) {
        self.last_attempt = Some(now);
        self.retry = still && !forwarded && !self.retry;
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Admission {
    Current,
    Switched,
    Stale,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SourceStatus {
    Current,
    Pending,
    Ended,
    Stale,
}

/// Keep the selected source on air until a valid picture arrives from its
/// replacement. A cancelled or dropped capturer can't slip a late frame back in.
pub struct Sources {
    current: u64,
    pending: Option<u64>,
    ended: bool,
    closed: bool,
}

impl Sources {
    pub fn new() -> Self {
        Self { current: 0, pending: None, ended: false, closed: false }
    }

    pub fn ask(&mut self, id: u64) {
        self.pending = Some(id);
    }

    pub fn cancel(&mut self, id: u64) {
        if self.pending == Some(id) {
            self.pending = None;
        }
    }

    pub fn end(&mut self, id: u64) {
        self.cancel(id);
        if self.current == id {
            self.ended = true;
        }
    }

    pub fn status(&self, id: u64) -> SourceStatus {
        if self.closed {
            SourceStatus::Stale
        } else if self.current == id {
            if self.ended { SourceStatus::Ended } else { SourceStatus::Current }
        } else if self.pending == Some(id) {
            SourceStatus::Pending
        } else {
            SourceStatus::Stale
        }
    }

    pub fn frame(&mut self, id: u64) -> Admission {
        match self.status(id) {
            SourceStatus::Current => Admission::Current,
            SourceStatus::Pending => {
                self.current = id;
                self.pending = None;
                self.ended = false;
                Admission::Switched
            }
            _ => Admission::Stale,
        }
    }

    pub fn close(&mut self) {
        self.closed = true;
        self.pending = None;
    }
}

/// The raw layout is part of the cache key: equally sized byte slices can be
/// different images if the dimensions or padding have changed.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Layout {
    pub width: u32,
    pub height: u32,
    stride: u32,
}

impl Layout {
    pub fn new(width: u32, height: u32, stride: u32, len: usize) -> Option<Self> {
        let row = width.checked_mul(4)?;
        let bytes = (stride as usize).checked_mul(height as usize)?;
        if width < 2 || height < 2 || width > i32::MAX as u32 || height > i32::MAX as u32
            || stride < row || stride > i32::MAX as u32 || bytes > len
        {
            return None;
        }
        Some(Self { width, height, stride })
    }

    pub fn input(self) -> (u32, u32) {
        (self.width & !1, self.height & !1)
    }

    pub fn output(self, longest: u32) -> (u32, u32) {
        let (width, height) = self.input();
        let largest = width.max(height);
        if largest <= longest {
            return (width, height);
        }
        // Even dimensions, including extremely narrow windows.
        let scale = |side: u32| ((u64::from(side) * u64::from(longest) / u64::from(largest)) as u32 & !1).max(2);
        (scale(width), scale(height))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn capture_cost_is_inside_the_frame_budget() {
        let period = Duration::from_millis(66);
        for (spent, expected) in [(0, 66), (12, 54), (65, 1), (66, 0), (90, 0)] {
            assert_eq!(until_next_frame(period, Duration::from_millis(spent)), Duration::from_millis(expected));
        }
    }

    #[test]
    fn idle_adapter_rejection_gets_one_bounded_retry() {
        let t = Instant::now();
        let ms = |n| t + Duration::from_millis(n);
        let mut cadence = StillCadence::default();
        assert!(cadence.due(t, true));
        cadence.attempted(t, true, false);
        assert!(!cadence.due(ms(149),true));
        assert!(cadence.due(ms(150),true));
        cadence.attempted(ms(150),true,false);
        assert!(!cadence.due(ms(300),true)); // repeated rejection stays rate-limited
        assert!(!cadence.due(ms(1149),true));
        assert!(cadence.due(ms(1150),true));
        cadence.attempted(ms(1150),true,true);
        assert!(!cadence.due(ms(1300),true)); // no retry needed on forwarded frame
        assert!(cadence.due(ms(2150),true));
        assert!(cadence.due(ms(1151),false)); // moving/new source bypasses idle pacing
        cadence.attempted(ms(1151),false,false);
        assert!(!cadence.due(ms(1301),true)); // moving attempts do not arm idle retry
    }

    #[test]
    fn cancellation_does_not_change_the_source_and_late_frames_are_ignored() {
        let mut sources = Sources::new();
        assert_eq!(sources.frame(0), Admission::Current);
        sources.ask(1);
        assert_eq!(sources.frame(0), Admission::Current);
        sources.cancel(1);
        assert_eq!(sources.frame(1), Admission::Stale);
        assert_eq!(sources.frame(0), Admission::Current);
        sources.ask(2);
        assert_eq!(sources.frame(2), Admission::Switched);
        assert_eq!(sources.status(2), SourceStatus::Current);
        assert_eq!(sources.frame(0), Admission::Stale);
        assert_eq!(sources.frame(1), Admission::Stale);
        assert_eq!(sources.frame(2), Admission::Current);
        sources.close();
        assert_eq!(sources.frame(2), Admission::Stale);
    }

    #[test]
    fn replacing_one_pending_picker_revokes_its_frames() {
        let mut sources = Sources::new();
        sources.ask(1);
        sources.ask(2);
        sources.cancel(1);
        assert_eq!(sources.frame(1), Admission::Stale);
        assert_eq!(sources.frame(2), Admission::Switched);
    }

    #[test]
    fn capture_end_revokes_the_source_before_another_callback_can_arrive() {
        let mut sources = Sources::new();
        sources.ask(1);
        sources.end(1);
        assert_eq!(sources.status(1), SourceStatus::Stale);
        assert_eq!(sources.frame(1), Admission::Stale);
        sources.end(0);
        assert_eq!(sources.status(0), SourceStatus::Ended);
        assert_eq!(sources.frame(0), Admission::Stale);
        sources.ask(2);
        assert_eq!(sources.frame(2), Admission::Switched);
        sources.end(0);
        assert_eq!(sources.frame(2), Admission::Current);
    }

    #[test]
    fn scaling_uses_even_nonzero_dimensions() {
        let layout = |width, height| Layout::new(width, height, width * 4, width as usize * height as usize * 4).unwrap();
        assert_eq!(layout(2880, 1800).output(2560), (2560, 1600));
        assert_eq!(layout(1800, 2880).output(2560), (1600, 2560));
        assert_eq!(layout(101, 99).output(2560), (100, 98));
        assert_eq!(layout(3, 5000).output(2560), (2, 2560));
        assert_eq!(layout(5000, 3).output(2560), (2560, 2));
    }

    #[test]
    fn layout_checks_size_stride_and_dimension_changes() {
        assert_eq!(Layout::new(0, 24, 96, 2304), None);
        assert_eq!(Layout::new(2, 2, 7, 16), None);
        assert_eq!(Layout::new(2, 2, 8, 15), None);
        assert_eq!(Layout::new(u32::MAX, 2, 8, 16), None);
        let a = Layout::new(4, 8, 16, 128).unwrap();
        let b = Layout::new(8, 4, 32, 128).unwrap();
        assert_ne!(a, b);
    }
}
