// Default camera into a NativeVideoSource. Frames stay in the camera's CVPixelBuffer the
// whole way to the encoder.

use block2::RcBlock;
use dispatch2::{DispatchQueue, DispatchRetained};
use livekit::webrtc::video_frame::{VideoFrame, VideoRotation, native::NativeBuffer};
use livekit::webrtc::video_source::native::NativeVideoSource;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Bool, ProtocolObject};
use objc2::{AllocAnyThread, DefinedClass, define_class, msg_send};
use objc2_av_foundation::{
    AVCaptureConnection, AVCaptureDevice, AVCaptureDeviceInput, AVCaptureOutput, AVCaptureSession,
    AVCaptureVideoDataOutput, AVCaptureVideoDataOutputSampleBufferDelegate, AVMediaType,
    AVMediaTypeVideo,
};
use objc2_core_foundation::CFRetained;
use objc2_core_media::{CMSampleBuffer, CMVideoFormatDescriptionGetDimensions};
use objc2_core_video::{
    kCVPixelBufferPixelFormatTypeKey, kCVPixelFormatType_420YpCbCr8BiPlanarFullRange,
};
use objc2_foundation::{NSDictionary, NSNumber, NSObject, NSObjectProtocol, NSString};
use tokio::sync::oneshot;

define_class!(
    #[unsafe(super(NSObject))]
    #[ivars = NativeVideoSource]
    struct Delegate;

    unsafe impl NSObjectProtocol for Delegate {}

    unsafe impl AVCaptureVideoDataOutputSampleBufferDelegate for Delegate {
        #[unsafe(method(captureOutput:didOutputSampleBuffer:fromConnection:))]
        fn did_output(
            &self,
            _: &AVCaptureOutput,
            sample: &CMSampleBuffer,
            _: &AVCaptureConnection,
        ) {
            let Some(image) = (unsafe { sample.image_buffer() }) else {
                return;
            };
            // The wrapper adopts one reference, so hand it ours.
            let buffer = unsafe {
                NativeBuffer::from_cv_pixel_buffer(CFRetained::into_raw(image).as_ptr().cast())
            };
            self.ivars()
                .capture_frame(&VideoFrame::new(VideoRotation::VideoRotation0, buffer));
        }
    }
);

/// Asks macOS for camera or microphone access. Answers at once if the user already
/// decided, otherwise when they answer the prompt.
pub(crate) fn request_access(media: &AVMediaType) -> oneshot::Receiver<bool> {
    let (tx, rx) = oneshot::channel();
    let tx = std::cell::Cell::new(Some(tx));
    let answer = RcBlock::new(move |granted: Bool| {
        if let Some(tx) = tx.take() {
            let _ = tx.send(granted.as_bool());
        }
    });
    unsafe { AVCaptureDevice::requestAccessForMediaType_completionHandler(media, &answer) };
    rx
}

/// Keeps capture running until dropped.
pub struct Camera {
    session: Retained<AVCaptureSession>,
    _delegate: Retained<Delegate>,
    _queue: DispatchRetained<DispatchQueue>,
}

impl Drop for Camera {
    fn drop(&mut self) {
        unsafe { self.session.stopRunning() };
    }
}

/// Starts the default camera at native 720p, delivered as `420f`. Blocks until the user answers the
/// permission prompt the first time.
pub fn start(source: NativeVideoSource) -> Camera {
    unsafe {
        let video = AVMediaTypeVideo.unwrap();
        assert!(
            request_access(video).blocking_recv().unwrap(),
            "camera access denied"
        );

        let device = AVCaptureDevice::defaultDeviceWithMediaType(video).expect("no camera");
        let input =
            AVCaptureDeviceInput::deviceInputWithDevice_error(&device).expect("open camera");

        let output = AVCaptureVideoDataOutput::new();
        // CFString and NSString are toll-free bridged.
        let key = &*(kCVPixelBufferPixelFormatTypeKey as *const _ as *const NSString);
        let format = NSNumber::new_u32(kCVPixelFormatType_420YpCbCr8BiPlanarFullRange);
        let settings = NSDictionary::<NSString, AnyObject>::from_slices(&[key], &[&format]);
        output.setVideoSettings(Some(&settings));

        let delegate: Retained<Delegate> =
            msg_send![super(Delegate::alloc().set_ivars(source)), init];
        let queue = DispatchQueue::new("dev.aerogel.camera", None);
        output.setSampleBufferDelegate_queue(
            Some(ProtocolObject::from_ref(&*delegate)),
            Some(&queue),
        );

        let session = AVCaptureSession::new();
        assert!(session.canAddInput(&input) && session.canAddOutput(&output));
        session.addInput(&input);
        session.addOutput(&output);
        session.startRunning();
        // A native 720p format, so nothing scales. Set after startRunning, which would
        // otherwise apply the session preset over it.
        let format = device.formats().iter().find(|f| {
            let size = CMVideoFormatDescriptionGetDimensions(&f.formatDescription());
            (size.width, size.height) == (1280, 720)
        });
        device.lockForConfiguration().expect("lock camera");
        device.setActiveFormat(&format.expect("no native 720p camera format"));
        device.unlockForConfiguration();

        Camera {
            session,
            _delegate: delegate,
            _queue: queue,
        }
    }
}
