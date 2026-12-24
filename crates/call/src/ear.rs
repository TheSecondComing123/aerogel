//! What a microphone hears, for us and nobody else: libwebrtc's own only listens once it sends.
use std::ptr::{NonNull, null, null_mut};
use std::sync::Mutex;

use dispatch2::{DispatchQueue, DispatchRetained};
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, ProtocolObject};
use objc2::{AllocAnyThread, DefinedClass, define_class, msg_send};
use objc2_av_foundation::{
    AVCaptureAudioDataOutput, AVCaptureAudioDataOutputSampleBufferDelegate, AVCaptureConnection, AVCaptureDevice,
    AVCaptureDeviceInput, AVCaptureOutput, AVCaptureSession, AVMediaTypeAudio,
};
use objc2_avf_audio::{
    AVFormatIDKey, AVLinearPCMBitDepthKey, AVLinearPCMIsBigEndianKey, AVLinearPCMIsFloatKey, AVLinearPCMIsNonInterleaved,
    AVNumberOfChannelsKey, AVSampleRateKey,
};
use objc2_core_audio::{
    AudioObjectGetPropertyData, AudioObjectPropertyAddress, kAudioDevicePropertyDeviceUID,
    kAudioObjectPropertyElementMain, kAudioObjectPropertyScopeGlobal,
};
use objc2_core_audio_types::kAudioFormatLinearPCM;
use objc2_core_foundation::{CFRetained, CFString};
use objc2_core_media::CMSampleBuffer;
use objc2_foundation::{NSDictionary, NSNumber, NSObject, NSObjectProtocol, NSString};

/// Samples a second, on one channel.
pub const RATE: u32 = 48_000;

type Hear = Mutex<Box<dyn FnMut(&[i16]) + Send>>;

define_class!(
    #[unsafe(super(NSObject))]
    #[ivars = Hear]
    struct Delegate;

    unsafe impl NSObjectProtocol for Delegate {}

    unsafe impl AVCaptureAudioDataOutputSampleBufferDelegate for Delegate {
        #[unsafe(method(captureOutput:didOutputSampleBuffer:fromConnection:))]
        fn did_output(&self, _: &AVCaptureOutput, sample: &CMSampleBuffer, _: &AVCaptureConnection) {
            let Some(data) = (unsafe { sample.data_buffer() }) else {
                return;
            };
            let (mut bytes, mut start) = (0, null_mut());
            if unsafe { data.data_pointer(0, &mut bytes, null_mut(), &mut start) } != 0 {
                return;
            }
            // SAFETY: the settings below ask for 16 bits a sample, and `data` lives as long as this.
            let samples = unsafe { std::slice::from_raw_parts(start.cast::<i16>(), bytes / 2) };
            (self.ivars().lock().unwrap())(samples);
        }
    }
);

/// Listens until dropped.
pub struct Ear {
    session: Retained<AVCaptureSession>,
    device: Retained<AVCaptureDevice>,
    _delegate: Retained<Delegate>,
    _queue: DispatchRetained<DispatchQueue>,
}

impl Ear {
    /// Unplugged.
    pub fn gone(&self) -> bool {
        unsafe { !self.device.isConnected() }
    }
}

impl Drop for Ear {
    fn drop(&mut self) {
        unsafe { self.session.stopRunning() };
    }
}

/// On the microphone with this `uid`, or else the system's. Only once macOS lets us.
pub fn start(uid: Option<&str>, hear: impl FnMut(&[i16]) + Send + 'static) -> Result<Ear, String> {
    unsafe {
        let device = uid
            .and_then(|uid| AVCaptureDevice::deviceWithUniqueID(&NSString::from_str(uid)))
            .or_else(|| AVCaptureDevice::defaultDeviceWithMediaType(AVMediaTypeAudio.unwrap()))
            .ok_or("no microphone")?;
        let input = AVCaptureDeviceInput::deviceInputWithDevice_error(&device).map_err(|e| e.localizedDescription().to_string())?;
        let output = AVCaptureAudioDataOutput::new();
        let (number, no) = (NSNumber::new_u32, NSNumber::new_bool(false));
        let settings: [(_, Retained<NSNumber>); 7] = [
            (AVFormatIDKey, number(kAudioFormatLinearPCM)),
            (AVSampleRateKey, number(RATE)),
            (AVNumberOfChannelsKey, number(1)),
            (AVLinearPCMBitDepthKey, number(16)),
            (AVLinearPCMIsFloatKey, no.clone()),
            (AVLinearPCMIsBigEndianKey, no.clone()),
            (AVLinearPCMIsNonInterleaved, no),
        ];
        let keys = settings.each_ref().map(|(key, _)| key.unwrap());
        let values = settings.each_ref().map(|(_, value)| &***value as &AnyObject);
        output.setAudioSettings(Some(&NSDictionary::<NSString, AnyObject>::from_slices(&keys, &values)));

        let delegate: Retained<Delegate> = msg_send![super(Delegate::alloc().set_ivars(Mutex::new(Box::new(hear)))), init];
        let queue = DispatchQueue::new("dev.aerogel.ear", None);
        output.setSampleBufferDelegate_queue(Some(ProtocolObject::from_ref(&*delegate)), Some(&queue));
        let session = AVCaptureSession::new();
        if !(session.canAddInput(&input) && session.canAddOutput(&output)) {
            return Err("the microphone can't be added to a capture session".into());
        }
        session.addInput(&input);
        session.addOutput(&output);
        session.startRunning();
        Ok(Ear { session, device, _delegate: delegate, _queue: queue })
    }
}

/// What the rest of macOS calls the audio device with this `Choice::id`. None for the system's.
pub fn uid(id: &str) -> Option<String> {
    let device = id.parse().ok()?;
    let mut address = AudioObjectPropertyAddress {
        mSelector: kAudioDevicePropertyDeviceUID,
        mScope: kAudioObjectPropertyScopeGlobal,
        mElement: kAudioObjectPropertyElementMain,
    };
    let mut name: *mut CFString = null_mut();
    let mut size = size_of_val(&name) as u32;
    // SAFETY: this property is one string, which is ours to release.
    unsafe {
        let failed = AudioObjectGetPropertyData(device, NonNull::from(&mut address), 0, null(), NonNull::from(&mut size), NonNull::from(&mut name).cast());
        let name = NonNull::new(name).filter(|_| failed == 0)?;
        Some(CFRetained::from_raw(name).to_string())
    }
}
