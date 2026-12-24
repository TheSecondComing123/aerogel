//! Experimental SCK adapter; never invoked by the call/UI. Only compiled with sck-proof.
#![allow(dead_code)]
#[path = "sck_latest.rs"]
mod latest;

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::thread::JoinHandle;

use dispatch2::{DispatchQueue, DispatchRetained};
use livekit::webrtc::video_frame::{VideoBuffer, VideoFrame, VideoRotation, native::NativeBuffer};
use livekit::webrtc::video_source::{VideoResolution, native::NativeVideoSource};
use objc2::{AllocAnyThread, DefinedClass, define_class, msg_send};
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, ProtocolObject};
use objc2_core_foundation::CFRetained;
use objc2_core_media::{CMSampleBuffer, CMTimeMake};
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
use latest::Latest;

#[derive(Default)]
struct Stats {
    native: AtomicU64,
    forwarded: AtomicU64,
}

/// One owner, one worker, no timers. Does not publish to a room or touch a device.
struct Ingress {
    frames: Arc<Latest<Picture>>,
    worker: Option<JoinHandle<()>>,
    stats: Arc<Stats>,
    width: u32,
    height: u32,
}

impl Ingress {
    fn new(width: u32, height: u32) -> (Self, mpsc::UnboundedReceiver<NativeVideoSource>) {
        assert!(width > 0 && height > 0 && width % 2 == 0 && height % 2 == 0);
        let frames = Arc::new(Latest::<Picture>::new());
        let stats = Arc::new(Stats::default());
        let runtime = tokio::runtime::Handle::current();
        let (tx, rx) = mpsc::unbounded_channel();
        let (gate, counters) = (frames.clone(), stats.clone());
        let worker = std::thread::spawn(move || {
            let _runtime = runtime.enter();
            let mut source: Option<NativeVideoSource> = None;
            while gate.submit_next(|_, Picture(image)| {
                // sample.image_buffer() returns an already-retained reference.
                // NativeBuffer adopts that one reference (webrtc-sys releases it).
                let ptr = CFRetained::into_raw(image).as_ptr().cast();
                let buffer = unsafe { NativeBuffer::from_cv_pixel_buffer(ptr) };
                if buffer.get_cv_pixel_buffer() == ptr && buffer.width() == width && buffer.height() == height {
                    counters.native.fetch_add(1, Relaxed);
                    let new = source.is_none();
                    let s = source.get_or_insert_with(|| NativeVideoSource::new(VideoResolution {width,height}, true));
                    let forwarded = s.capture_frame(&VideoFrame::new(VideoRotation::VideoRotation0, buffer));
                    if forwarded {
                        counters.forwarded.fetch_add(1, Relaxed);
                    }
                    if new { tx.send(s.clone()).ok(); }
                }
            }) {}
        });
        (Self { frames, worker: Some(worker), stats, width, height }, rx)
    }

    fn callback(&self, generation: u64) -> Retained<Output> {
        let ivars = Callback { generation, frames: self.frames.clone(), width: self.width, height: self.height };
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
    frames: Arc<Latest<Picture>>,
    width: u32,
    height: u32,
}

impl Callback {
    fn receive(&self, image: CFRetained<CVPixelBuffer>) -> bool {
        let valid = unsafe {
            CVPixelBufferGetPixelFormatType(&image) == kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange
                && CVPixelBufferGetWidth(&image) == self.width as usize
                && CVPixelBufferGetHeight(&image) == self.height as usize
        };
        valid && self.frames.offer(self.generation, Picture(image))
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
            if kind != SCStreamOutputType::Screen || !unsafe { sample.is_valid() } { return; }
            match status(sample) {
                Some(SCFrameStatus::Blank | SCFrameStatus::Suspended | SCFrameStatus::Stopped) => {
                    self.ivars().frames.end(self.ivars().generation);
                }
                Some(SCFrameStatus::Complete) => {
                    if let Some(image) = unsafe { sample.image_buffer() } {
                        self.ivars().receive(image);
                    }
                }
                _ => {}
            }
        }
    }
    unsafe impl SCStreamDelegate for Output {
        #[unsafe(method(stream:didStopWithError:))]
        fn ended(&self, _: &SCStream, _: &NSError) {
            self.ivars().frames.end(self.ivars().generation);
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

fn prepare(selected: &SCContentFilter, ingress: &Ingress, generation: u64, fps: i32) -> Result<Prepared, Retained<NSError>> {
    assert!(fps == 15 || fps == 60);
    unsafe {
        let config = SCStreamConfiguration::new();
        config.setWidth(ingress.width as usize);
        config.setHeight(ingress.height as usize);
        config.setMinimumFrameInterval(CMTimeMake(1, fps));
        config.setPixelFormat(kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange);
        config.setQueueDepth(3);
        config.setShowsCursor(true);
        config.setCapturesAudio(false);
        let output = ingress.callback(generation);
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
        drop(ingress); // closes mailbox before releasing SDK source
        assert!(!output.ivars().receive(frame())); // stale callback cannot forward
        drop(source);
    }
}
