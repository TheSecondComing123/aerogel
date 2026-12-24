//! Tells someone talking from a dog, a keyboard or a door. This is Silero VAD 6 (MIT, (c) 2020
//! Silero Team, see speech.LICENSE), a small network that says how likely a bit of sound is speech. Running it here
//! takes far less room than a runtime for any network would.
use std::array::from_fn;
use std::f32::consts::TAU;
use std::sync::LazyLock;

/// Samples a second, one channel.
pub const RATE: u32 = 16000;
/// It hears this many samples at a time, 32 ms, along with the last few from before.
const CHUNK: usize = 512;
const BEFORE: usize = 64;
/// The first step takes sound apart into this many pitches, a window at a time.
const WINDOW: usize = 256;
const PITCHES: usize = WINDOW / 2 + 1;
const MEMORY: usize = 128;

/// From here on it counts as speech. Lower lets more noise through, higher starts later.
const SURE: f32 = 0.8;
/// Speech has gaps, so it goes on for this many chunks after the last one that was speech.
const HOLD: u8 = 6;

/// What each output takes from every input, one output after the other, and what is added.
struct Layer {
    weights: Vec<f32>,
    bias: Vec<f32>,
}

struct Net {
    fft: Fft,
    /// Each looks at three moments in a row.
    layers: [Layer; 4],
    input: Layer,
    memory: Layer,
    answer: Layer,
}

static NET: LazyLock<Net> = LazyLock::new(|| {
    let mut numbers = include_bytes!("speech.bin").as_chunks().0.iter().map(|&b| f32::from_le_bytes(b));
    let mut layer = |inputs: usize, outputs: usize| Layer {
        weights: numbers.by_ref().take(inputs * outputs).collect(),
        bias: numbers.by_ref().take(outputs).collect(),
    };
    let layers = [(PITCHES, 128), (128, 64), (64, 64), (64, MEMORY)].map(|(inputs, outputs)| layer(inputs * 3, outputs));
    // The file has the weights of both first, then what is added.
    let mut both = layer(MEMORY * 2, MEMORY * 4);
    let memory = Layer { weights: both.weights.split_off(MEMORY * MEMORY * 4), bias: layer(0, MEMORY * 4).bias };
    let answer = layer(MEMORY, 1);
    Net { fft: Fft::new(), layers, input: both, memory, answer }
});

/// Real-valued, Hann-windowed 256-point Fourier transform. The original direct DFT computed
/// every pitch separately, including for each silent microphone: 66,048 multiply-adds per
/// window. A radix-2 FFT instead needs 1,024 butterflies.
struct Fft {
    fade: [f32; WINDOW],
    roots: [(f32, f32); WINDOW / 2],
    reverse: [usize; WINDOW],
}

impl Fft {
    fn new() -> Self {
        let turn = |t: usize| TAU * t as f32 / WINDOW as f32;
        Self {
            fade: from_fn(|t| 0.5 - 0.5 * turn(t).cos()),
            roots: from_fn(|t| {
                let (sin, cos) = (-turn(t)).sin_cos();
                (cos, sin)
            }),
            reverse: from_fn(|i: usize| i.reverse_bits() >> (usize::BITS - WINDOW.ilog2())),
        }
    }

    fn pitches(&self, sound: &[f32]) -> Vec<f32> {
        let mut real: [f32; WINDOW] = from_fn(|i| {
            let r = self.reverse[i];
            sound[r] * self.fade[r]
        });
        let mut imag = [0.; WINDOW];
        let mut width = 2;
        while width <= WINDOW {
            let half = width / 2;
            for start in (0..WINDOW).step_by(width) {
                for i in 0..half {
                    let (c, s) = self.roots[i * WINDOW / width];
                    let a = start + i;
                    let b = a + half;
                    let r = c * real[b] - s * imag[b];
                    let j = s * real[b] + c * imag[b];
                    real[b] = real[a] - r;
                    imag[b] = imag[a] - j;
                    real[a] += r;
                    imag[a] += j;
                }
            }
            width *= 2;
        }
        (0..PITCHES).map(|i| real[i].hypot(imag[i])).collect()
    }
}

fn dot(a: &[f32], b: &[f32]) -> f32 {
    // Eight sums at once, or the compiler has to add in order.
    let (a, more_a) = a.as_chunks::<8>();
    let (b, more_b) = b.as_chunks::<8>();
    let mut sums = [0.; 8];
    for (a, b) in a.iter().zip(b) {
        for i in 0..8 {
            sums[i] += a[i] * b[i];
        }
    }
    sums.iter().sum::<f32>() + more_a.iter().zip(more_b).map(|(a, b)| a * b).sum::<f32>()
}

impl Layer {
    fn run(&self, input: &[f32]) -> impl Iterator<Item = f32> {
        self.weights.chunks_exact(input.len()).zip(&self.bias).map(move |(weights, bias)| dot(weights, input) + bias)
    }

    /// Runs over every `step`th moment together with the ones beside it.
    fn slide(&self, moments: &[Vec<f32>], step: usize) -> Vec<Vec<f32>> {
        let at = |t: usize, i: usize| moments.get(t).map_or(0., |moment| moment[i]);
        (0..moments.len())
            .step_by(step)
            .map(|t| {
                let near: Vec<f32> = (0..moments[t].len()).flat_map(|i| [at(t.wrapping_sub(1), i), at(t, i), at(t + 1, i)]).collect();
                self.run(&near).map(|x| x.max(0.)).collect()
            })
            .collect()
    }
}

fn squash(x: f32) -> f32 {
    1. / (1. + (-x).exp())
}

pub struct Speech {
    /// The end of the last chunk, and what came since.
    heard: Vec<f32>,
    short: [f32; MEMORY],
    long: [f32; MEMORY],
    left: u8,
}

impl Default for Speech {
    fn default() -> Self {
        Self { heard: vec![0.; BEFORE], short: [0.; MEMORY], long: [0.; MEMORY], left: 0 }
    }
}

impl Speech {
    /// Takes the next bit of sound, at `RATE`. Returns whether someone is talking.
    pub fn hear(&mut self, samples: &[i16]) -> bool {
        self.heard.extend(samples.iter().map(|&s| s as f32 / 32768.));
        while self.heard.len() >= BEFORE + CHUNK {
            self.left = if self.likely() >= SURE { HOLD } else { self.left.saturating_sub(1) };
            self.heard.drain(..CHUNK);
        }
        self.left > 0
    }

    /// How likely the next chunk is speech, from 0 to 1.
    fn likely(&mut self) -> f32 {
        let net = &*NET;
        let mut sound = self.heard[..BEFORE + CHUNK].to_vec();
        // The end is mirrored, so the last window is full.
        sound.extend((0..BEFORE).map(|i| self.heard[BEFORE + CHUNK - 2 - i]));
        let mut moments: Vec<Vec<f32>> = sound.windows(WINDOW).step_by(WINDOW / 2).map(|window| net.fft.pitches(window)).collect();
        for (layer, step) in net.layers.iter().zip([1, 2, 2, 1]) {
            moments = layer.slide(&moments, step);
        }
        // What to let in, what to keep, what is new and what to say, for each number remembered.
        let gates: Vec<f32> = net.input.run(&moments[0]).zip(net.memory.run(&self.short)).map(|(a, b)| a + b).collect();
        let gate = |which: usize, i: usize| gates[which * MEMORY + i];
        self.long = from_fn(|i| squash(gate(1, i)) * self.long[i] + squash(gate(0, i)) * gate(2, i).tanh());
        self.short = from_fn(|i| squash(gate(3, i)) * self.long[i].tanh());
        squash(net.answer.run(&self.short.map(|x| x.max(0.))).sum())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vowel::vowel;

    #[test]
    fn fft_matches_direct_dft() {
        let fft = Fft::new();
        let signals: [[f32; WINDOW]; 4] = [
            [0.; WINDOW],
            from_fn(|i| if i == 73 { 0.75 } else { 0. }),
            from_fn(|i| (TAU * 11.3 * i as f32 / WINDOW as f32).cos()),
            from_fn(|i| ((i * 1471 % 1637) as f32 / 1637.) * 2. - 1.),
        ];
        for sound in signals {
            let spectrum = fft.pitches(&sound);
            for (pitch, got) in spectrum.into_iter().enumerate() {
                let (r, j) = sound.iter().enumerate().fold((0f32, 0f32), |(r, j), (i, x)| {
                    let angle = TAU * (pitch * i % WINDOW) as f32 / WINDOW as f32;
                    let (sin, cos) = angle.sin_cos();
                    let x = x * fft.fade[i];
                    (r + x * cos, j + x * sin)
                });
                let expected = r.hypot(j);
                assert!((got - expected).abs() < 0.0001, "pitch {pitch}: {got}, not {expected}");
            }
        }
    }

    fn voice() -> Vec<i16> {
        vowel(RATE).iter().map(|x| (x * 0.4 * 32767.).round_ties_even() as i16).collect()
    }

    /// The numbers are what ONNX Runtime gets from the original file.
    #[test]
    fn answers_like_the_original() {
        let want = [0.556, 0.56, 0.557, 0.473, 0.802, 0.937, 0.962, 0.972, 0.977, 0.967, 0.811, 0.834, 0.968, 0.991, 0.988, 0.979];
        let mut speech = Speech::default();
        speech.heard.extend(voice().iter().map(|&s| s as f32 / 32768.));
        for (i, want) in want.into_iter().enumerate() {
            let got = speech.likely();
            speech.heard.drain(..CHUNK);
            assert!((got - want).abs() < 0.001, "chunk {i}: {got}, not {want}");
        }
    }

    #[test]
    fn a_click_is_not_talking() {
        let mut speech = Speech::default();
        let clicks: Vec<i16> = (0..RATE as i16 * 2).map(|i| if i % 4000 < 40 { (i % 7 - 3) * 6000 } else { 0 }).collect();
        assert!(clicks.chunks(160).all(|bit| !speech.hear(bit)));
        // It comes in tens of milliseconds, and goes on a little after the end.
        assert!(voice().chunks(160).any(|bit| speech.hear(bit)));
        let quiet = (1..).find(|_| !speech.hear(&[0; 160])).unwrap();
        assert!(quiet <= 30, "{quiet}");
    }
}
