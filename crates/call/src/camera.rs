// Default camera into a Sink. Frames stay in the camera's CVPixelBuffer the
// whole way to the encoder.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

use block2::RcBlock;
use dispatch2::{DispatchQueue, DispatchRetained};
use livekit::webrtc::video_frame::{VideoFrame, VideoRotation, native::NativeBuffer};
use livekit::webrtc::video_source::native::NativeVideoSource;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Bool, ProtocolObject};
use objc2::{AllocAnyThread, DefinedClass, define_class, msg_send};
use objc2_av_foundation::{
    AVAuthorizationStatus, AVMediaTypeAudio,
    AVCaptureConnection, AVCaptureDevice, AVCaptureDeviceInput, AVCaptureDevicePosition,
    AVCaptureDeviceDiscoverySession, AVCaptureDeviceFormat, AVCaptureDeviceTypeBuiltInWideAngleCamera,
    AVCaptureDeviceTypeContinuityCamera, AVCaptureDeviceTypeDeskViewCamera,
    AVCaptureDeviceTypeExternal, AVCaptureOutput, AVCaptureSession, AVCaptureSystemUserInterface,
    AVCaptureVideoDataOutput, AVCaptureVideoDataOutputSampleBufferDelegate, AVMediaType,
    AVMediaTypeVideo,
};
use objc2_core_foundation::CFRetained;
use objc2_core_media::{CMSampleBuffer, CMVideoFormatDescriptionGetDimensions};
use objc2_core_video::{
    CVPixelBuffer,     kCVPixelBufferPixelFormatTypeKey, kCVPixelFormatType_420YpCbCr8BiPlanarFullRange,
};
use objc2_foundation::{NSArray, NSDictionary, NSNumber, NSObject, NSObjectProtocol, NSString};
use tokio::sync::{oneshot, watch};

use crate::Choice;

/// One camera picture.
#[derive(Clone)]
pub struct Picture(pub CFRetained<CVPixelBuffer>);

// CoreVideo buffers are reference counted atomically, and nobody writes to one after capture.
unsafe impl Send for Picture {}
unsafe impl Sync for Picture {}

/// Where camera pictures go: out to the call, and to our own view of ourselves.
#[derive(Clone)]
pub struct Sink {
    pub source: NativeVideoSource,
    pub own: watch::Sender<Option<Picture>>,
    /// A camera goes on giving pictures while it stops, which can take a while. Those count for nothing.
    pub on: Arc<AtomicBool>,
}

impl Sink {
    pub fn deliver(&self, image: CFRetained<CVPixelBuffer>) {
        if !self.on.load(Relaxed) {
            return;
        }
        self.own.send_replace(Some(Picture(image.clone())));
        // The wrapper adopts one reference, so hand it ours.
        let buffer = unsafe {
            NativeBuffer::from_cv_pixel_buffer(CFRetained::into_raw(image).as_ptr().cast())
        };
        self.source
            .capture_frame(&VideoFrame::new(VideoRotation::VideoRotation0, buffer));
    }
}

define_class!(
    #[unsafe(super(NSObject))]
    #[ivars = Sink]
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
            self.ivars().deliver(image);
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

/// Whether macOS lets us listen, as things are now.
pub fn mic_allowed() -> bool {
    unsafe { AVCaptureDevice::authorizationStatusForMediaType(AVMediaTypeAudio.unwrap()) == AVAuthorizationStatus::Authorized }
}

/// Keeps capture running until dropped.
pub struct Camera {
    session: Retained<AVCaptureSession>,
    device: Retained<AVCaptureDevice>,
    _delegate: Retained<Delegate>,
    _queue: DispatchRetained<DispatchQueue>,
}

impl Camera {
    /// Unplugged.
    pub fn gone(&self) -> bool {
        unsafe { !self.device.isConnected() }
    }
}

impl Drop for Camera {
    fn drop(&mut self) {
        unsafe { self.session.stopRunning() };
    }
}

/// The chosen camera, or the one to use when none is chosen or it is gone.
fn pick(chosen: Option<&str>) -> Option<Retained<AVCaptureDevice>> {
    unsafe {
        let video = AVMediaTypeVideo.unwrap();
        chosen
            .and_then(|id| AVCaptureDevice::deviceWithUniqueID(&NSString::from_str(id)))
            // The built-in one first: macOS's default can be a virtual camera, such as OBS's.
            .or_else(|| {
                AVCaptureDevice::defaultDeviceWithDeviceType_mediaType_position(
                    AVCaptureDeviceTypeBuiltInWideAngleCamera,
                    Some(video),
                    AVCaptureDevicePosition::Unspecified,
                )
            })
            .or_else(|| AVCaptureDevice::defaultDeviceWithMediaType(video))
    }
}

/// Every camera there is. Doesn't turn any on.
pub(crate) fn list(chosen: Option<&str>) -> Vec<Choice> {
    unsafe {
        let used = pick(chosen).map(|device| device.uniqueID());
        let types = NSArray::from_slice(&[
            AVCaptureDeviceTypeBuiltInWideAngleCamera,
            AVCaptureDeviceTypeExternal,
            AVCaptureDeviceTypeContinuityCamera,
            AVCaptureDeviceTypeDeskViewCamera,
        ]);
        AVCaptureDeviceDiscoverySession::discoverySessionWithDeviceTypes_mediaType_position(
            &types,
            AVMediaTypeVideo,
            AVCaptureDevicePosition::Unspecified,
        )
        .devices()
        .iter()
        .map(|device| Choice {
            id: device.uniqueID().to_string(),
            keep: device.uniqueID().to_string(),
            name: device.localizedName().to_string(),
            used: used.as_ref() == Some(&device.uniqueID()),
            effects: hd(&device)
                .is_some_and(|format| format.isPortraitEffectSupported() || format.isBackgroundReplacementSupported()),
        })
        .collect()
    }
}

/// A native 720p format, so nothing scales.
fn hd(device: &AVCaptureDevice) -> Option<Retained<AVCaptureDeviceFormat>> {
    unsafe {
        device.formats().iter().find(|format| {
            let size = CMVideoFormatDescriptionGetDimensions(&format.formatDescription());
            (size.width, size.height) == (1280, 720)
        })
    }
}

/// Opens macOS's own panel for blurring or replacing what is behind us. It changes the pictures
/// before we get them.
pub fn show_effects() {
    unsafe { AVCaptureDevice::showSystemUserInterface(AVCaptureSystemUserInterface::VideoEffects) };
}

/// Whether macOS changes our pictures before we get them. Setting that up takes it seconds.
pub fn has_effects() -> bool {
    unsafe {
        AVCaptureDevice::isBackgroundReplacementEnabled()
            || AVCaptureDevice::isPortraitEffectEnabled()
            || AVCaptureDevice::isStudioLightEnabled()
            // On unless someone turned them off, and they load as much as the others do.
            || AVCaptureDevice::reactionEffectsEnabled()
    }
}

/// Grants access before starting: callers can check whether the camera is still wanted
/// after a potentially long system permission prompt.
pub fn allowed() -> bool {
    request_access(unsafe { AVMediaTypeVideo }.unwrap()).blocking_recv().unwrap_or(false)
}

/// Starts the camera, at native 720p if it has that, delivered as `420f`.
/// The caller has already obtained permission.
pub fn start(sink: Sink, chosen: Option<&str>) -> Result<Camera, String> {
    unsafe {

        let device = pick(chosen).ok_or("no camera")?;
        eprintln!("camera: {}", device.localizedName());
        let input = AVCaptureDeviceInput::deviceInputWithDevice_error(&device)
            .map_err(|e| format!("open camera: {}", e.localizedDescription()))?;

        let output = AVCaptureVideoDataOutput::new();
        // CFString and NSString are toll-free bridged.
        let key = &*(kCVPixelBufferPixelFormatTypeKey as *const _ as *const NSString);
        let format = NSNumber::new_u32(kCVPixelFormatType_420YpCbCr8BiPlanarFullRange);
        let settings = NSDictionary::<NSString, AnyObject>::from_slices(&[key], &[&format]);
        output.setVideoSettings(Some(&settings));

        let delegate: Retained<Delegate> =
            msg_send![super(Delegate::alloc().set_ivars(sink)), init];
        let queue = DispatchQueue::new("dev.aerogel.camera", None);
        output.setSampleBufferDelegate_queue(
            Some(ProtocolObject::from_ref(&*delegate)),
            Some(&queue),
        );

        let session = AVCaptureSession::new();
        if !(session.canAddInput(&input) && session.canAddOutput(&output)) {
            return Err("camera can't be added to a capture session".into());
        }
        session.addInput(&input);
        session.addOutput(&output);
        // Without a 720p one, the camera's own size is sent as it is.
        let format = hd(&device);
        if let Some(format) = &format {
            device
                .lockForConfiguration()
                .map_err(|e| format!("lock camera: {}", e.localizedDescription()))?;
            device.setActiveFormat(format);
        }
        // Holding the lock keeps it from applying the session preset over that size.
        session.startRunning();
        if format.is_some() {
            device.unlockForConfiguration();
        }
        Ok(Camera { session, device, _delegate: delegate, _queue: queue })
    }
}
