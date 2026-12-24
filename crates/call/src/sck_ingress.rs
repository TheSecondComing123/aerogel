//! Experimental SCK adapter; never invoked by the call/UI. Only compiled with sck-proof.
#![allow(dead_code)]
#[path = "sck_latest.rs"]
mod latest;
#[path = "sck_control.rs"]
mod control;
#[path = "sck_lease.rs"]
mod lease;
#[path = "sck_livekit.rs"]
mod livekit_host;
#[path = "sck_developer.rs"]
mod developer;
#[path = "sck_metrics.rs"]
mod metrics;
#[path = "sck_encoder.rs"]
mod encoder;
pub use developer::run_developer_harness;

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use block2::RcBlock;
use dispatch2::{DispatchQueue, DispatchRetained};
use livekit::options::{DegradationPreference, TrackPublishOptions, VideoCodec, VideoEncoding};
use livekit::prelude::TrackSource;
use livekit::webrtc::video_frame::{VideoBuffer, VideoFrame, VideoRotation, native::NativeBuffer};
use livekit::webrtc::video_source::{VideoResolution, native::NativeVideoSource};
use objc2::{AllocAnyThread, DefinedClass, MainThreadMarker, define_class, msg_send};
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, ProtocolObject};
use objc2_core_foundation::CFRetained;
use objc2_core_media::{CMSampleBuffer, CMTime};
use objc2_core_video::{
    CVPixelBuffer, CVPixelBufferGetWidth, CVPixelBufferGetHeight, CVPixelBufferGetPixelFormatType,
    kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange,
};
use objc2_foundation::{NSArray, NSDictionary, NSError, NSNumber, NSObject, NSObjectProtocol, NSString};
use objc2_screen_capture_kit::{
    SCContentFilter, SCFrameStatus, SCStream, SCStreamConfiguration, SCStreamDelegate,
    SCStreamFrameInfoStatus, SCStreamOutput, SCStreamOutputType,
};
use tokio::sync::mpsc;

use crate::camera::Picture;
use crate::sck_refresh::{Refresh, Signals, copy::OwnedNv12};
use latest::{Latest, Offer};
use control::{Control, Action, Mode};

#[derive(Default)]
struct Stats {
    native: AtomicU64,
    forwarded: AtomicU64,
    complete: AtomicU64,
    idle: AtomicU64,
    terminal: AtomicU64,
    invalid: AtomicU64,
    replaced: AtomicU64,
    busy: AtomicU64,
    rejected: AtomicU64,
    copied: AtomicU64,
    copy_failed: AtomicU64,
    replay_attempt: AtomicU64,
    replay_forwarded: AtomicU64,
    screen_callbacks: AtomicU64,
    invalid_sample: AtomicU64,
    started: AtomicU64,
    complete_unready: AtomicU64,
    missing_image: AtomicU64,
    other_status: AtomicU64,
    accepted: AtomicU64,
    worker_taken: AtomicU64,
    timings: metrics::Timings,
}

/// Retains precisely one SCK surface in the mailbox, never in the static cache.
pub(super) struct Captured {
    pub(super) picture: Picture,
    pub(super) seq: u64,
    received: Instant,
}

/// One worker and a bounded idle wake. Does not publish to a room or touch a device.
struct Ingress {
    frames: Arc<Latest<Captured>>,
    signals: Arc<Signals>,
    worker: Option<JoinHandle<()>>,
    stats: Arc<Stats>,
    width: u32,
    height: u32,
}

impl Ingress {
    fn new(width: u32, height: u32) -> (Self, mpsc::UnboundedReceiver<NativeVideoSource>) {
        assert!(width > 0 && height > 0 && width % 2 == 0 && height % 2 == 0);
        Self::with_runtime(width, height, 0, tokio::runtime::Handle::current())
    }

    fn with_runtime(width: u32, height: u32, generation: u64, runtime: tokio::runtime::Handle) -> (Self, mpsc::UnboundedReceiver<NativeVideoSource>) {
        let frames = Arc::new(Latest::<Captured>::new());
        let signals = Arc::new(Signals::new(generation));
        let stats = Arc::new(Stats::default());
        let (tx, rx) = mpsc::unbounded_channel();
        let (gate, cues, counters) = (frames.clone(), signals.clone(), stats.clone());
        let worker = std::thread::spawn(move || {
            let _runtime = runtime.enter();
            let clock = Instant::now();
            let mut source: Option<NativeVideoSource> = None;
            let mut sent_source = false;
            let mut refresh = Refresh::new(generation);
            while gate.submit_next_or_tick(Duration::from_millis(100), |next| {
                if !gate.active() { return; }
                cues.sync(&mut refresh);
                if let Some((id, Captured { picture: Picture(image), seq, received })) = next {
                    if id != generation { return; }
                    counters.worker_taken.fetch_add(1, Relaxed);
                    counters.timings.handoff(Instant::now(), received);
                    // The fresh handoff uses the original native image;
                    // clone only a CF reference, not pixels. Copy for static
                    // replay after submission so the encoder can work in parallel.
                    let ptr = CFRetained::into_raw(image.clone()).as_ptr().cast();
                    let buffer = unsafe { NativeBuffer::from_cv_pixel_buffer(ptr) };
                    if !gate.active() { return; }
                    if buffer.get_cv_pixel_buffer() != ptr || buffer.width() != width || buffer.height() != height {
                        return;
                    }
                    let s = source.get_or_insert_with(|| NativeVideoSource::new(VideoResolution {width,height}, true));
                    if !gate.active() { return; }
                    counters.native.fetch_add(1, Relaxed);
                    let before = Instant::now();
                    counters.timings.before_sdk(before, received);
                    let forwarded = s.capture_frame(&VideoFrame::new(VideoRotation::VideoRotation0, buffer));
                    counters.timings.sdk_call(before.elapsed());
                    if forwarded {
                        counters.forwarded.fetch_add(1, Relaxed);
                    }
                    refresh.fresh_handoff(id);
                    if !sent_source && gate.active() {
                        sent_source = true;
                        if tx.send(s.clone()).is_err() { gate.request_stop(); }
                    }
                    // Only a new, still-current independently owned copy can
                    // back refresh. Skip superseded frames before allocating.
                    if gate.active() && cues.current(id, seq) {
                        let copy_start = Instant::now();
                        let copied = OwnedNv12::copy(&image, (width as usize, height as usize));
                        counters.timings.cache_copy(copy_start.elapsed());
                        cues.sync(&mut refresh); // a dropped newer Complete also invalidates
                        if let Some(copy) = copied {
                            if gate.active() && cues.current(id, seq) && refresh.install_copy(id, seq, copy) {
                                counters.copied.fetch_add(1, Relaxed);
                            }
                        } else {
                            counters.copy_failed.fetch_add(1, Relaxed);
                        }
                    }
                } else if let Some(s) = &source {
                    // Fresh motion already flows. On idle ticks the policy
                    // schedules first/grant, subscriber and periodic static
                    // refreshes, at most one attempt per second.
                    refresh.refresh_signaled(&cues, clock.elapsed(), |seq,copy| {
                        if !gate.active() { return false; }
                        let ptr = CFRetained::into_raw(copy.retain_for_replay()).as_ptr().cast();
                        let buffer = unsafe { NativeBuffer::from_cv_pixel_buffer(ptr) };
                        if buffer.get_cv_pixel_buffer() != ptr || buffer.width() != width || buffer.height() != height
                            || !gate.active() || !cues.current(generation, seq) { return false; }
                        counters.replay_attempt.fetch_add(1, Relaxed);
                        // timestamp_us=0 means SDK generates a current timestamp;
                        // replay remains old optical content, never a new capture.
                        let forwarded = s.capture_frame(&VideoFrame::new(VideoRotation::VideoRotation0, buffer));
                        if forwarded { counters.replay_forwarded.fetch_add(1, Relaxed); }
                        forwarded
                    });
                }
            }) {}
            refresh.revoke(generation);
        });
        (Self { frames, signals, worker: Some(worker), stats, width, height }, rx)
    }

    fn publication_granted(&self, generation: u64, track: &str) {
        if self.frames.active() { self.signals.grant(generation, track); }
    }

    fn subscriber(&self, generation: u64, track: &str) {
        if self.frames.active() { self.signals.subscriber(generation, track); }
    }

    fn callback(&self, generation: u64) -> Retained<Output> {
        self.callback_events(generation, None)
    }

    fn callback_events(&self, generation: u64, events: Option<mpsc::UnboundedSender<NativeEvent>>) -> Retained<Output> {
        let ivars = Callback { generation, frames: self.frames.clone(), signals: self.signals.clone(), stats: self.stats.clone(), events,
            width: self.width, height: self.height };
        unsafe { msg_send![super(Output::alloc().set_ivars(ivars)), init] }
    }

    fn ask(&self, id: u64) { self.frames.ask(id); }
    fn cancel(&self, id: u64) { self.frames.cancel(id); }
}

impl Drop for Ingress {
    fn drop(&mut self) {
        self.frames.stop();
        if let Some(worker) = self.worker.take() { let _ = worker.join(); }
    }
}

struct Callback {
    generation: u64,
    frames: Arc<Latest<Captured>>,
    signals: Arc<Signals>,
    stats: Arc<Stats>,
    events: Option<mpsc::UnboundedSender<NativeEvent>>,
    width: u32,
    height: u32,
}

impl Callback {
    fn receive(&self, image: CFRetained<CVPixelBuffer>) -> bool {
        let received = Instant::now();
        let Some(seq) = self.mark_complete() else { return false; };
        self.receive_complete(seq, image, received)
    }

    fn mark_complete(&self) -> Option<u64> {
        if !self.frames.active() { return None; }
        self.signals.complete(self.generation)
    }

    fn receive_complete(&self, seq: u64, image: CFRetained<CVPixelBuffer>, received: Instant) -> bool {
        let valid = CVPixelBufferGetPixelFormatType(&image) == kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange
            && CVPixelBufferGetWidth(&image) == self.width as usize
            && CVPixelBufferGetHeight(&image) == self.height as usize;
        if !valid { self.stats.invalid.fetch_add(1, Relaxed); return false; }
        match self.frames.offer_detailed(self.generation, Captured { picture: Picture(image), seq, received }) {
            Offer::Accepted { replaced } => {
                self.stats.accepted.fetch_add(1, Relaxed);
                if replaced { self.stats.replaced.fetch_add(1, Relaxed); }
                true
            }
            Offer::Busy => { self.stats.busy.fetch_add(1, Relaxed); false }
            Offer::Rejected => { self.stats.rejected.fetch_add(1, Relaxed); false }
        }
    }

    fn end(&self) {
        self.stats.terminal.fetch_add(1, Relaxed);
        self.frames.request_stop();
        if let Some(events) = &self.events { events.send(NativeEvent::Ended(self.generation)).ok(); }
    }
}

// Apple's status key lives in a CFArray of CFDictionary attachments. The
// CoreFoundation and NS objects below are toll-free bridged; no CPU pixel access.
fn status(sample: &CMSampleBuffer) -> Option<SCFrameStatus> {
    unsafe {
        let attachments = sample.sample_attachments_array(false)?;
        let ns = &*CFRetained::as_ptr(&attachments).as_ptr().cast::<NSArray<NSDictionary<NSString, AnyObject>>>();
        let frame = ns.firstObject()?;
        let value = frame.objectForKey(SCStreamFrameInfoStatus)?;
        let status = value.downcast::<NSNumber>().ok()?;
        Some(SCFrameStatus(status.integerValue()))
    }
}

define_class!(
    #[unsafe(super(NSObject))]
    #[ivars = Callback]
    struct Output;

    unsafe impl NSObjectProtocol for Output {}

    unsafe impl SCStreamOutput for Output {
        #[unsafe(method(stream:didOutputSampleBuffer:ofType:))]
        fn sample(&self, _: &SCStream, sample: &CMSampleBuffer, kind: SCStreamOutputType) {
            if kind != SCStreamOutputType::Screen { return; }
            let received = Instant::now();
            let stats = &self.ivars().stats;
            stats.screen_callbacks.fetch_add(1, Relaxed);
            if !unsafe { sample.is_valid() } {
                stats.invalid_sample.fetch_add(1, Relaxed);
                // Unknown potential content change: quarantine existing static
                // copy without fabricating a Complete observation.
                let _ = self.ivars().mark_complete();
                return;
            }
            match status(sample) {
                Some(SCFrameStatus::Blank | SCFrameStatus::Suspended | SCFrameStatus::Stopped) => {
                    self.ivars().end();
                }
                Some(SCFrameStatus::Complete) => {
                    stats.complete.fetch_add(1, Relaxed);
                    stats.timings.complete(received);
                    // Advance the watermark even if a malformed Complete or
                    // busy mailbox cannot supply a frame. Never replay its predecessor.
                    if let Some(seq) = self.ivars().mark_complete() {
                        if unsafe { sample.data_is_ready() } {
                            if let Some(image) = unsafe { sample.image_buffer() } {
                                self.ivars().receive_complete(seq, image, received);
                            } else {
                                stats.missing_image.fetch_add(1, Relaxed);
                                stats.invalid.fetch_add(1, Relaxed);
                            }
                        } else {
                            stats.complete_unready.fetch_add(1, Relaxed);
                            stats.invalid.fetch_add(1, Relaxed);
                        }
                    } else {
                        stats.rejected.fetch_add(1, Relaxed);
                    }
                }
                Some(SCFrameStatus::Idle) => {
                    stats.idle.fetch_add(1, Relaxed);
                    self.ivars().signals.idle(self.ivars().generation);
                }
                Some(SCFrameStatus::Started) => {
                    stats.started.fetch_add(1, Relaxed);
                    let _ = self.ivars().mark_complete(); // diagnostic, not a usable frame
                }
                _ => {
                    stats.other_status.fetch_add(1, Relaxed);
                    let _ = self.ivars().mark_complete(); // unknown/missing status cannot certify cached content
                }
            }
        }
    }
    unsafe impl SCStreamDelegate for Output {
        #[unsafe(method(stream:didStopWithError:))]
        fn ended(&self, _: &SCStream, _: &NSError) {
            self.ivars().end();
        }
    }
);

/// Typechecked wiring only. Construct exclusively from an explicit system picker
/// filter, main-thread owner. Does not start capture. Existing WebRTC picker stays default.
struct Prepared {
    stream: Retained<SCStream>,
    _output: Retained<Output>,
    _queue: DispatchRetained<DispatchQueue>,
}

fn prepare(selected: &SCContentFilter, ingress: &Ingress, generation: u64, fps: i32,
    events: Option<mpsc::UnboundedSender<NativeEvent>>) -> Result<Prepared, Retained<NSError>> {
    assert!(matches!(fps, 30 | 60));
    unsafe {
        let config = SCStreamConfiguration::new();
        config.setWidth(ingress.width as usize);
        config.setHeight(ingress.height as usize);
        config.setMinimumFrameInterval(CMTime::new(1, fps));
        config.setPixelFormat(kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange);
        config.setQueueDepth(3);
        config.setShowsCursor(true);
        config.setCapturesAudio(false);
        let output = ingress.callback_events(generation, events);
        let queue = DispatchQueue::new("dev.aerogel.sck.proof", None);
        let stream = SCStream::initWithFilter_configuration_delegate(
            SCStream::alloc(), selected, &config, Some(ProtocolObject::from_ref(&*output)),
        );
        stream.addStreamOutput_type_sampleHandlerQueue_error(
            ProtocolObject::from_ref(&*output), SCStreamOutputType::Screen, Some(&queue),
        )?;
        Ok(Prepared { stream, _output: output, _queue: queue })
    }
}

fn publish_options(mode: Mode) -> TrackPublishOptions {
    let (_, _, fps, bitrate) = mode.settings();
    TrackPublishOptions {
        source: TrackSource::Screenshare,
        video_codec: VideoCodec::H264,
        simulcast: false,
        video_encoding: Some(VideoEncoding { max_bitrate: bitrate, max_framerate: fps as f64 }),
        degradation_preference: Some(match mode {
            Mode::Motion => DegradationPreference::MaintainFramerate,
            Mode::Clarity => DegradationPreference::MaintainResolution,
        }),
        ..Default::default()
    }
}

// Experimental main-thread session owner. The actual GPUI/call controller is
// deliberately not connected. Host must deliver only the current system picker
// result and must acknowledge actual publication/unpublication. No hidden start.
#[derive(Debug)]
enum NativeEvent { Started(u64, bool), Ended(u64), Stopped(u64, bool) }

struct SelectedSession {
    id: u64,
    ingress: Ingress,
    prepared: Prepared,
    started: bool,
    stopping: bool,
}

struct Prototype {
    _main_thread: MainThreadMarker,
    control: Control,
    mode: Mode,
    runtime: tokio::runtime::Handle,
    events: mpsc::UnboundedSender<NativeEvent>,
    session: Option<SelectedSession>,
}

impl Prototype {
    fn new(main: MainThreadMarker, runtime: tokio::runtime::Handle, mode: Mode) -> (Self, mpsc::UnboundedReceiver<NativeEvent>) {
        let (events, rx) = mpsc::unbounded_channel();
        (Self { _main_thread: main, control: Control::new(), mode, runtime, events, session: None }, rx)
    }

    fn publish_options(&self) -> TrackPublishOptions { publish_options(self.mode) }

    /// Owner presents the normal system picker only after this explicit action.
    fn request(&mut self) -> Option<u64> { self.control.request() }

    /// Only called from authorized, corresponding system picker selection.
    /// Prepare attaches output but does not start. Cancellation remains possible.
    fn selected(&mut self, id: u64, filter: &SCContentFilter) -> Result<mpsc::UnboundedReceiver<NativeVideoSource>, String> {
        if !self.control.selected(id) { return Err("stale selection".into()); }
        let (rect, pixel_scale) = unsafe { (filter.contentRect(), filter.pointPixelScale()) };
        let Some((width,height)) = self.mode.fit(rect.size.width * pixel_scale as f64, rect.size.height * pixel_scale as f64) else {
            self.control.cancelled(id);
            return Err("invalid selected source geometry".into());
        };
        let (_, _, fps, _) = self.mode.settings();
        let (ingress, rx) = Ingress::with_runtime(width, height, id, self.runtime.clone());
        ingress.ask(id);
        let prepared = match prepare(filter, &ingress, id, fps, Some(self.events.clone())) {
            Ok(p) => p,
            Err(e) => { self.control.cancelled(id); return Err(e.localizedDescription().to_string()); }
        };
        self.session = Some(SelectedSession { id, ingress, prepared, started: false, stopping: false });
        Ok(rx)
    }

    fn cancel(&mut self, id: u64) {
        if self.control.cancelled(id) { self.session.take(); }
    }

    /// Deliberately separate from selection. Stale/cancelled tokens cannot start.
    fn start(&mut self, id: u64) -> bool {
        let Some(session) = self.session.as_mut().filter(|s| s.id == id) else { return false };
        if !session.ingress.frames.active() || !self.control.start(id) { return false; }
        session.started = true;
        let events = self.events.clone();
        let completion = RcBlock::new(move |error: *mut NSError| {
            events.send(NativeEvent::Started(id, error.is_null())).ok();
        });
        unsafe { session.prepared.stream.startCaptureWithCompletionHandler(Some(&completion)); }
        true
    }

    /// Host must check before starting asynchronous SDK publication. It must
    /// pass the actual publish result even if Stop races with the publication.
    /// Buffer the one received source until Started(id,true) is processed;
    /// a first-frame callback can arrive before the start completion event.
    fn source_ready(&mut self, id: u64) -> bool {
        self.session.as_ref().is_some_and(|s| s.id == id && s.ingress.frames.active()) && self.control.source_ready(id)
    }

    fn stop(&mut self, id: u64) -> bool {
        let actions = self.control.stop(id);
        self.apply(id, actions)
    }

    /// Returns true iff the host must unpublish this generation's track.
    fn published(&mut self, id: u64, success: bool) -> bool {
        let actions = self.control.published(id, success);
        self.apply(id, actions)
    }

    fn unpublished(&mut self, id: u64, success: bool) {
        self.control.unpublished(id, success);
        self.retire_if_idle();
    }

    fn on_native_event(&mut self, event: NativeEvent) -> bool {
        match event {
            NativeEvent::Ended(id) => self.stop(id),
            NativeEvent::Started(id, success) => {
                let actions = self.control.started(id, success);
                self.apply(id, actions)
            },
            NativeEvent::Stopped(id, success) => {
                self.control.capture_stopped(id, success);
                self.retire_if_idle();
                false
            }
        }
    }

    fn apply(&mut self, id: u64, actions: Vec<Action>) -> bool {
        let mut unpublish = false;
        if let Some(session) = self.session.as_mut().filter(|s| s.id == id) {
            for action in actions {
                match action {
                    Action::Revoke => session.ingress.frames.request_stop(),
                    Action::Unpublish => unpublish = true,
                    Action::StopCapture => {
                        if session.stopping { continue; }
                        session.stopping = true;
                        let events = self.events.clone();
                        let completion = RcBlock::new(move |error: *mut NSError| {
                            events.send(NativeEvent::Stopped(id, error.is_null())).ok();
                        });
                        unsafe { session.prepared.stream.stopCaptureWithCompletionHandler(Some(&completion)); }
                    }
                }
            }
        }
        self.retire_if_idle();
        unpublish
    }

    fn retire_if_idle(&mut self) {
        if self.control.idle() { self.session.take(); }
    }
}

impl Drop for SelectedSession {
    fn drop(&mut self) {
        self.ingress.frames.stop();
        // Normal owner retains the SCStream/output/queue until stop completion.
        // Best effort safety if the proof owner itself is dropped unexpectedly.
        if self.started && !self.stopping {
            unsafe { self.prepared.stream.stopCaptureWithCompletionHandler(None); }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ptr::NonNull;
    use objc2_core_foundation::{CFDictionary, CFType};
    use objc2_core_video::{
        CVPixelBufferCreate, CVPixelBufferLockBaseAddress, CVPixelBufferLockFlags,
        CVPixelBufferGetBaseAddressOfPlane, CVPixelBufferGetBytesPerRowOfPlane,
        CVPixelBufferUnlockBaseAddress, kCVPixelBufferIOSurfacePropertiesKey, kCVReturnSuccess,
    };

    fn frame() -> CFRetained<CVPixelBuffer> {
        unsafe {
            let attributes = CFDictionary::from_slices(
                &[kCVPixelBufferIOSurfacePropertiesKey],
                &[&*CFDictionary::<CFType, CFType>::empty()],
            );
            let mut buffer = std::ptr::null_mut();
            assert_eq!(CVPixelBufferCreate(None, 64, 64, kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange,
                Some(attributes.as_opaque()), NonNull::from(&mut buffer)), kCVReturnSuccess);
            let image = CFRetained::from_raw(NonNull::new(buffer).unwrap());
            assert_eq!(CVPixelBufferLockBaseAddress(&image, CVPixelBufferLockFlags::empty()), kCVReturnSuccess);
            for plane in 0..2 {
                let base = CVPixelBufferGetBaseAddressOfPlane(&image, plane).cast::<u8>();
                let stride = CVPixelBufferGetBytesPerRowOfPlane(&image, plane);
                assert!(!base.is_null() && stride >= 64);
                for row in 0..64/(plane+1) {
                    std::slice::from_raw_parts_mut(base.add(row*stride), stride).fill(if plane == 0 { 235 } else { 128 });
                }
            }
            assert_eq!(CVPixelBufferUnlockBaseAddress(&image, CVPixelBufferLockFlags::empty()), kCVReturnSuccess);
            image
        }
    }

    #[test]
    fn profile_encoding_matches_capture_policy() {
        for (mode, fps, bitrate, degradation) in [
            (Mode::Motion,60,8_000_000,DegradationPreference::MaintainFramerate),
            (Mode::Clarity,30,5_000_000,DegradationPreference::MaintainResolution),
        ] {
            let (_,_,capture_fps,_) = mode.settings();
            let options = publish_options(mode);
            assert_eq!(capture_fps, fps);
            assert!(matches!(capture_fps,30|60));
            let encoding = options.video_encoding.unwrap();
            assert_eq!(encoding.max_framerate, fps as f64);
            assert_eq!(encoding.max_bitrate, bitrate);
            assert_eq!(options.degradation_preference,Some(degradation));
            assert!(!options.simulcast);
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn synthetic_callback_retains_and_hands_off_native_surface() {
        let (ingress, mut published) = Ingress::new(64, 64);
        let output = ingress.callback(0);
        // Synthetic fixture exercises the exact delegate ingress, not SCK, a picker or a device.
        // Try-lock may contend while the worker starts, so wait boundedly.
        for _ in 0..10 {
            if output.ivars().receive(frame()) { break; }
            tokio::time::sleep(std::time::Duration::from_millis(1)).await;
        }
        let source = tokio::time::timeout(std::time::Duration::from_secs(5), published.recv()).await.unwrap().unwrap();
        assert_eq!(ingress.stats.native.load(Relaxed), 1); // SDK wrapper points to exact original CVPixelBuffer
        assert_eq!(ingress.stats.accepted.load(Relaxed), 1);
        assert_eq!(ingress.stats.worker_taken.load(Relaxed), 1);
        let timings = ingress.stats.timings.summary(Instant::now());
        assert!(timings.contains("callback_to_worker=[n=1"));
        assert!(timings.contains("sdk_sync_call=[n=1"));
        assert!(timings.contains("complete_callback_span_fps=n/a")); // direct fixture, no physical callbacks
        drop(ingress); // closes mailbox before releasing SDK source
        assert!(!output.ivars().receive(frame())); // stale callback cannot forward
        drop(source);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn synthetic_static_idle_grant_replays_then_dropped_complete_revokes_cache() {
        let (ingress, mut published) = Ingress::new(64, 64);
        let output = ingress.callback(0);
        for _ in 0..10 {
            if output.ivars().receive(frame()) { break; }
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
        let _source = tokio::time::timeout(Duration::from_secs(5), published.recv()).await.unwrap().unwrap();
        ingress.publication_granted(0,"synthetic-track"); // exact grant route, no room/track needed
        ingress.signals.idle(0);
        tokio::time::timeout(Duration::from_secs(3), async {
            while ingress.stats.replay_attempt.load(Relaxed) == 0 {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        }).await.unwrap();
        let timings = ingress.stats.timings.summary(Instant::now());
        assert!(timings.contains("sdk_sync_call=[n=1")); // replay stays separate
        assert!(timings.contains("static_cache_copy=[n=1"));
        // Simulate a new SCK Complete with unusable payload, followed by Idle:
        // the previous independently copied frame is no longer safe to replay.
        assert!(output.ivars().mark_complete().is_some());
        ingress.signals.idle(0);
        ingress.subscriber(0,"synthetic-track");
        let attempts = ingress.stats.replay_attempt.load(Relaxed);
        tokio::time::sleep(Duration::from_millis(1300)).await;
        assert_eq!(ingress.stats.replay_attempt.load(Relaxed),attempts);
        let stats = ingress.stats.clone();
        drop(ingress);
        assert!(!output.ivars().receive(frame()));
        assert_eq!(stats.replay_attempt.load(Relaxed),attempts);
    }
}
