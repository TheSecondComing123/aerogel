//! What the window or screen we share sounds like, without the call itself. WebRTC only takes its
//! picture, so this listens next to it, to what the same picker gave us.
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use block2::RcBlock;
use dispatch2::{DispatchQueue, DispatchRetained};
use livekit::webrtc::audio_source::AudioSourceOptions;
use livekit::webrtc::audio_source::native::NativeAudioSource;
use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject, NSObject};
use objc2::{AnyThread, DefinedClass, define_class, msg_send};
use objc2_core_audio_types::{kAudioFormatFlagIsFloat, kAudioFormatFlagIsNonInterleaved};
use objc2_core_media::{CMAudioFormatDescriptionGetStreamBasicDescription, CMSampleBuffer, CMTime, CMTimeFlags};
use objc2_foundation::NSError;
use tokio::sync::oneshot;

use crate::ear::RATE;
use crate::send_whole;

const CHANNELS: u32 = 2;
/// SCStreamOutputTypeAudio.
const AUDIO: isize = 1;

type Hear = Arc<dyn Fn(&[i16]) + Send + Sync>;
type Ready = Arc<Mutex<Option<oneshot::Sender<Result<(), String>>>>>;

struct Filter(Retained<AnyObject>);
// SAFETY: a filter doesn't change once it is made.
unsafe impl Send for Filter {}

struct State {
    /// What was picked last.
    filter: Option<Filter>,
    /// Set while its sound is wanted.
    wanted: Option<(Hear, Ready)>,
    stream: Option<Stream>,
}

static STATE: Mutex<State> = Mutex::new(State { filter: None, wanted: None, stream: None });

impl State {
    fn listen(&mut self) {
        self.stream = None;
        let Some((hear, ready)) = &self.wanted else { return };
        let started = match &self.filter {
            Some(filter) => Stream::start(filter, hear.clone(), ready.clone()).map(|stream| self.stream = Some(stream)),
            None => Err("nothing was picked".into()),
        };
        if let Err(e) = started {
            answer(ready, Err(e));
        }
    }
}

fn answer(ready: &Ready, how: Result<(), String>) {
    if let Err(e) = &how {
        eprintln!("share sound: {e}");
    }
    if let Some(ready) = ready.lock().unwrap().take() {
        ready.send(how).ok();
    }
}

/// Something was picked, the first time or instead.
pub fn picked(filter: Retained<AnyObject>) {
    let mut state = STATE.lock().unwrap();
    state.filter = Some(Filter(filter));
    state.listen();
}

/// Listens until dropped. There is only ever one, as with what we share.
pub struct Sound {
    pub source: NativeAudioSource,
    /// Whether macOS lets us, once it knows.
    pub ready: Option<oneshot::Receiver<Result<(), String>>>,
    /// Takes the track back when it is dropped.
    pub published: Option<oneshot::Sender<()>>,
}

impl Drop for Sound {
    fn drop(&mut self) {
        let mut state = STATE.lock().unwrap();
        state.wanted = None;
        state.stream = None;
    }
}

/// Nothing is heard while `paused`.
pub fn start(paused: Arc<AtomicBool>) -> Sound {
    let source = NativeAudioSource::new(AudioSourceOptions::default(), RATE, CHANNELS, 0);
    let (tx, ready) = oneshot::channel();
    let (to, left) = (source.clone(), Mutex::new(Vec::new()));
    let hear: Hear = Arc::new(move |samples| {
        if !paused.load(Ordering::Acquire) {
            let mut left = left.lock().unwrap();
            left.extend_from_slice(samples);
            send_whole(&mut left, &to, CHANNELS);
        }
    });
    let sound = Sound { source, ready: Some(ready), published: None };
    #[cfg(feature = "fake-camera")]
    if std::env::var_os("AEROGEL_FAKE_SHARE").is_some() {
        tx.send(Ok(())).ok();
        fake(Arc::downgrade(&hear));
        STATE.lock().unwrap().wanted = Some((hear, Ready::default()));
        return sound;
    }
    let mut state = STATE.lock().unwrap();
    state.wanted = Some((hear, Arc::new(Mutex::new(Some(tx)))));
    state.listen();
    drop(state);
    sound
}

/// A vowel that doesn't end, louder on the left. Only sent, never played here.
#[cfg(feature = "fake-camera")]
fn fake(hear: std::sync::Weak<dyn Fn(&[i16]) + Send + Sync>) {
    tokio::spawn(async move {
        let mut voice = crate::vowel::vowel(RATE).into_iter().cycle();
        let mut each = tokio::time::interval(std::time::Duration::from_millis(10));
        while let Some(hear) = hear.upgrade() {
            let samples: Vec<i16> = voice.by_ref().take(RATE as usize / 100).flat_map(|x| [0.6, 0.2].map(|loud| (x * loud * 32767.) as i16)).collect();
            hear(&samples);
            drop(hear);
            each.tick().await;
        }
    });
}

define_class!(
    // SAFETY: NSObject asks nothing of its subclasses.
    #[unsafe(super(NSObject))]
    #[name = "AerogelShareSound"]
    #[ivars = Hear]
    struct Output;

    impl Output {
        #[unsafe(method(stream:didOutputSampleBuffer:ofType:))]
        fn output(&self, _stream: &AnyObject, sample: &CMSampleBuffer, kind: isize) {
            if kind == AUDIO && let Some(samples) = read(sample) {
                (self.ivars())(&samples);
            }
        }
    }
);

struct Stream {
    stream: Retained<AnyObject>,
    _output: Retained<Output>,
    _queue: DispatchRetained<DispatchQueue>,
}

// SAFETY: a stream can be started and stopped from any thread, and that is all we do with it.
unsafe impl Send for Stream {}

impl Stream {
    fn start(filter: &Filter, hear: Hear, ready: Ready) -> Result<Self, String> {
        let class = |name| AnyClass::get(name).ok_or("this macOS can't");
        // SAFETY: the selectors and types are those of SCStreamConfiguration and SCStream.
        unsafe {
            let how: Retained<AnyObject> = msg_send![class(c"SCStreamConfiguration")?, new];
            let _: () = msg_send![&how, setCapturesAudio: true];
            // Or everyone would hear themselves again.
            let _: () = msg_send![&how, setExcludesCurrentProcessAudio: true];
            let _: () = msg_send![&how, setSampleRate: RATE as isize];
            let _: () = msg_send![&how, setChannelCount: CHANNELS as isize];
            // There is no stream without a picture, so the least of it.
            let _: () = msg_send![&how, setWidth: 2usize];
            let _: () = msg_send![&how, setHeight: 2usize];
            let _: () = msg_send![&how, setMinimumFrameInterval: CMTime { value: 60, timescale: 1, flags: CMTimeFlags::Valid, epoch: 0 }];
            let stream: Retained<AnyObject> = {
                let made: objc2::rc::Allocated<AnyObject> = msg_send![class(c"SCStream")?, alloc];
                msg_send![made, initWithFilter: &*filter.0, configuration: &*how, delegate: None::<&AnyObject>]
            };
            let output: Retained<Output> = msg_send![super(Output::alloc().set_ivars(hear)), init];
            let queue = DispatchQueue::new("dev.aerogel.share-sound", None);
            let added: Result<(), Retained<NSError>> =
                msg_send![&stream, addStreamOutput: &*output, type: AUDIO, sampleHandlerQueue: &*queue, error: _];
            added.map_err(|e| e.localizedDescription().to_string())?;
            let done = RcBlock::new(move |error: *mut NSError| {
                answer(&ready, error.as_ref().map_or(Ok(()), |e| Err(e.localizedDescription().to_string())));
            });
            let _: () = msg_send![&stream, startCaptureWithCompletionHandler: &*done];
            Ok(Self { stream, _output: output, _queue: queue })
        }
    }
}

impl Drop for Stream {
    fn drop(&mut self) {
        // SAFETY: the handler may be left out.
        let _: () = unsafe { msg_send![&self.stream, stopCaptureWithCompletionHandler: None::<&block2::Block<dyn Fn(*mut NSError)>>] };
    }
}

fn read(sample: &CMSampleBuffer) -> Option<Vec<i16>> {
    // SAFETY: the description lives as long as the sample, and `samples` has room for what is copied.
    unsafe {
        let format = sample.format_description()?;
        let format = CMAudioFormatDescriptionGetStreamBasicDescription(&format).as_ref()?;
        if format.mFormatFlags & kAudioFormatFlagIsFloat == 0 || format.mBitsPerChannel != 32 {
            return None;
        }
        let data = sample.data_buffer()?;
        let mut samples = vec![0f32; data.data_length() / 4];
        let to = std::ptr::NonNull::new(samples.as_mut_ptr())?.cast();
        if data.copy_data_bytes(0, samples.len() * 4, to) != 0 {
            return None;
        }
        Some(pairs(&samples, format.mChannelsPerFrame as usize, format.mFormatFlags & kAudioFormatFlagIsNonInterleaved != 0))
    }
}

/// Left and right in turn. Both are the same if there is only one, and more than two are left out.
fn pairs(samples: &[f32], channels: usize, planar: bool) -> Vec<i16> {
    let channels = channels.max(1);
    let length = samples.len() / channels;
    let at = |i: usize, channel: usize| {
        let sample = if planar { samples[channel * length + i] } else { samples[i * channels + channel] };
        // Stops at the loudest there is.
        (sample * 32767.) as i16
    };
    (0..length).flat_map(|i| [at(i, 0), at(i, 1.min(channels - 1))]).collect()
}

#[cfg(test)]
mod tests {
    use objc2::runtime::Bool;
    use objc2::sel;

    use super::*;

    #[test]
    fn left_and_right_take_turns() {
        let full = 32767;
        assert_eq!(pairs(&[1., 0., -1., 2.], 2, false), [full, 0, -full, full]);
        assert_eq!(pairs(&[1., 0., -1., 2.], 2, true), [full, -full, 0, full]);
        assert_eq!(pairs(&[1., 0.], 1, true), [full, full, 0, 0]);
        assert_eq!(pairs(&[1., 0., 1., 0., 1., 0.], 3, false), [full, 0, 0, full]);
    }

    #[test]
    fn macos_has_what_we_ask_for() {
        // It is loaded when first needed.
        crate::place::watch();
        let class = |name| AnyClass::get(name).unwrap();
        let how = class(c"SCStreamConfiguration");
        for flag in [sel!(setCapturesAudio:), sel!(setExcludesCurrentProcessAudio:)] {
            how.verify_sel::<(Bool,), ()>(flag).unwrap();
        }
        for number in [sel!(setSampleRate:), sel!(setChannelCount:)] {
            how.verify_sel::<(isize,), ()>(number).unwrap();
        }
        how.verify_sel::<(usize,), ()>(sel!(setWidth:)).unwrap();
        how.verify_sel::<(CMTime,), ()>(sel!(setMinimumFrameInterval:)).unwrap();
        let stream = class(c"SCStream");
        for call in [
            sel!(initWithFilter:configuration:delegate:),
            sel!(addStreamOutput:type:sampleHandlerQueue:error:),
            sel!(startCaptureWithCompletionHandler:),
            sel!(stopCaptureWithCompletionHandler:),
        ] {
            assert!(stream.instance_method(call).is_some(), "{call:?}");
        }
    }
}
