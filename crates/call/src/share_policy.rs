//! Pure bookkeeping for the desktop capture loop; also testable without macOS.

/// Enough to read a big screen by, and what the encoder still does easily.
const LONGEST: f64 = 2560.;

/// The sides of what is sent for something this big: no longer than `LONGEST`, and even, as the
/// encoder wants.
pub fn fit(width: f64, height: f64) -> (usize, usize) {
    let scale = (LONGEST / width.max(height)).min(1.);
    let to = |side: f64| ((side * scale) as usize & !1).max(2);
    (to(width), to(height))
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

#[cfg(test)]
mod tests {
    use super::*;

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
        for (from, to) in [
            ((2880., 1800.), (2560, 1600)),
            ((1800., 2880.), (1600, 2560)),
            ((101., 99.), (100, 98)),
            ((3., 5000.), (2, 2560)),
            ((0., 0.), (2, 2)),
        ] {
            assert_eq!(fit(from.0, from.1), to);
        }
    }
}
