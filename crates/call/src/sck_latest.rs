//! Isolated ScreenCaptureKit handoff proof. A one-frame mailbox, no polling.
use crate::share_policy::{Admission, SourceStatus, Sources};
use std::sync::{Condvar, Mutex};
use std::time::{Duration, Instant};
use std::sync::atomic::{AtomicBool, Ordering};

struct State<T> {
    sources: Sources,
    latest: Option<(u64, T)>,
    closed: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Offer { Accepted { replaced: bool }, Busy, Rejected }

pub struct Latest<T> {
    inner: Mutex<State<T>>,
    wake: Condvar,
    handoff: Mutex<()>,
    revoked: AtomicBool,
}

impl<T> Latest<T> {
    pub fn new() -> Self {
        Self {
            inner: Mutex::new(State { sources: Sources::new(), latest: None, closed: false }),
            wake: Condvar::new(),
            handoff: Mutex::new(()),
            revoked: AtomicBool::new(false),
        }
    }

    pub fn ask(&self, id: u64) {
        self.inner.lock().unwrap().sources.ask(id);
    }

    pub fn cancel(&self, id: u64) {
        self.inner.lock().unwrap().sources.cancel(id);
    }

    /// Called by SCK's serial sample queue. Never waits behind a slow submission.
    /// Dropping this retained surface returns it to SCK instead of accumulating frames.
    /// true means a frame was admitted, not that WebRTC encoded or sent it.
    pub fn offer(&self, id: u64, frame: T) -> bool {
        matches!(self.offer_detailed(id, frame), Offer::Accepted { .. })
    }

    pub fn offer_detailed(&self, id: u64, frame: T) -> Offer {
        if self.revoked.load(Ordering::Acquire) { return Offer::Rejected; }
        let Ok(mut s) = self.inner.try_lock() else { return Offer::Busy };
        if self.revoked.load(Ordering::Acquire) || s.closed || s.sources.frame(id) == Admission::Stale {
            return Offer::Rejected;
        }
        let replaced = s.latest.replace((id, frame)).is_some();
        self.wake.notify_one();
        Offer::Accepted { replaced }
    }

    /// Called exclusively by the publisher worker. The submission barrier is
    /// separate from the one-slot mailbox: a newer frame can be admitted
    /// during a copy/SDK call, while synchronous stop still drains handoff.
    pub fn submit_next(&self, submit: impl FnOnce(u64, T)) -> bool {
        let mut submit = Some(submit);
        loop {
            if !self.next_or_tick(None, |item| {
                if let Some((id, frame)) = item { submit.take().unwrap()(id, frame); }
            }) { return false; }
            if submit.is_none() { return true; }
        }
    }

    /// A bounded idle wake drives the experimental static refresh. No SCK
    /// surface is held while sleeping; submit(None) runs under the same gate
    /// used for a fresh frame.
    pub fn submit_next_or_tick(&self, timeout: Duration, submit: impl FnOnce(Option<(u64,T)>)) -> bool {
        self.next_or_tick(Some(timeout), submit)
    }

    fn next_or_tick(&self, timeout: Option<Duration>, submit: impl FnOnce(Option<(u64,T)>)) -> bool {
        let deadline = timeout.map(|t| Instant::now() + t);
        let mut s = self.inner.lock().unwrap();
        let item = loop {
            if s.closed || self.revoked.load(Ordering::Acquire) { return false; }
            if let Some((id, frame)) = s.latest.take() {
                if s.sources.status(id) == SourceStatus::Current { break Some((id,frame)); }
            }
            if let Some(deadline) = deadline {
                let remaining = deadline.saturating_duration_since(Instant::now());
                if remaining.is_zero() { break None; }
                s = self.wake.wait_timeout(s, remaining).unwrap().0;
            } else {
                s = self.wake.wait(s).unwrap();
            }
        };
        drop(s);
        let _handoff = self.handoff.lock().unwrap();
        let s = self.inner.lock().unwrap();
        if s.closed || self.revoked.load(Ordering::Acquire) { return false; }
        let item = item.filter(|(id,_)| s.sources.status(*id) == SourceStatus::Current);
        drop(s); // never hold the mailbox across the SDK/copy
        submit(item);
        true
    }

    /// Terminal stream revocation. Pending-source failure does not revoke current.
    pub fn end(&self, id: u64) {
        let mut s = self.inner.lock().unwrap();
        let current = s.sources.status(id) == SourceStatus::Current;
        s.sources.end(id);
        if current {
            // User/system revoked current content: no automatic resume on a pending picker.
            s.sources.close();
            s.latest.take();
            s.closed = true;
            self.wake.notify_all();
        }
    }

    /// Single-session native callback can revoke immediately without waiting
    /// behind SDK submission. The owner must always follow with synchronous
    /// stop to drain/release/wake (notify without mutex alone may miss waiter).
    pub fn request_stop(&self) {
        self.revoked.store(true, Ordering::Release);
        self.wake.notify_all();
    }

    pub fn active(&self) -> bool { !self.revoked.load(Ordering::Acquire) }

    pub fn stop(&self) {
        self.request_stop();
        let _handoff = self.handoff.lock().unwrap();
        let mut s = self.inner.lock().unwrap();
        s.sources.close();
        s.latest.take();
        s.closed = true;
        self.wake.notify_all();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, mpsc};

    #[test]
    fn coalesces_and_cancel_preserves_current() {
        let latest = Latest::new();
        assert_eq!(latest.offer_detailed(0, 1), Offer::Accepted { replaced: false });
        assert_eq!(latest.offer_detailed(0, 2), Offer::Accepted { replaced: true });
        latest.ask(1);
        latest.cancel(1);
        assert!(!latest.offer(1, 99));
        assert!(latest.submit_next(|id, frame| assert_eq!((id, frame), (0, 2))));
    }

    #[test]
    fn switch_replaces_pending_old_frame_and_rejects_old_callbacks() {
        let latest = Latest::new();
        latest.offer(0, 1);
        latest.ask(1);
        assert!(latest.offer(1, 10));
        assert!(!latest.offer(0, 9));
        assert!(latest.submit_next(|id, frame| assert_eq!((id, frame), (1, 10))));
    }

    #[test]
    fn revoked_current_never_restarts_after_pending_filter() {
        let latest = Latest::new();
        latest.ask(1);
        latest.offer(0, 1);
        latest.end(0);
        assert!(!latest.offer(1, 2));
        assert!(!latest.submit_next(|_, _| panic!("must not send")));
    }

    #[test]
    fn failed_pending_source_leaves_current() {
        let latest = Latest::new();
        latest.ask(1);
        latest.end(1);
        assert!(!latest.offer(1, 90));
        assert!(latest.offer(0, 5));
        assert!(latest.submit_next(|id, frame| assert_eq!((id, frame), (0, 5))));
    }

    #[test]
    fn capture_coalesces_while_submission_is_busy_and_stop_drains_handoff() {
        let latest = Arc::new(Latest::new());
        latest.offer(0, 1);
        let (entered, inside) = mpsc::channel();
        let (done, finish) = mpsc::channel();
        let worker = latest.clone();
        let handle = std::thread::spawn(move || {
            worker.submit_next(|_, _| {
                entered.send(()).unwrap();
                finish.recv().unwrap();
            });
        });
        inside.recv().unwrap();
        assert_eq!(latest.offer_detailed(0, 2), Offer::Accepted { replaced: false });
        assert_eq!(latest.offer_detailed(0, 3), Offer::Accepted { replaced: true });
        latest.request_stop(); // revocation doesn't wait for SDK submission
        assert!(!latest.active());
        assert_eq!(latest.offer_detailed(0, 4), Offer::Rejected);
        let stop = latest.clone();
        let handle_stop = std::thread::spawn(move || stop.stop());
        done.send(()).unwrap();
        handle.join().unwrap();
        handle_stop.join().unwrap();
        assert!(!latest.offer(0, 3));
        assert!(!latest.submit_next(|_, _| panic!("must not send")));
    }

    #[test]
    fn idle_ticks_share_submission_barrier_and_final_frame_survives_busy_worker() {
        let latest = Arc::new(Latest::new());
        assert!(latest.offer(0, 1));
        let (entered, inside) = mpsc::channel();
        let (done, finish) = mpsc::channel();
        let worker = latest.clone();
        let handle = std::thread::spawn(move || {
            worker.submit_next_or_tick(Duration::from_secs(1), |item| {
                assert_eq!(item, Some((0,1)));
                entered.send(()).unwrap();
                finish.recv().unwrap();
            });
        });
        inside.recv().unwrap();
        assert!(latest.offer(0,2));
        assert!(latest.offer(0,3));
        done.send(()).unwrap();
        handle.join().unwrap();
        assert!(latest.submit_next_or_tick(Duration::from_millis(1), |item| assert_eq!(item,Some((0,3)))));
        assert!(latest.submit_next_or_tick(Duration::from_millis(1), |item| assert_eq!(item,None)));
        latest.stop();
        assert!(!latest.submit_next_or_tick(Duration::ZERO, |_| panic!("revoked tick")));
    }
}
