//! Turns how loud someone is into a few steady steps, quick to rise and slow to settle.
use std::time::Duration;

/// Steps above rest; 0 is silent.
pub const STEPS: u8 = 7;

const ATTACK: Duration = Duration::from_millis(80);
/// Settles in about 900 ms.
const RELEASE: Duration = Duration::from_millis(300);
/// How far past the midpoint between two steps the level must go to change step, so a level
/// sitting on the line doesn't flicker.
const HYSTERESIS: f32 = 0.05;

#[derive(Default)]
pub struct Voice {
    level: f32,
    step: u8,
}

impl Voice {
    /// Takes the loudness of the next `dt` of audio, linear from 0 to 1. -50 dB is silence and
    /// -18 dB is full. Returns the step if it changed.
    pub fn hear(&mut self, loudness: f32, dt: Duration) -> Option<u8> {
        let target = ((20. * loudness.log10() + 50.) / 32.).clamp(0., 1.);
        let time = if target > self.level { ATTACK } else { RELEASE };
        self.level += (target - self.level) * (1. - (-dt.as_secs_f32() / time.as_secs_f32()).exp());
        let at = self.level * STEPS as f32;
        let margin = 0.5 + HYSTERESIS * STEPS as f32;
        if (at - self.step as f32).abs() < margin {
            return None;
        }
        let step = at.round() as u8;
        (step != self.step).then(|| {
            self.step = step;
            step
        })
    }
}

/// Notices someone talking into a microphone that is off.
#[derive(Default)]
pub struct Unheard {
    voice: Voice,
    talked: Duration,
    quiet: Duration,
}

impl Unheard {
    /// From here on it is someone talking, and not the room.
    const TALKING: u8 = 2;
    const LONG: Duration = Duration::from_secs(1);
    /// A pause this short is within a sentence.
    const PAUSE: Duration = Duration::from_millis(600);

    /// Takes the same as `Voice`. True once a second while they talk, but not for a cough.
    pub fn hear(&mut self, loudness: f32, dt: Duration) -> bool {
        self.voice.hear(loudness, dt);
        if self.voice.step >= Self::TALKING {
            self.talked += dt;
            self.quiet = Duration::ZERO;
        } else {
            self.quiet += dt;
        }
        if self.quiet >= Self::PAUSE {
            self.talked = Duration::ZERO;
        }
        let told = self.talked >= Self::LONG;
        if told {
            self.talked = Duration::ZERO;
        }
        told
    }
}

pub fn rms(samples: &[i16]) -> f32 {
    let sum: f32 = samples.iter().map(|&s| (s as f32 / 32768.).powi(2)).sum();
    (sum / samples.len().max(1) as f32).sqrt()
}

// hear_ourselves (lib.rs): a fresh Voice per published mic, an event only when `hear` returns Some.
fn main() {
    let every = Duration::from_millis(100);
    let mut app_me_voice = 0u8;
    let mut old = Voice::default();
    for _ in 0..10 { if let Some(s) = old.hear(0.1, every) { app_me_voice = s; } }
    println!("talking on the old mic: app shows step {app_me_voice}");
    // retired: the select! drops hear_ourselves. The new one, muted (level 0), for 60 s.
    let mut new = Voice::default();
    let mut events = 0;
    for _ in 0..600 { if let Some(s) = new.hear(0.0, every) { app_me_voice = s; events += 1; } }
    println!("after 60 s silent on the new mic: {events} events, app still shows step {app_me_voice}");
}
