//! Default-off controller policy. No OS or networking calls here.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Mode { Motion, Clarity }

impl Mode {
    pub(super) fn settings(self) -> (u32, u32, i32, u64) {
        match self {
            Self::Motion => (1920, 1080, 60, 8_000_000),
            Self::Clarity => (2560, 1440, 30, 5_000_000),
        }
    }

    /// Preserve selected aspect ratio; do not upscale small windows.
    pub(super) fn fit(self, width: f64, height: f64) -> Option<(u32, u32)> {
        if !width.is_finite() || !height.is_finite() || width < 2. || height < 2. { return None; }
        let (w, h, _, _) = self.settings();
        let scale = (w as f64 / width).min(h as f64 / height).min(1.);
        let size = ((width * scale) as u32 & !1, (height * scale) as u32 & !1);
        (size.0 >= 2 && size.1 >= 2).then_some(size)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    Idle,
    Picking(u64),
    DrainingPicker(u64),
    Prepared(u64), // authorized filter held, not yet started
    Starting { id: u64, pending: bool },
    Publishing(u64), // asynchronous publication may still return after Stop
    Live(u64),
    Stopping { id: u64, capture: bool, start_pending: bool, publish_pending: bool, track: bool },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Action { Revoke, StopCapture, Unpublish }

pub(super) struct Control {
    next: u64,
    state: State,
}

impl Control {
    pub(super) fn new() -> Self { Self { next: 0, state: State::Idle } }

    /// Only explicit user action calls this. No automatic fallback or restart.
    pub(super) fn request(&mut self) -> Option<u64> {
        if self.state != State::Idle { return None; }
        self.next = self.next.checked_add(1)?;
        self.state = State::Picking(self.next);
        Some(self.next)
    }

    pub(super) fn selected(&mut self, id: u64) -> bool {
        if self.state == State::DrainingPicker(id) {
            self.state = State::Idle; // discard result of old presentation
            return false;
        }
        if self.state != State::Picking(id) { return false; }
        self.state = State::Prepared(id);
        true
    }

    pub(super) fn cancelled(&mut self, id: u64) -> bool {
        if !matches!(self.state, State::Picking(n) | State::DrainingPicker(n) | State::Prepared(n) if n == id) { return false; }
        self.state = State::Idle;
        true
    }

    pub(super) fn start(&mut self, id: u64) -> bool {
        if self.state != State::Prepared(id) { return false; }
        self.state = State::Starting { id, pending: true };
        true
    }

    pub(super) fn source_ready(&mut self, id: u64) -> bool {
        if self.state != (State::Starting { id, pending: false }) { return false; }
        self.state = State::Publishing(id);
        true
    }

    pub(super) fn stop(&mut self, id: u64) -> Vec<Action> {
        if self.state == State::Picking(id) {
            // The OS picker has no request token. Drain its terminal callback
            // before showing another picker, even if the app asked Stop.
            self.state = State::DrainingPicker(id);
            return vec![];
        }
        if self.state == State::Prepared(id) { self.cancelled(id); return vec![]; }
        let (start_pending, publish_pending, track) = match self.state {
            State::Starting { id: n, pending } if n == id => (pending,false,false),
            State::Publishing(n) if n == id => (false,true,false),
            State::Live(n) if n == id => (false,false,true),
            _ => return vec![],
        };
        self.state = State::Stopping { id, capture: true, start_pending, publish_pending, track };
        let mut actions = vec![Action::Revoke];
        if track { actions.push(Action::Unpublish); }
        if !start_pending { actions.push(Action::StopCapture); }
        actions
    }

    pub(super) fn started(&mut self, id: u64, success: bool) -> Vec<Action> {
        if self.state == (State::Starting { id, pending: true }) {
            self.state = State::Starting { id, pending: false };
            return if success { vec![] } else { self.stop(id) };
        }
        if let State::Stopping { id: n, capture, start_pending: true, publish_pending, track } = self.state {
            if id == n {
                self.state = State::Stopping { id, capture, start_pending: false, publish_pending, track };
                // Even start failed: request stop; failure to confirm stop blocks replacement.
                return vec![Action::StopCapture];
            }
        }
        vec![]
    }

    pub(super) fn published(&mut self, id: u64, success: bool) -> Vec<Action> {
        if self.state == State::Publishing(id) {
            if success { self.state = State::Live(id); return vec![]; }
            // No track exists: publish failure still stops the capture.
            self.state = State::Starting { id, pending: false };
            return self.stop(id);
        }
        if let State::Stopping { id: n, capture, start_pending, publish_pending: true, track: false } = self.state {
            if n == id {
                self.state = State::Stopping { id, capture, start_pending, publish_pending: false, track: success };
                self.done();
                // Stop before publication completion does not excuse late successful publish.
                return if success { vec![Action::Unpublish] } else { vec![] };
            }
        }
        vec![]
    }

    pub(super) fn capture_stopped(&mut self, id: u64, success: bool) {
        let State::Stopping { id: n, capture: _, start_pending, publish_pending, track } = self.state else { return };
        if n != id || !success || start_pending { return; } // failure never unlocks replacement
        self.state = State::Stopping { id, capture: false, start_pending, publish_pending, track };
        self.done();
    }

    pub(super) fn unpublished(&mut self, id: u64, success: bool) {
        let State::Stopping { id: n, capture, start_pending, publish_pending, track: true } = self.state else { return };
        if n != id || !success { return; }
        self.state = State::Stopping { id, capture, start_pending, publish_pending, track: false };
        self.done();
    }

    fn done(&mut self) {
        if matches!(self.state, State::Stopping { capture: false, start_pending: false, publish_pending: false, track: false, .. }) {
            self.state = State::Idle;
        }
    }

    pub(super) fn idle(&self) -> bool { self.state == State::Idle }
    pub(super) fn live(&self, id: u64) -> bool { self.state == State::Live(id) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn selected() -> (Control, u64) {
        let mut c = Control::new();
        let id = c.request().unwrap();
        assert!(c.selected(id));
        (c, id)
    }

    #[test]
    fn explicit_selection_and_even_aspect_preserved_profiles() {
        assert_eq!(Mode::Motion.fit(3024., 1964.), Some((1662, 1080)));
        assert_eq!(Mode::Motion.fit(2880., 1800.), Some((1728,1080)));
        assert_eq!(Mode::Clarity.fit(2880.,1800.), Some((2304,1440)));
        assert_eq!(Mode::Motion.fit(201.,101.), Some((200,100)));
        assert_eq!(Mode::Motion.fit(f64::NAN,100.), None);
        let mut c = Control::new();
        assert!(!c.start(1));
        let id = c.request().unwrap();
        assert!(!c.start(id));
        assert!(!c.selected(id+1));
        assert!(c.selected(id) && c.start(id));
        assert!(!c.start(id));
    }

    #[test]
    fn cancellation_after_selection_before_start() {
        let (mut c,id) = selected();
        assert!(c.cancelled(id));
        assert!(!c.start(id) && !c.source_ready(id));
        let next = c.request().unwrap();
        assert!(next > id && !c.selected(id));
    }

    #[test]
    fn drain_picker_before_reopening() {
        let mut c = Control::new();
        let id = c.request().unwrap();
        c.stop(id);
        assert!(c.request().is_none());
        assert!(!c.selected(id));
        assert!(c.request().unwrap()>id);
    }

    #[test]
    fn stop_waits_for_late_start_before_stopping_same_stream() {
        let (mut c,id)=selected();
        assert!(c.start(id));
        assert!(!c.source_ready(id));
        assert_eq!(c.stop(id),vec![Action::Revoke]);
        c.capture_stopped(id,true); // cannot acknowledge a stop that wasn't issued
        assert!(!c.idle());
        assert_eq!(c.started(id,true),vec![Action::StopCapture]);
        assert!(c.request().is_none());
        c.capture_stopped(id,true);
        assert!(c.idle());
    }

    #[test]
    fn stop_while_publishing_requires_late_unpublish_ack() {
        let (mut c,id)=selected();
        assert!(c.start(id)); c.started(id,true); assert!(c.source_ready(id));
        assert_eq!(c.stop(id), vec![Action::Revoke,Action::StopCapture]);
        c.capture_stopped(id,true);
        assert!(c.request().is_none());
        assert_eq!(c.published(id,true),vec![Action::Unpublish]);
        c.unpublished(id,false);
        assert!(!c.idle());
        c.unpublished(id,true);
        assert!(c.request().unwrap()>id);
        assert!(!c.source_ready(id));
    }

    #[test]
    fn live_reselection_blocks_until_both_stop_and_unpublish() {
        let (mut c,id)=selected();
        assert!(c.start(id)); c.started(id,true); assert!(c.source_ready(id));
        assert!(c.published(id,true).is_empty());
        assert_eq!(c.stop(id), vec![Action::Revoke,Action::Unpublish,Action::StopCapture]);
        c.unpublished(id,true);
        assert!(c.request().is_none());
        c.capture_stopped(id,false);
        assert!(c.request().is_none());
        c.capture_stopped(id,true);
        assert!(c.request().unwrap()>id);
        assert!(c.stop(id).is_empty());
    }

    #[test]
    fn failure_requires_stop_completion_no_fallback() {
        let (mut c,id)=selected();
        assert!(c.start(id)); c.started(id,true); assert!(c.source_ready(id));
        assert_eq!(c.published(id,false),vec![Action::Revoke,Action::StopCapture]);
        assert!(!c.idle());
        c.capture_stopped(id,true);
        assert!(c.idle());
    }
}
