//! Something like speech in place of the microphone, for scripted runs: 1.5 s of buzzing
//! syllables, then 1.5 s of quiet. Only sent to the call, never played here.
use std::borrow::Cow;

use livekit::webrtc::audio_frame::AudioFrame;
use livekit::webrtc::audio_source::native::NativeAudioSource;
use livekit::webrtc::audio_source::{AudioSourceOptions, RtcAudioSource};

const RATE: u32 = 48000;

pub fn start() -> RtcAudioSource {
    let source = NativeAudioSource::new(AudioSourceOptions::default(), RATE, 1, 100);
    let out = source.clone();
    tokio::spawn(async move {
        let mut samples = (0..RATE * 3).cycle();
        loop {
            let data: Vec<i16> = samples.by_ref().take(480).map(voice).collect();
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

/// Pulses that ring and die away, like a throat's, so its peaks stand as far above its average
/// as a voice's do.
fn voice(n: u32) -> i16 {
    use std::f32::consts::{PI, TAU};
    let t = n as f32 / RATE as f32;
    if t >= 1.5 {
        return 0;
    }
    let pulse = t % (1. / 120.);
    let syllable = (t * 4. * PI).sin().abs();
    ((pulse * 600. * TAU).sin() * (-pulse * 500.).exp() * syllable * 0.6 * 32767.) as i16
}
