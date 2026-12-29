//! How thick what is drawn on a shared screen is, how a wheel changes that, and what a text on it may say.

/// From 1 to this. 3 and 5 are what older builds call thin and thick.
pub const SIZES: u8 = 8;
pub const THIN: u8 = 3;
pub const THICK: u8 = 5;

const LINE: [f32; SIZES as usize] = [2., 3., 4., 6., 8., 11., 15., 20.];
const MARKER: [f32; SIZES as usize] = [8., 11., 14., 19., 24., 30., 37., 46.];
/// A text is as high as the picture divided by this, so it covers the same of it for everyone.
const TEXT: [f32; SIZES as usize] = [60., 50., 40., 32., 25., 20., 16., 12.];
/// But never smaller than this, in pixels.
const SMALLEST: f32 = 12.;

/// How wide a line is in pixels, or a highlighter's.
pub fn width(marker: bool, size: u8) -> f32 {
    let at = (size.clamp(1, SIZES) - 1) as usize;
    if marker { MARKER[at] } else { LINE[at] }
}

/// How high a text is on a picture this high, in pixels.
pub fn letters(size: u8, picture: f32) -> f32 {
    (picture / TEXT[(size.clamp(1, SIZES) - 1) as usize]).max(SMALLEST)
}

/// The size a build that only knows thin and thick means.
pub fn of_old(thick: bool) -> u8 {
    if thick { THICK } else { THIN }
}

/// This far on a trackpad is one size, in pixels.
const TRAVEL: f32 = 40.;
/// No two sizes closer than this, in ms: a trackpad keeps rolling after the fingers lift.
const APART: f64 = 60.;
/// What was scrolled longer ago than this no longer counts towards the next size.
const STALE: f64 = 200.;

/// Turns scrolling into sizes, one at a time.
#[derive(Default)]
pub struct Wheel {
    sum: f32,
    stepped: f64,
    seen: f64,
}

impl Wheel {
    /// `up` is how far it was scrolled up, in pixels, or any way at all with `notch`: a click of a mouse wheel.
    /// 1 for a size thicker, -1 for one thinner.
    pub fn turn(&mut self, up: f32, notch: bool, now: f64) -> i8 {
        if now - self.seen > STALE || (up > 0.) != (self.sum > 0.) {
            self.sum = 0.;
        }
        self.seen = now;
        if now - self.stepped < APART || up == 0. || !up.is_finite() {
            return 0;
        }
        self.sum += up;
        if !notch && self.sum.abs() < TRAVEL {
            return 0;
        }
        (self.sum, self.stepped) = (0., now);
        if up > 0. { 1 } else { -1 }
    }
}

/// The most letters in a text on a shared screen.
pub const LETTERS: usize = 80;

/// What a text someone wrote may say: one line, no longer than `LETTERS`, and nothing that hides or turns what is written.
pub fn label(text: &str) -> String {
    let turns = |letter: char| matches!(letter, '\u{61c}' | '\u{200e}' | '\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}' | '\u{feff}');
    let said: String = text.chars().filter(|letter| !letter.is_control() && !turns(*letter)).take(LETTERS).collect();
    said.trim().into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_grow_and_keep_the_old_two() {
        assert_eq!((width(false, of_old(false)), width(false, of_old(true))), (4., 8.));
        assert_eq!((width(true, of_old(false)), width(true, of_old(true))), (14., 24.));
        for size in 1..SIZES {
            assert!(width(false, size) < width(false, size + 1) && width(true, size) < width(true, size + 1));
            assert!(letters(size, 1200.) < letters(size + 1, 1200.));
        }
        assert_eq!((width(false, 0), width(false, 99)), (2., 20.));
        assert_eq!((letters(3, 1000.), letters(1, 300.)), (25., 12.));
    }
}
