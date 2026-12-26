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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn talking_is_noticed_but_not_a_cough() {
        // Loudness and for how long, and how often we'd say so.
        let told = |heard: &[(f32, u64)]| {
            let mut unheard = Unheard::default();
            let frames = heard.iter().flat_map(|&(loudness, ms)| (0..ms / 10).map(move |_| loudness));
            frames.filter(|&loudness| unheard.hear(loudness, Duration::from_millis(10))).count()
        };
        assert_eq!(told(&[(0.001, 10_000)]), 0, "an empty room");
        assert_eq!(told(&[(0.3, 200), (0.001, 2000), (0.3, 200), (0.001, 2000)]), 0, "coughs");
        assert_eq!(told(&[(0.1, 700), (0.001, 200), (0.1, 700)]), 1, "a sentence");
        assert_eq!(told(&[(0.1, 5100)]), 4 + 1, "someone who goes on");
    }

    /// Hears `ms` of one loudness in 10 ms frames, returning each step change and when it came.
    fn hear(voice: &mut Voice, loudness: f32, ms: u64) -> Vec<(u64, u8)> {
        (10..=ms)
            .step_by(10)
            .filter_map(|t| {
                let step = voice.hear(loudness, Duration::from_millis(10))?;
                Some((t, step))
            })
            .collect()
    }

    fn db(db: f32) -> f32 {
        10f32.powf(db / 20.)
    }

    #[test]
    fn rises_fast_and_settles_slowly() {
        let mut voice = Voice::default();
        let up = hear(&mut voice, db(-14.), 1000);
        assert_eq!(up.last().unwrap().1, STEPS);
        assert!(up.last().unwrap().0 <= 350, "{up:?}");
        let down = hear(&mut voice, 0., 2000);
        assert!(down.is_sorted_by(|a, b| a.1 > b.1), "{down:?}");
        assert_eq!(down.last().unwrap().1, 0);
        assert!((800..=1200).contains(&down.last().unwrap().0), "{down:?}");
    }

    #[test]
    fn louder_is_heavier() {
        let step = |level| {
            hear(&mut Voice::default(), db(level), 2000)
                .last()
                .map_or(0, |s| s.1)
        };
        assert_eq!(step(-60.), 0);
        assert!(0 < step(-38.) && step(-38.) < step(-28.) && step(-28.) < step(-14.));
    }

    #[test]
    fn a_level_on_the_line_does_not_flicker() {
        let mut voice = Voice::default();
        let at = |step: f32| db(step / STEPS as f32 * 32. - 50.);
        hear(&mut voice, at(3.5), 1000);
        let mut changes = 0;
        for i in 0..50 {
            // A third of a step either way.
            let wobble = if i % 2 == 0 { 3.2 } else { 3.8 };
            changes += hear(&mut voice, at(wobble), 100).len();
        }
        assert!(changes <= 1, "{changes}");
    }

    #[test]
    fn measures_a_square_wave_at_its_height() {
        assert_eq!(rms(&[16384, -16384]), 0.5);
        assert_eq!(rms(&[]), 0.);
    }
}
