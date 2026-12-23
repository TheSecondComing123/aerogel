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
        let turns = voice.chain(std::iter::repeat_n(0, RATE as usize * 3 / 2)).cycle();
        // Or what is in a file, once: samples and nothing else.
        let file = std::env::var("AEROGEL_FAKE_MIC").ok().and_then(|file| std::fs::read(file).ok());
        let mut samples: Box<dyn Iterator<Item = i16> + Send> = match file {
            Some(file) => {
                let said: Vec<i16> = file.as_chunks().0.iter().map(|&b| i16::from_le_bytes(b)).collect();
                Box::new(said.into_iter().chain(std::iter::repeat(0)))
            }
            None => Box::new(turns),
        };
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
