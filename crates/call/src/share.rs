//! Our screen, or one window, as macOS lets us pick it. It is sent once the first picture is
//! there, so nothing is if the picker is closed again.
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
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

/// Sharp text matters more than smooth motion.
pub const FPS: f64 = 15.;

/// Enough to read a big screen by, and what the encoder still does easily.
const LONGEST: f32 = 2560.;

/// Runs until dropped.
pub struct Share {
    /// The source, once it has a picture, and again once it shows something else. Closes when there is nothing more to share.
    pub source: mpsc::UnboundedReceiver<NativeVideoSource>,
    /// Takes the track back when it is dropped.
    pub published: Option<oneshot::Sender<()>>,
    /// Sent on, it asks what to share instead.
    pub other: Sender<()>,
    /// Sent on or dropped, it ends the capture.
    pub stop: Sender<()>,
}

pub fn start() -> Share {
    crate::place::watch();
    let (tx, source) = mpsc::unbounded_channel();
    let (stop, stopped) = channel();
    let (other, others) = channel();
    let runtime = tokio::runtime::Handle::current();
    // Own thread: the capturer can't move between threads, and each picture takes a while.
    std::thread::spawn(move || {
        // The source starts a task.
        let _guard = runtime.enter();
        let screen = Screen { tx, source: None, last: Vec::new(), changed: Instant::now(), sent: None };
        let screen = Arc::new(Mutex::new(screen));
        let Some(mut now) = Picked::ask(&screen) else {
            return eprintln!("share: can't capture the screen");
        };
        // Asked for, but maybe not picked yet.
        let mut next: Option<Picked> = None;
        while now.look() != Look::Gone {
            if others.try_iter().count() > 0 && next.is_none() {
                next = Picked::ask(&screen);
            }
            match next.as_mut().map_or(Look::Nothing, Picked::look) {
                Look::Nothing => {}
                Look::Shown => {
                    now = next.take().unwrap();
                    screen.lock().unwrap().announce();
                }
                // Closed again: what we had stays.
                Look::Gone => next = None,
            }
            if stopped.recv_timeout(Duration::from_secs_f64(1. / FPS)) != Err(RecvTimeoutError::Timeout) {
                return;
            }
        }
        eprintln!("share: over");
    });
    Share { source, published: None, other, stop }
}

/// What asking for a picture came to.
#[derive(Clone, Copy, PartialEq)]
enum Look {
    Shown,
    /// Not yet.
    Nothing,
    /// There won't be any more.
    Gone,
}

/// A screen or window, from when we ask which.
struct Picked {
    capture: Capture,
    came: Receiver<Look>,
}

impl Picked {
    fn ask(screen: &Arc<Mutex<Screen>>) -> Option<Self> {
        let screen = screen.clone();
        let (tx, came) = channel();
        let capture = capture(move |picture| {
            let look = match picture {
                Ok(picture) => {
                    screen.lock().unwrap().show(picture);
                    Look::Shown
                }
                Err(CaptureError::Temporary) => Look::Nothing,
                Err(CaptureError::Permanent) => Look::Gone,
            };
            tx.send(look).ok();
        })?;
        Some(Self { capture, came })
    }

    fn look(&mut self) -> Look {
        (self.capture)();
        self.came.try_iter().last().unwrap_or(Look::Nothing)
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
    tx: mpsc::UnboundedSender<NativeVideoSource>,
    source: Option<NativeVideoSource>,
    last: Vec<u8>,
    changed: Instant,
    sent: Option<Instant>,
}

impl Screen {
    fn announce(&self) {
        self.source.clone().map(|source| self.tx.send(source).ok());
    }

    fn show(&mut self, picture: Picture) {
        let now = Instant::now();
        if picture.data != self.last {
            self.last.clear();
            self.last.extend_from_slice(picture.data);
            self.changed = now;
        }
        // A still screen gets a second to become sharp, then only a picture now and then, for
        // whoever joins later.
        let second = Duration::from_secs(1);
        let still = now - self.changed > second;
        if still && self.sent.is_some_and(|at| now - at < second) {
            return;
        }
        // The encoder wants even sides.
        let (width, height) = (picture.width & !1, picture.height & !1);
        if width == 0 || height == 0 {
            return;
        }
        self.sent = Some(now);
        let mut buffer = I420Buffer::new(width, height);
        let (stride_y, stride_u, stride_v) = buffer.strides();
        let (y, u, v) = buffer.data_mut();
        argb_to_i420(
            picture.data, picture.stride, y, stride_y, u, stride_u, v, stride_v, width as i32, height as i32,
        );
        let scale = LONGEST / width.max(height) as f32;
        if scale < 1. {
            let to = |side: u32| (side as f32 * scale) as i32 & !1;
            buffer = buffer.scale(to(width), to(height));
        }
        let source = self.source.get_or_insert_with(|| {
            let source = NativeVideoSource::new(VideoResolution { width, height }, true);
            self.tx.send(source.clone()).ok();
            source
        });
        source.capture_frame(&VideoFrame::new(VideoRotation::VideoRotation0, buffer));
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
