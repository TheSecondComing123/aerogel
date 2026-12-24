//! Deterministic synthetic limited-range NV12 source, not physical capture.
use std::time::{Duration, Instant};

pub const WIDTH: usize = 1920;
pub const HEIGHT: usize = 1080;
pub const FPS: u32 = 60;
pub const BITRATE: u32 = 8_000_000;

#[derive(Clone, Copy, Debug)]
pub enum Pattern {
    Motion,
    FullChange,
}
impl Pattern {
    pub fn name(self) -> &'static str {
        match self {
            Self::Motion => "motion",
            Self::FullChange => "full_change",
        }
    }
}

/// Absolute deadlines prevent processing overhead becoming an unreported FPS reduction.
pub fn deadline(start: Instant, index: u32) -> Instant {
    start + Duration::from_nanos(u64::from(index) * 1_000_000_000 / u64::from(FPS))
}

/// Match receiver-qoe.ts: 20-bit stamp, CRC4 polynomial x⁴+x+1.
pub fn marker(index: u32, bar: usize) -> bool {
    match bar {
        0 | 2 | 29 => false,
        1 | 3 | 28 => true,
        4..=27 => {
            let stamp = index & ((1 << 20) - 1);
            let mut rem = stamp << 4;
            for bit in (4..=23).rev() {
                if (rem & (1 << bit)) != 0 {
                    rem ^= 0b10011 << (bit - 4);
                }
            }
            ((stamp << 4 | rem & 15) >> (27 - bar)) & 1 != 0
        }
        _ => false,
    }
}

/// A moving, tiled texture plus binary frame-number marks. FullChange alternates
/// nonoverlapping luma *and* chroma ranges; every active sample changes each frame.
/// This is an adversarial synthetic case, not a model of all games.
pub fn fill_row(kind: Pattern, index: u32, plane: usize, row: usize, samples: &mut [u8]) {
    let n = index as usize;
    for (tile, span) in samples.chunks_mut(32).enumerate() {
        let x = tile * 32;
        let t = ((x + n * 5) / 32 * 19 + (row + n * 3) / 24 * 31) % 112;
        if tile < 30 && row < 64 / (plane + 1) {
            let phase = if matches!(kind, Pattern::FullChange) {
                (index % 2) as u8
            } else {
                0
            };
            span.fill(if plane == 0 {
                (if marker(index, tile) { 228 } else { 20 }) + phase
            } else {
                127 + phase
            });
            continue;
        }
        let v = t;
        match (kind, plane) {
            (Pattern::Motion, 0) => span.fill(40 + v as u8),
            (Pattern::Motion, _) => span.fill(128),
            (Pattern::FullChange, 0) => {
                span.fill((if index % 2 == 0 { 16 } else { 128 }) + (v / 2) as u8)
            }
            (Pattern::FullChange, _) => {
                span.fill((if index % 2 == 0 { 48 } else { 160 }) + (t / 2) as u8)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn full_change_has_no_equal_adjacent_samples() {
        for plane in 0..2 {
            let mut a = vec![0; WIDTH];
            let mut b = vec![0; WIDTH];
            for n in 0..5 {
                for y in 0..HEIGHT / (plane + 1) {
                    fill_row(Pattern::FullChange, n, plane, y, &mut a);
                    fill_row(Pattern::FullChange, n + 1, plane, y, &mut b);
                    assert!(a.iter().zip(&b).all(|(a, b)| a != b));
                }
            }
        }
    }
    #[test]
    fn frame_number_is_distinct_and_limited_range() {
        let mut a = vec![0; WIDTH];
        let mut b = vec![0; WIDTH];
        for kind in [Pattern::Motion, Pattern::FullChange] {
            for n in 0..1000 {
                fill_row(kind, n, 0, 0, &mut a);
                fill_row(kind, n + 1, 0, 0, &mut b);
                assert_ne!(a, b);
                assert!(a.iter().all(|v| (16..=235).contains(v)));
            }
        }
    }
    #[test]
    fn crc_protocol_expected_vectors() {
        for (stamp, crc) in [
            (0, 0),
            (1, 3),
            (2, 6),
            (3, 5),
            (7, 9),
            (12345, 1),
            (1048575, 7),
        ] {
            let bars: Vec<_> = (0..30).map(|i| marker(stamp, i)).collect();
            assert_eq!(&bars[..4], &[false, true, false, true]);
            assert_eq!(&bars[28..], &[true, false]);
            let payload = bars[4..28]
                .iter()
                .fold(0u32, |value, bit| (value << 1) | u32::from(*bit));
            assert_eq!(payload, stamp << 4 | crc);
        }
    }
    #[test]
    fn absolute_pacer_has_no_rounding_drift() {
        let start = Instant::now();
        assert_eq!(deadline(start, 600) - start, Duration::from_secs(10));
    }
}
