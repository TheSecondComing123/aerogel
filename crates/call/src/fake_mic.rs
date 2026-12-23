//! Something like speech in place of the microphone, for scripted runs: 1.5 s of a vowel,
//! then 1.5 s of quiet. Only sent to the call, never played here.
use std::borrow::Cow;

use livekit::webrtc::audio_frame::AudioFrame;
use livekit::webrtc::audio_source::native::NativeAudioSource;
use livekit::webrtc::audio_source::{AudioSourceOptions, RtcAudioSource};

use crate::vowel::vowel;

const RATE: u32 = 48000;

pub fn start() -> RtcAudioSource {
    let source = NativeAudioSource::new(AudioSourceOptions::default(), RATE, 1, 100);
    let out = source.clone();
    tokio::spawn(async move {
        let voice = vowel(RATE).into_iter().cycle().take(RATE as usize * 3 / 2).map(|x| (x * 0.6 * 32767.) as i16);
        let mut samples = voice.chain(std::iter::repeat_n(0, RATE as usize * 3 / 2)).cycle();
        loop {
            let data: Vec<i16> = samples.by_ref().take(480).collect();
            let frame = AudioFrame {
                data: Cow::Owned(data),
                sample_rate: RATE,
                num_channels: 1,
                samples_per_channel: 480,
            };
            // Waits when the source's queue is full, which paces the loop.
            if out.capture_frame(&frame).await.is_err() {
                return;
            }
        }
    });
    RtcAudioSource::Native(source)
}
