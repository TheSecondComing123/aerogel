//! Our screen, or one window, as macOS lets us pick it. It is sent once the first picture is
//! there, so nothing is if the picker is closed again. A picture stays in the buffer macOS made
//! it in, at the size it is sent in, all the way to the encoder.
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use block2::RcBlock;
use dispatch2::{DispatchQueue, DispatchRetained};
use livekit::webrtc::video_frame::{VideoFrame, VideoRotation, native::NativeBuffer};
use livekit::webrtc::video_source::VideoResolution;
use livekit::webrtc::video_source::native::NativeVideoSource;
use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2::{AllocAnyThread, DefinedClass, define_class, msg_send};
use objc2_core_foundation::{CFArray, CFDictionary, CFNumber, CFRetained, CGRect};
use objc2_core_graphics::{
    CGRectMakeWithDictionaryRepresentation, kCGColorSpaceSRGB, kCGDisplayStreamYCbCrMatrix_ITU_R_601_4,
};
use objc2_core_media::{CMSampleBuffer, CMTime};
use objc2_core_video::{
    CVPixelBufferGetHeight, CVPixelBufferGetWidth, kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange,
};
use objc2_foundation::{NSError, NSObject, NSObjectProtocol};
use objc2_screen_capture_kit::{
    SCContentFilter, SCContentSharingPicker, SCFrameStatus, SCStream, SCStreamConfiguration, SCStreamDelegate,
    SCStreamFrameInfo, SCStreamFrameInfoContentRect, SCStreamFrameInfoContentScale, SCStreamFrameInfoScaleFactor,
    SCStreamFrameInfoStatus, SCStreamOutput, SCStreamOutputType,
};
use tokio::sync::{mpsc, oneshot};

use crate::camera::Picture;
use crate::share_policy::{Admission, SourceStatus, Sources, fit};

/// Scrolling and films should look like they do on our own screen.
pub const FPS: f64 = 60.;

/// How often a still screen is sent again while it becomes sharp.
const AGAIN: Duration = Duration::from_millis(66);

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
    let (stop, stopping) = channel();
    let (other, others) = channel();
    let stopped = Arc::new(AtomicBool::new(false));
    let paused = Arc::new(AtomicBool::new(false));
    let screen = Arc::new(Mutex::new(Screen::new(tx, stopped.clone(), paused.clone())));
    // Own thread: a stream can't move between threads.
    std::thread::spawn(move || {
        let status = |id| screen.lock().unwrap().sources.status(id);
        let mut now = Picked::ask(&screen, 0);
        // Asked for, but maybe not picked yet.
        let mut next: Option<Picked> = None;
        let mut id = 0;
        while stopping.recv_timeout(AGAIN) == Err(RecvTimeoutError::Timeout) {
            now.look();
            if status(now.id) == SourceStatus::Ended {
                break;
            }
            if others.try_iter().count() > 0 && next.is_none() {
                id += 1;
                screen.lock().unwrap().sources.ask(id);
                next = Some(Picked::ask(&screen, id));
            }
            if let Some(pending) = next.as_mut() {
                pending.look();
                match status(pending.id) {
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
            screen.lock().unwrap().again();
        }
        screen.lock().unwrap().close();
        eprintln!("share: over");
    });
    Share { source, published: None, sound: None, other, stop, paused, stopped }
}

/// A screen or window, from when we ask which.
struct Picked {
    id: u64,
    capture: Capture,
}

impl Picked {
    fn ask(screen: &Arc<Mutex<Screen>>, id: u64) -> Self {
        let screen = screen.clone();
        let capture = capture(Arc::new(move |picture| {
            let mut screen = screen.lock().unwrap();
            match picture {
                Some(picture) => screen.show(id, picture),
                // At once: a late callback can't send it then.
                None => screen.sources.end(id),
            }
        }));
        Self { id, capture }
    }

    fn look(&mut self) {
        (self.capture)();
    }
}

/// Gets each new picture, from any thread, and None when there won't be any more.
type Show = Arc<dyn Fn(Option<Picture>) + Send + Sync>;

/// Called now and then to hear what the picker says, and dropped to stop.
type Capture = Box<dyn FnMut()>;

/// Opens the picker. Pictures come by themselves, and only when what they show changed.
fn capture(show: Show) -> Capture {
    #[cfg(feature = "fake-camera")]
    if std::env::var_os("AEROGEL_FAKE_SHARE").is_some() {
        fake(Arc::downgrade(&show));
        // The page moves for as long as someone holds this.
        return Box::new(move || _ = &show);
    }
    let (tx, answers) = channel();
    ASKED.lock().unwrap().push(tx);
    let asking = Asking::new();
    let mut stream: Option<Stream> = None;
    Box::new(move || {
        let _ = &asking;
        for answer in answers.try_iter() {
            match (answer, &stream) {
                (Some(filter), None) => stream = Stream::start(&filter.0, show.clone()),
                // Picked again from the menu bar.
                (Some(filter), Some(stream)) => stream.change(&filter.0),
                (None, None) => show(None),
                // Closed again: what we had stays.
                (None, Some(_)) => {}
            }
        }
    })
}

/// What the picker says: what was picked, or None if it was closed.
pub type Answer = Option<Filter>;

pub struct Filter(pub Retained<SCContentFilter>);

// SAFETY: nobody changes a filter once the picker made it.
unsafe impl Send for Filter {}

/// The picker doesn't say who it means, so it is who asked last and still listens.
static ASKED: Mutex<Vec<Sender<Answer>>> = Mutex::new(Vec::new());

pub fn answer(answer: Answer) {
    let mut asked = ASKED.lock().unwrap();
    let mut answer = Some(answer);
    while let Some(last) = asked.last() {
        match last.send(answer.take().unwrap()) {
            Ok(()) => return,
            Err(gone) => answer = Some(gone.0),
        }
        asked.pop();
    }
}

/// How many are asking or showing. The picker is ours while any is.
static ASKING: AtomicUsize = AtomicUsize::new(0);

struct Asking;

impl Asking {
    fn new() -> Self {
        ASKING.fetch_add(1, Ordering::Relaxed);
        // SAFETY: plain calls, and `place` listens to what comes of them.
        unsafe {
            let picker = SCContentSharingPicker::sharedPicker();
            picker.setActive(true);
            picker.present();
        }
        Self
    }
}

impl Drop for Asking {
    fn drop(&mut self) {
        if ASKING.fetch_sub(1, Ordering::Relaxed) == 1 {
            // SAFETY: a plain setter.
            unsafe { SCContentSharingPicker::sharedPicker().setActive(false) };
        }
    }
}

fn settings((width, height): (usize, usize)) -> Retained<SCStreamConfiguration> {
    // SAFETY: plain setters.
    unsafe {
        let settings = SCStreamConfiguration::new();
        settings.setWidth(width);
        settings.setHeight(height);
        // What the encoder takes as it is, in the colors it was given before.
        settings.setPixelFormat(kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange);
        settings.setColorMatrix(kCGDisplayStreamYCbCrMatrix_ITU_R_601_4);
        settings.setColorSpaceName(kCGColorSpaceSRGB);
        settings.setMinimumFrameInterval(CMTime::new(1, FPS as i32));
        settings.setShowsCursor(true);
        // The encoder holds some while it works, and `Screen` the last one.
        settings.setQueueDepth(6);
        settings
    }
}

/// How big what the filter shows is, as sent.
fn size(filter: &SCContentFilter) -> (usize, usize) {
    // SAFETY: plain getters.
    let (area, scale) = unsafe { (filter.contentRect(), filter.pointPixelScale() as f64) };
    fit(area.size.width * scale, area.size.height * scale)
}

struct Told {
    show: Show,
    /// The size we last asked for.
    size: Mutex<(usize, usize)>,
}

define_class!(
    // SAFETY: NSObject asks nothing of its subclasses.
    #[unsafe(super(NSObject))]
    #[name = "AerogelShareOutput"]
    #[ivars = Told]
    struct Output;

    unsafe impl NSObjectProtocol for Output {}

    unsafe impl SCStreamOutput for Output {
        #[unsafe(method(stream:didOutputSampleBuffer:ofType:))]
        fn output(&self, stream: &SCStream, sample: &CMSampleBuffer, _: SCStreamOutputType) {
            // SAFETY: the list holds one dictionary, of numbers and of a rectangle as a dictionary.
            unsafe {
                let Some(list) = sample.sample_attachments_array(false) else { return };
                let list: CFRetained<CFArray<CFDictionary>> = CFRetained::cast_unchecked(list);
                let Some(info) = list.get(0) else { return };
                let key = |key: &SCStreamFrameInfo| info.value((key as *const SCStreamFrameInfo).cast());
                let number = |of: &SCStreamFrameInfo| key(of).cast::<CFNumber>().as_ref();
                // Anything else is a screen that didn't change, or no picture at all.
                let status = number(SCStreamFrameInfoStatus).and_then(CFNumber::as_i64).map(|s| SCFrameStatus(s as isize));
                if ![Some(SCFrameStatus::Complete), Some(SCFrameStatus::Started)].contains(&status) {
                    return;
                }
                // A window that was resized is scaled or padded to the size we asked for, until we ask again.
                let mut area = CGRect::default();
                let read = CGRectMakeWithDictionaryRepresentation(
                    key(SCStreamFrameInfoContentRect).cast::<CFDictionary>().as_ref(),
                    &mut area,
                );
                let pixels = number(SCStreamFrameInfoScaleFactor).and_then(CFNumber::as_f64);
                let scaled = number(SCStreamFrameInfoContentScale).and_then(CFNumber::as_f64);
                if let (true, Some(pixels), Some(scaled)) = (read, pixels, scaled.filter(|s| *s > 0.)) {
                    let wants = fit(area.size.width * pixels / scaled, area.size.height * pixels / scaled);
                    let mut size = self.ivars().size.lock().unwrap();
                    // Rounding may differ by a pixel.
                    let differs = wants.0.abs_diff(size.0) > 2 || wants.1.abs_diff(size.1) > 2;
                    if differs && area.size.width > 0. && area.size.height > 0. {
                        *size = wants;
                        stream.updateConfiguration_completionHandler(&settings(wants), None);
                    }
                }
                let Some(image) = sample.image_buffer() else { return };
                (self.ivars().show)(Some(Picture(image)));
            }
        }
    }

    unsafe impl SCStreamDelegate for Output {
        #[unsafe(method(stream:didStopWithError:))]
        fn stopped(&self, _: &SCStream, error: &NSError) {
            eprintln!("share: {}", error.localizedDescription());
            (self.ivars().show)(None);
        }
    }
);

/// Stops when dropped.
struct Stream {
    stream: Retained<SCStream>,
    output: Retained<Output>,
    _queue: DispatchRetained<DispatchQueue>,
}

impl Stream {
    /// None if it can't start, which `show` is told too.
    fn start(filter: &SCContentFilter, show: Show) -> Option<Self> {
        let size = size(filter);
        let told = Told { show: show.clone(), size: Mutex::new(size) };
        // SAFETY: the output has the methods of both protocols, and lives as long as the stream.
        unsafe {
            let output: Retained<Output> = msg_send![super(Output::alloc().set_ivars(told)), init];
            let stream = SCStream::initWithFilter_configuration_delegate(
                SCStream::alloc(),
                filter,
                &settings(size),
                Some(ProtocolObject::from_ref(&*output)),
            );
            let to = ProtocolObject::from_ref(&*output);
            // One after another, or an older picture could come last.
            let queue = DispatchQueue::new("dev.aerogel.share", None);
            if let Err(e) = stream.addStreamOutput_type_sampleHandlerQueue_error(to, SCStreamOutputType::Screen, Some(&queue)) {
                eprintln!("share: {}", e.localizedDescription());
                show(None);
                return None;
            }
            // Where permission is missing, this is where we hear of it.
            let started = RcBlock::new(move |error: *mut NSError| {
                if let Some(error) = error.as_ref() {
                    eprintln!("share: {}", error.localizedDescription());
                    show(None);
                }
            });
            stream.startCaptureWithCompletionHandler(Some(&started));
            Some(Self { stream, output, _queue: queue })
        }
    }

    fn change(&self, filter: &SCContentFilter) {
        let size = size(filter);
        *self.output.ivars().size.lock().unwrap() = size;
        // SAFETY: both are made for this.
        unsafe {
            self.stream.updateContentFilter_completionHandler(filter, None);
            self.stream.updateConfiguration_completionHandler(&settings(size), None);
        }
    }
}

impl Drop for Stream {
    fn drop(&mut self) {
        // SAFETY: stopping twice is only an error to the handler we don't pass.
        unsafe { self.stream.stopCaptureWithCompletionHandler(None) };
    }
}

struct Screen {
    tx: Option<mpsc::UnboundedSender<NativeVideoSource>>,
    source: Option<NativeVideoSource>,
    /// What others see.
    last: Option<Picture>,
    /// What they will once we go on.
    held: Option<Picture>,
    changed: Instant,
    sent: Option<Instant>,
    sources: Sources,
    stopped: Arc<AtomicBool>,
    paused: Arc<AtomicBool>,
    /// The source starts a task, and macOS calls us from its own threads.
    runtime: tokio::runtime::Handle,
}

impl Screen {
    fn new(tx: mpsc::UnboundedSender<NativeVideoSource>, stopped: Arc<AtomicBool>, paused: Arc<AtomicBool>) -> Self {
        Self {
            tx: Some(tx), source: None, last: None, held: None, changed: Instant::now(), sent: None,
            sources: Sources::new(), stopped, paused, runtime: tokio::runtime::Handle::current(),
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
        self.last.take();
        self.held.take();
    }

    fn show(&mut self, id: u64, picture: Picture) {
        if self.stopped.load(Ordering::Acquire) || self.sources.frame(id) == Admission::Stale {
            return;
        }
        // Nothing new goes out, not even something else that was picked.
        if self.last.is_some() && self.paused.load(Ordering::Acquire) {
            self.held = Some(picture);
            return;
        }
        self.held = None;
        self.changed = Instant::now();
        self.last = Some(picture);
        self.send();
    }

    /// A still screen is sent again for a second to become sharp, then only now and then, for
    /// whoever joins later.
    fn again(&mut self) {
        if self.stopped.load(Ordering::Acquire) {
            return;
        }
        // It may not change again after we go on.
        if !self.paused.load(Ordering::Acquire) && let Some(held) = self.held.take() {
            self.changed = Instant::now();
            self.last = Some(held);
            return self.send();
        }
        let second = Duration::from_secs(1);
        let wait = if self.changed.elapsed() > second { second } else { AGAIN };
        if self.sent.is_none_or(|at| at.elapsed() >= wait) {
            self.send();
        }
    }

    fn send(&mut self) {
        let Some(picture) = &self.last else { return };
        let new = self.source.is_none();
        let source = self.source.get_or_insert_with(|| {
            let _guard = self.runtime.enter();
            let (width, height) = (CVPixelBufferGetWidth(&picture.0) as u32, CVPixelBufferGetHeight(&picture.0) as u32);
            NativeVideoSource::new(VideoResolution { width, height }, true)
        });
        // SAFETY: the wrapper adopts one reference, so it gets one of ours.
        let buffer = unsafe { NativeBuffer::from_cv_pixel_buffer(CFRetained::into_raw(picture.0.clone()).as_ptr().cast()) };
        // WebRTC drops some. A still picture that was goes again soon, not a second later.
        if source.capture_frame(&VideoFrame::new(VideoRotation::VideoRotation0, buffer)) {
            self.sent = Some(Instant::now());
        }
        if new {
            self.announce();
        }
    }
}

/// A white page with rows of small marks, like text, a red, a green and a blue square, and a
/// black one that comes and goes. In the same kind of buffer as a real screen's, at the size one
/// is sent in, and only when it changed.
#[cfg(feature = "fake-camera")]
fn fake(show: std::sync::Weak<dyn Fn(Option<Picture>) + Send + Sync>) {
    use std::ptr::NonNull;

    use objc2_core_foundation::CFType;
    use objc2_core_video::{
        CVPixelBufferCreate, CVPixelBufferGetBaseAddressOfPlane, CVPixelBufferGetBytesPerRowOfPlane,
        CVPixelBufferLockBaseAddress, CVPixelBufferLockFlags, CVPixelBufferUnlockBaseAddress,
        kCVPixelBufferIOSurfacePropertiesKey, kCVReturnSuccess,
    };

    const WIDTH: usize = 2560;
    const HEIGHT: usize = 1600;
    const WHITE: u8 = 235;
    const BLACK: u8 = 16;
    /// Brightness, then two bytes of color for every four pixels.
    struct Page {
        light: Vec<u8>,
        color: Vec<u8>,
    }
    impl Page {
        /// Even places and sides only.
        fn fill(&mut self, x: usize, y: usize, w: usize, h: usize, [light, blue, red]: [u8; 3]) {
            for row in y..y + h {
                self.light[row * WIDTH + x..][..w].fill(light);
            }
            for row in y / 2..(y + h) / 2 {
                for pair in self.color[row * WIDTH + x..][..w].chunks_exact_mut(2) {
                    pair.copy_from_slice(&[blue, red]);
                }
            }
        }

        /// As it is `line` rows further down, with black and white squares along the top for the
        /// bits of `stamp`, from the lowest up.
        fn picture(&self, line: usize, stamp: Option<u128>) -> Picture {
            // SAFETY: both planes are as wide as the page, and the buffer is ours until it is returned.
            unsafe {
                // Backed by an IOSurface, like a real screen's.
                let attributes = CFDictionary::from_slices(
                    &[kCVPixelBufferIOSurfacePropertiesKey],
                    &[&*CFDictionary::<CFType, CFType>::empty()],
                );
                let mut buffer = std::ptr::null_mut();
                let made = CVPixelBufferCreate(
                    None,
                    WIDTH,
                    HEIGHT,
                    kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange,
                    Some(attributes.as_opaque()),
                    NonNull::from(&mut buffer),
                );
                assert_eq!(made, kCVReturnSuccess);
                let buffer = CFRetained::from_raw(NonNull::new(buffer).unwrap());
                CVPixelBufferLockBaseAddress(&buffer, CVPixelBufferLockFlags::empty());
                for (plane, (from, rows)) in [(&self.light, HEIGHT), (&self.color, HEIGHT / 2)].into_iter().enumerate() {
                    let start = CVPixelBufferGetBaseAddressOfPlane(&buffer, plane).cast::<u8>();
                    let stride = CVPixelBufferGetBytesPerRowOfPlane(&buffer, plane);
                    let first = line / (plane + 1);
                    for row in 0..rows {
                        let to = std::slice::from_raw_parts_mut(start.add(row * stride), WIDTH);
                        to.copy_from_slice(&from[(first + row) % rows * WIDTH..][..WIDTH]);
                        for bit in 0..if row < 64 / (plane + 1) { stamp.map_or(0, |_| 26) } else { 0 } {
                            let white = stamp.unwrap() >> bit & 1 == 1;
                            to[bit * 64..][..64].fill(if plane == 1 { 128 } else if white { WHITE } else { BLACK });
                        }
                    }
                }
                CVPixelBufferUnlockBaseAddress(&buffer, CVPixelBufferLockFlags::empty());
                Picture(buffer)
            }
        }
    }

    let mut page = Page { light: vec![WHITE; WIDTH * HEIGHT], color: vec![128; WIDTH * HEIGHT / 2] };
    for (i, color) in [[81, 90, 240], [145, 54, 34], [41, 240, 110]].into_iter().enumerate() {
        page.fill(176 + i * 268, 176, 212, 212, color);
    }
    for (row, y) in (534..1422).step_by(36).enumerate() {
        for x in (178..2310 - row * 33 % 800).step_by(12) {
            let w = 2 + (x * 7 + row) % 8;
            for line in y..y + 18 {
                page.light[line * WIDTH + x..][..w].fill(49);
            }
        }
    }
    let size = objc2_core_foundation::CGSize { width: 720., height: 450. };
    crate::place::pretend(CGRect { origin: Default::default(), size });
    // "scroll" moves the page, and says when each picture was made along its top: a white square,
    // the milliseconds from the lowest of 24 bits up, and a black one.
    let scroll = std::env::var_os("AEROGEL_FAKE_SHARE").is_some_and(|how| how == "scroll");
    std::thread::spawn(move || {
        let started = Instant::now();
        let mut due = started;
        let mut black = None;
        while let Some(show) = show.upgrade() {
            if scroll {
                let line = started.elapsed().as_millis() as usize * 4 / 9 % HEIGHT & !1;
                let now = std::time::SystemTime::UNIX_EPOCH.elapsed().unwrap().as_millis();
                show(Some(page.picture(line, Some(1 | (now & 0xff_ffff) << 1))));
            } else {
                let is = started.elapsed().as_secs() % 6 == 0;
                if black.replace(is) != Some(is) {
                    page.fill(2134, 176, 212, 212, [if is { BLACK } else { WHITE }, 128, 128]);
                    show(Some(page.picture(0, None)));
                }
            }
            drop(show);
            // By the clock, or the time each takes would come off the rate.
            due = (due + Duration::from_secs_f64(1. / FPS)).max(Instant::now());
            std::thread::sleep(due - Instant::now());
        }
    });
}

#[cfg(test)]
mod capture_tests {
    use std::ptr::NonNull;

    use objc2_core_video::CVPixelBufferCreate;

    use super::*;

    fn picture(width: usize, height: usize) -> Picture {
        let mut buffer = std::ptr::null_mut();
        // SAFETY: the buffer is ours to keep.
        unsafe {
            CVPixelBufferCreate(None, width, height, kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange, None, NonNull::from(&mut buffer));
            Picture(CFRetained::from_raw(NonNull::new(buffer).unwrap()))
        }
    }

    fn same(shown: &Option<Picture>, picture: &Picture) -> bool {
        shown.as_ref().is_some_and(|shown| CFRetained::as_ptr(&shown.0) == CFRetained::as_ptr(&picture.0))
    }

    #[tokio::test]
    async fn only_what_was_picked_last_is_shown() {
        let (tx, mut rx) = mpsc::unbounded_channel();
        let mut screen = Screen::new(tx, Arc::default(), Arc::default());
        let [first, second, late] = [(4, 8), (8, 4), (4, 8)].map(|(w, h)| picture(w, h));
        // As macOS does, from a thread of its own.
        std::thread::scope(|s| s.spawn(|| screen.show(0, first.clone())).join().unwrap());
        assert!(rx.try_recv().is_ok(), "the first is published");

        screen.sources.ask(1);
        screen.sources.cancel(1);
        screen.show(1, second.clone());
        assert!(same(&screen.last, &first), "the picker was closed again");

        screen.sources.ask(2);
        screen.show(2, second.clone());
        screen.show(0, late.clone());
        assert!(same(&screen.last, &second));

        screen.close();
        screen.show(2, late);
        screen.again();
        assert!(screen.last.is_none());
        assert!(matches!(rx.try_recv(), Err(mpsc::error::TryRecvError::Disconnected)));
    }

    #[tokio::test]
    async fn nothing_new_is_sent_while_paused() {
        let (tx, _rx) = mpsc::unbounded_channel();
        let mut screen = Screen::new(tx, Arc::default(), Arc::default());
        let [before, secret, other] = [(); 3].map(|_| picture(4, 8));
        screen.show(0, before.clone());
        screen.paused.store(true, Ordering::Release);
        screen.show(0, secret);
        screen.again();
        assert!(same(&screen.last, &before));
        screen.sources.ask(1);
        screen.show(1, other.clone());
        screen.again();
        assert!(same(&screen.last, &before), "nor what was picked instead");
        screen.paused.store(false, Ordering::Release);
        screen.again();
        assert!(same(&screen.last, &other), "though it didn't change since");
        assert!(screen.held.is_none());
    }

    #[test]
    fn the_picker_answers_who_asked_last_and_still_listens() {
        let ((first, hears), (second, gone)) = (channel(), channel());
        ASKED.lock().unwrap().extend([first, second]);
        drop(gone);
        answer(None);
        assert!(hears.try_recv().unwrap().is_none());
    }

    #[test]
    fn macos_takes_our_settings() {
        // SAFETY: plain getters.
        unsafe {
            let settings = settings((2560, 1600));
            assert_eq!((settings.width(), settings.height()), (2560, 1600));
            assert_eq!(settings.pixelFormat(), kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange);
        }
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
