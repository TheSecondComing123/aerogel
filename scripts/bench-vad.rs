// Standalone benchmark: rustc --edition=2024 -O scripts/bench-vad.rs -o /tmp/bench-vad
// --decisions emits the exact classifier output, for comparison with another revision.
#[path = "../crates/call/src/speech.rs"]
mod speech;
#[path = "../crates/call/src/vowel.rs"]
mod vowel;
use std::{hint::black_box, time::Instant};

fn main() {
    let mut seed = 1234567u32;
    let voice: Vec<i16> = vowel::vowel(speech::RATE).into_iter()
        .map(|x| (x * 0.4 * 32767.).round_ties_even() as i16).collect();
    let mut data = vec![0i16; speech::RATE as usize * 20];
    for (i, x) in data.iter_mut().enumerate() {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        *x = match i / speech::RATE as usize % 4 {
            0 => voice[i % voice.len()],
            1 => ((seed >> 16) as i16) / 64,
            2 => if i % 4000 < 40 { (i as i16 % 7 - 3) * 1000 } else { 0 },
            _ => 0,
        };
    }
    let mut speech = speech::Speech::default();
    if std::env::args().any(|arg| arg == "--decisions") {
        for frame in data.chunks(160) {
            print!("{}", u8::from(speech.hear(frame)));
        }
        println!();
        return;
    }
    for frame in data.chunks(160) {
        black_box(speech.hear(black_box(frame)));
    }
    for _ in 0..5 {
        let start = Instant::now();
        let mut voiced = 0;
        // 100 simulated audio seconds per measured iteration.
        for _ in 0..5 {
            let mut speech = speech::Speech::default();
            for frame in data.chunks(160) {
                voiced += usize::from(black_box(speech.hear(black_box(frame))));
            }
        }
        println!("{:.3} ms for 100 audio seconds; {voiced} voiced frames", start.elapsed().as_secs_f64() * 1000.);
    }
}
