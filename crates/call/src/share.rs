//! Our screen, or one window, as macOS lets us pick it. It is sent once the first picture is
//! there, so nothing is if the picker is closed again.
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{RecvTimeoutError, Sender, TryRecvError, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use livekit::webrtc::desktop_capturer::{
    CaptureError, DesktopCaptureSourceType, DesktopCapturer, DesktopCapturerOptions,
};
use livekit::webrtc::native::yuv_helper::argb_to_i420;
use livekit::webrtc::video_frame::{I420Buffer, VideoFrame, VideoRotation};
use livekit::webrtc::video_source::VideoResolution;
use livekit::webrtc::video_source::native::NativeVideoSource;
use tokio::sync::{mpsc, oneshot};

use crate::share_policy::{Admission, Layout, SourceStatus, Sources, until_next_frame};

/// Sharp text matters more than smooth motion.
pub const FPS: f64 = 15.;

/// Enough to read a big screen by, and what the encoder still does easily.
const LONGEST: u32 = 2560;

/// Runs until dropped.
pub struct Share {
    /// The source, once it has a picture, and again once it shows something else. Closes when there is nothing more to share.
    pub source: mpsc::UnboundedReceiver<NativeVideoSource>,
    /// Takes the track back when it is dropped.
    pub published: Option<oneshot::Sender<()>>,
    /// What it sounds like, if others are to hear it.
    pub sound: Option<crate::share_sound::Sound>,
    /// Sent on, it asks what to share instead.
    pub other: Sender<()>,
    /// Sent on or dropped, it ends the capture.
    pub stop: Sender<()>,
    /// While set, others keep the last picture they got.
    pub paused: Arc<AtomicBool>,
    stopped: Arc<AtomicBool>,
}

impl Drop for Share {
    fn drop(&mut self) {
        // The publisher also holds a sender, so dropping ours isn't enough to stop.
        self.stopped.store(true, Ordering::Release);
        self.stop.send(()).ok();
    }
}

pub fn start() -> Share {
    crate::place::watch();
    let (tx, source) = mpsc::unbounded_channel();
    let (stop, stopped) = channel();
    let (other, others) = channel();
    let runtime = tokio::runtime::Handle::current();
    let stop_flag = Arc::new(AtomicBool::new(false));
    let stop_capture = stop_flag.clone();
    let paused = Arc::new(AtomicBool::new(false));
    let pausing = paused.clone();
    // Own thread: the capturer can't move between threads, and each picture takes a while.
    std::thread::spawn(move || {
        // The source starts a task.
        let _guard = runtime.enter();
        let screen = Arc::new(Mutex::new(Screen::new(tx, stop_capture.clone(), pausing)));
        if stop_capture.load(Ordering::Acquire) || stopped.try_recv() != Err(TryRecvError::Empty) {
            screen.lock().unwrap().close();
            return;
        }
        let Some(mut now) = Picked::ask(&screen, 0) else {
            screen.lock().unwrap().close();
            return eprintln!("share: can't capture the screen");
        };
        // Asked for, but maybe not picked yet.
        let mut next: Option<Picked> = None;
        let mut id = 0;
        let period = Duration::from_secs_f64(1. / FPS);
        while !stop_capture.load(Ordering::Acquire) && stopped.try_recv() == Err(TryRecvError::Empty) {
            let started = Instant::now();
            now.look();
            if screen.lock().unwrap().sources.status(now.id) == SourceStatus::Ended {
                break;
            }
            if others.try_iter().count() > 0 && next.is_none() {
                id += 1;
                screen.lock().unwrap().sources.ask(id);
                next = Picked::ask(&screen, id);
                if next.is_none() {
                    screen.lock().unwrap().sources.cancel(id);
                }
            }
            if let Some(pending) = next.as_mut() {
                pending.look();
                let status = screen.lock().unwrap().sources.status(pending.id);
                match status {
                    SourceStatus::Current => {
                        now = next.take().unwrap();
                        screen.lock().unwrap().announce();
                    }
                    SourceStatus::Pending => {}
                    // Closed again: what we had stays.
                    SourceStatus::Stale => next = None,
                    SourceStatus::Ended => break,
                }
            }
            if stopped.recv_timeout(until_next_frame(period, started.elapsed())) != Err(RecvTimeoutError::Timeout) {
                break;
            }
        }
        screen.lock().unwrap().close();
        eprintln!("share: over");
    });
    Share { source, published: None, sound: None, other, stop, paused, stopped: stop_flag }
}

/// A screen or window, from when we ask which.
struct Picked {
    id: u64,
    capture: Capture,
}

impl Picked {
    fn ask(screen: &Arc<Mutex<Screen>>, id: u64) -> Option<Self> {
        let screen = screen.clone();
        let capture = capture(move |picture| {
            let mut screen = screen.lock().unwrap();
            match picture {
                Ok(picture) => screen.show(id, picture),
                Err(CaptureError::Temporary) => {}
                // Revoke this generation immediately; a late callback cannot send it.
                Err(CaptureError::Permanent) => screen.sources.end(id),
            }
        })?;
        Some(Self { id, capture })
    }

    fn look(&mut self) {
        (self.capture)();
    }
}

/// Four bytes a pixel: blue, green, red and one unused.
struct Picture<'a> {
    width: u32,
    height: u32,
    stride: u32,
    data: &'a [u8],
}

type Capture = Box<dyn FnMut()>;

/// Each call of what it returns asks for one picture.
fn capture(mut show: impl FnMut(Result<Picture, CaptureError>) + Send + 'static) -> Option<Capture> {
    #[cfg(feature = "fake-camera")]
    if std::env::var_os("AEROGEL_FAKE_SHARE").is_some() {
        return Some(fake(show));
    }
    let mut options = DesktopCapturerOptions::new(DesktopCaptureSourceType::Generic);
    options.set_include_cursor(true);
    let mut capturer = DesktopCapturer::new(options)?;
    capturer.start_capture(None, move |frame| {
        show(frame.as_ref().map_err(|e| match e {
            CaptureError::Temporary => CaptureError::Temporary,
            CaptureError::Permanent => CaptureError::Permanent,
        }).map(|frame| Picture {
            width: frame.width() as u32,
            height: frame.height() as u32,
            stride: frame.stride(),
            data: frame.data(),
        }))
    });
    Some(Box::new(move || capturer.capture_frame()))
}

struct Screen {
    tx: Option<mpsc::UnboundedSender<NativeVideoSource>>,
    source: Option<NativeVideoSource>,
    last: Vec<u8>,
    layout: Option<Layout>,
    prepared: Option<VideoFrame<I420Buffer>>,
    changed: Instant,
    sent: Option<Instant>,
    sources: Sources,
    stopped: Arc<AtomicBool>,
    paused: Arc<AtomicBool>,
}

impl Screen {
    fn new(tx: mpsc::UnboundedSender<NativeVideoSource>, stopped: Arc<AtomicBool>, paused: Arc<AtomicBool>) -> Self {
        Self {
            tx: Some(tx), source: None, last: Vec::new(), layout: None, prepared: None,
            changed: Instant::now(), sent: None, sources: Sources::new(), stopped, paused,
        }
    }

    fn announce(&self) {
        if let (Some(tx), Some(source)) = (&self.tx, &self.source) {
            tx.send(source.clone()).ok();
        }
    }

    fn close(&mut self) {
        self.stopped.store(true, Ordering::Release);
        self.sources.close();
        self.tx.take();
        self.source.take();
        self.prepared.take();
        self.last = Vec::new();
    }

    fn show(&mut self, id: u64, picture: Picture) {
        if self.stopped.load(Ordering::Acquire) {
            return;
        }
        let Some(layout) = Layout::new(picture.width, picture.height, picture.stride, picture.data.len()) else {
            return;
        };
        let switched = match self.sources.frame(id) {
            Admission::Current => false,
            Admission::Switched => true,
            Admission::Stale => return,
        };
        let now = Instant::now();
        // Nothing new goes out, not even something else that was picked. What did goes on being
        // sent, for whoever joins.
        let paused = self.prepared.is_some() && self.paused.load(Ordering::Acquire);
        if !paused && (switched || self.layout != Some(layout) || picture.data != self.last) {
            self.last.clear();
            self.last.extend_from_slice(picture.data);
            self.layout = Some(layout);
            self.changed = now;
            self.prepared = None;
        }
        // A still screen gets a second to become sharp, then only a picture now and then, for
        // whoever joins later.
        let second = Duration::from_secs(1);
        let still = now - self.changed > second;
        if still && self.sent.is_some_and(|at| now - at < second) {
            return;
        }
        let (width, height) = layout.input();
        let (out_width, out_height) = layout.output(LONGEST);
        // Re-submit unchanged frames from the same immutable buffer. Never write to
        // a buffer once WebRTC could still be encoding it.
        let frame = self.prepared.get_or_insert_with(|| {
            let mut buffer = I420Buffer::new(width, height);
            let (stride_y, stride_u, stride_v) = buffer.strides();
            let (y, u, v) = buffer.data_mut();
            argb_to_i420(
                picture.data, picture.stride, y, stride_y, u, stride_u, v, stride_v, width as i32, height as i32,
            );
            if (width, height) != (out_width, out_height) {
                buffer = buffer.scale(out_width as i32, out_height as i32);
            }
            VideoFrame::new(VideoRotation::VideoRotation0, buffer)
        });
        if self.stopped.load(Ordering::Acquire) {
            return;
        }
        // Advertise the actual frame dimensions after scaling, rather than the raw display size.
        let new = self.source.is_none();
        let source = self.source.get_or_insert_with(|| NativeVideoSource::new(
            VideoResolution { width: out_width, height: out_height }, true,
        ));
        // WebRTC drops some. A still picture that was goes again at once, not a second later.
        if source.capture_frame(frame) {
            self.sent = Some(now);
        }
        if new {
            self.announce();
        }
    }
}

/// A white page with rows of small marks, like text, a red, a green and a blue square, and a
/// black one that comes and goes.
#[cfg(feature = "fake-camera")]
fn fake(mut show: impl FnMut(Result<Picture, CaptureError>) + Send + 'static) -> Capture {
    const WIDTH: usize = 2880;
    const HEIGHT: usize = 1800;
    let mut data = vec![255; WIDTH * HEIGHT * 4];
    let fill = move |data: &mut Vec<u8>, x: usize, y: usize, w: usize, h: usize, color: [u8; 3]| {
        for row in y..y + h {
            for pixel in x..x + w {
                data[(row * WIDTH + pixel) * 4..][..3].copy_from_slice(&color);
            }
        }
    };
    for (i, color) in [[0, 0, 255], [0, 255, 0], [255, 0, 0]].into_iter().enumerate() {
        fill(&mut data, 200 + i * 300, 200, 240, 240, color);
    }
    for (row, y) in (600..1600).step_by(40).enumerate() {
        for x in (200..2600 - row * 37 % 900).step_by(14) {
            fill(&mut data, x, y, 2 + (x * 7 + row) % 8, 20, [40, 40, 40]);
        }
    }
    let size = objc2_core_foundation::CGSize { width: 720., height: 450. };
    crate::place::pretend(objc2_core_foundation::CGRect { origin: Default::default(), size });
    let mut n = 0;
    // "scroll" moves the page, and says when each picture was made in black and white squares along
    // its top: a white one, the milliseconds from the lowest of 24 bits up, and a black one.
    if std::env::var_os("AEROGEL_FAKE_SHARE").is_some_and(|how| how == "scroll") {
        let page = data.clone();
        let started = Instant::now();
        return Box::new(move || {
            let line = started.elapsed().as_millis() as usize / 2 % HEIGHT * WIDTH * 4;
            let (top, rest) = page.split_at(line);
            data[..rest.len()].copy_from_slice(rest);
            data[rest.len()..].copy_from_slice(top);
            let now = std::time::SystemTime::UNIX_EPOCH.elapsed().unwrap().as_millis();
            let bits = 1 | (now & 0xff_ffff) << 1;
            for bit in 0..26 {
                fill(&mut data, bit * 72, 0, 72, 72, [if bits >> bit & 1 == 1 { 255 } else { 0 }; 3]);
            }
            show(Ok(Picture { width: WIDTH as u32, height: HEIGHT as u32, stride: WIDTH as u32 * 4, data: &data }));
        });
    }
    Box::new(move || {
        fill(&mut data, 2400, 200, 240, 240, if n / 15 % 6 == 0 { [0; 3] } else { [255; 3] });
        n += 1;
        show(Ok(Picture { width: WIDTH as u32, height: HEIGHT as u32, stride: WIDTH as u32 * 4, data: &data }));
    })
}

#[cfg(test)]
mod capture_tests {
    use super::*;
    use livekit::webrtc::video_frame::VideoBuffer;

    #[tokio::test]
    async fn cached_frames_respect_layout_and_the_selected_source() {
        let (tx, mut rx) = mpsc::unbounded_channel();
        let mut screen = Screen::new(tx, Arc::default(), Arc::default());
        let data = [0xff; 128];
        let first = || Picture { width: 4, height: 8, stride: 16, data: &data };
        screen.show(0, first());
        assert!(rx.try_recv().is_ok(), "the first valid source is published");
        let previous = screen.prepared.as_ref().unwrap().buffer.data().0.as_ptr();
        screen.show(0, first());
        assert_eq!(screen.prepared.as_ref().unwrap().buffer.data().0.as_ptr(), previous);

        screen.sources.ask(1);
        screen.show(1, Picture { data: &[], ..first() });
        assert_eq!(screen.sources.status(1), SourceStatus::Pending);
        screen.sources.cancel(1);
        screen.show(1, Picture { width: 8, height: 4, stride: 32, data: &data });
        assert_eq!(screen.prepared.as_ref().unwrap().buffer.width(), 4);

        // The bytes alone match, but a new layout/source must be converted.
        screen.sources.ask(2);
        screen.show(2, Picture { width: 8, height: 4, stride: 32, data: &data });
        let frame = &screen.prepared.as_ref().unwrap().buffer;
        assert_eq!((frame.width(), frame.height()), (8, 4));
        screen.show(0, first()); // Old callback after switching.
        assert_eq!(screen.prepared.as_ref().unwrap().buffer.width(), 8);

        screen.close();
        screen.show(2, first());
        assert!(screen.prepared.is_none());
        assert!(matches!(rx.try_recv(), Err(mpsc::error::TryRecvError::Disconnected)));
    }

    #[tokio::test]
    async fn nothing_new_is_sent_while_paused() {
        let (tx, _rx) = mpsc::unbounded_channel();
        let mut screen = Screen::new(tx, Arc::default(), Arc::default());
        let show = |screen: &mut Screen, id, shade| {
            screen.show(id, Picture { width: 4, height: 8, stride: 16, data: &[shade; 128] });
            screen.prepared.as_ref().unwrap().buffer.data().0[0]
        };
        let before = show(&mut screen, 0, 0);
        screen.paused.store(true, Ordering::Release);
        assert_eq!(show(&mut screen, 0, 0xff), before);
        screen.sources.ask(1);
        assert_eq!(show(&mut screen, 1, 0xff), before, "nor what was picked instead");
        screen.paused.store(false, Ordering::Release);
        assert_ne!(show(&mut screen, 1, 0xff), before);
    }

    #[test]
    fn dropping_share_signals_capture_even_while_the_publisher_has_a_sender() {
        let (_tx, source) = mpsc::unbounded_channel();
        let (stop, stopped) = channel();
        let publisher = stop.clone();
        let stopping = Arc::new(AtomicBool::new(false));
        let share = Share {
            source, published: None, sound: None, other: channel().0, stop, paused: Arc::default(), stopped: stopping.clone(),
        };
        drop(share);
        assert!(stopping.load(Ordering::Acquire));
        assert!(stopped.try_recv().is_ok());
        assert!(publisher.send(()).is_ok());
    }
}

#[cfg(all(test, feature = "fake-camera"))]
mod tests {
    use super::*;

    #[tokio::test(flavor = "multi_thread")]
    async fn tells_when_it_shows_something_else() {
        // SAFETY: nothing else here reads it.
        unsafe { std::env::set_var("AEROGEL_FAKE_SHARE", "1") };
        let mut share = start();
        let wait = Duration::from_secs(5);
        assert!(tokio::time::timeout(wait, share.source.recv()).await.unwrap().is_some());
        let quiet = tokio::time::timeout(Duration::from_millis(500), share.source.recv()).await;
        assert!(quiet.is_err(), "nothing was asked for");
        share.other.send(()).unwrap();
        assert!(tokio::time::timeout(wait, share.source.recv()).await.unwrap().is_some());
        share.stop.send(()).unwrap();
        assert!(tokio::time::timeout(wait, share.source.recv()).await.unwrap().is_none());
    }
}
