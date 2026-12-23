//! A made up voice, for tests: it has to pass for someone talking.
use std::f64::consts::{PI, TAU};

/// A buzz at a wobbling pitch, through the three resonances of a mouth that opens and closes. It
/// repeats every second, and its peaks reach 1.
pub fn vowel(rate: u32) -> Vec<f64> {
    let each = 1. / rate as f64;
    let (mut turn, mut rooms) = (0., [[0.; 2]; 3]);
    let sound: Vec<f64> = (0..rate)
        .map(|i| {
            let t = i as f64 * each;
            turn += (110. + 15. * (TAU * 3. * t).sin()) * each;
            let mut x = if turn >= 1. { 1. } else { 0. };
            turn -= x;
            let open = (TAU * 4. * t).sin();
            let pitches = [(600. + 200. * open, 90.), (1200. + 300. * (TAU * 4. * t + 1.).sin(), 110.), (2600., 170.)];
            for ((pitch, width), room) in pitches.into_iter().zip(&mut rooms) {
                let r = (-PI * width * each).exp();
                x = (1. - r) * x * 4. + 2. * r * (TAU * pitch * each).cos() * room[0] - r * r * room[1];
                *room = [x, room[0]];
            }
            x
        })
        .collect();
    let top = sound.iter().fold(0f64, |top, x| top.max(x.abs()));
    sound.iter().map(|x| x / top).collect()
}
