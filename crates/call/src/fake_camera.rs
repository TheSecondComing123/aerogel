//! A moving test picture in place of the camera, for scripted runs. Dark gray with a white bar
//! near the left edge and a square crossing below it, so a mirrored view is easy to tell.
//! AEROGEL_FAKE_PICTURE=<file.y4m> plays that 1280x720 clip instead, over and over.
//! AEROGEL_FAKE_CAMERA_LATE=7 gives the first picture seven seconds after each start, as macOS does while it loads its effects.
use std::ptr::NonNull;
use std::sync::OnceLock;
use std::sync::mpsc::{RecvTimeoutError, Sender, channel};
use std::time::{Duration, Instant};

use objc2_core_foundation::{CFDictionary, CFRetained, CFType};
use objc2_core_video::{
    CVPixelBuffer, CVPixelBufferCreate, CVPixelBufferGetBaseAddressOfPlane,
    CVPixelBufferGetBytesPerRowOfPlane, CVPixelBufferLockBaseAddress, CVPixelBufferLockFlags,
    CVPixelBufferUnlockBaseAddress, kCVPixelBufferIOSurfacePropertiesKey,
    kCVPixelFormatType_420YpCbCr8BiPlanarFullRange, kCVReturnSuccess,
};

use crate::camera::Sink;

const WIDTH: usize = 1280;
const HEIGHT: usize = 720;

/// Runs until dropped.
pub struct FakeCamera {
    _stop: Sender<()>,
}

impl FakeCamera {
    pub fn gone(&self) -> bool {
        !here()
    }
}

/// AEROGEL_FAKE_UNPLUG=3,6 pulls it out three seconds after the first start and puts it back after six. Without the second
/// it stays out.
pub fn here() -> bool {
    static START: OnceLock<Instant> = OnceLock::new();
    let past = START.get_or_init(Instant::now).elapsed().as_secs_f32();
    let Ok(at) = std::env::var("AEROGEL_FAKE_UNPLUG") else { return true };
    let mut at = at.split(',').map(|seconds| seconds.parse::<f32>().unwrap());
    !(at.next().unwrap()..at.next().unwrap_or(f32::INFINITY)).contains(&past)
}

pub fn start(sink: Sink) -> FakeCamera {
    let (_stop, stopped) = channel();
    std::thread::spawn(move || {
        let clip = std::env::var_os("AEROGEL_FAKE_PICTURE").map(|path| std::fs::read(path).unwrap());
        let late = std::env::var("AEROGEL_FAKE_CAMERA_LATE").map_or(0., |seconds| seconds.parse().unwrap());
        if stopped.recv_timeout(Duration::from_secs_f32(late)) != Err(RecvTimeoutError::Timeout) {
            return;
        }
        for n in 0.. {
            sink.deliver(match &clip {
                Some(clip) => playing(clip, n),
                None => pattern(n),
            });
            if stopped.recv_timeout(Duration::from_millis(33)) != Err(RecvTimeoutError::Timeout) {
                return;
            }
        }
    });
    FakeCamera { _stop }
}

fn pattern(n: usize) -> CFRetained<CVPixelBuffer> {
    let square = n * 8 % (WIDTH - 100);
    let luma = |x: usize, y: usize| match () {
        _ if (80..160).contains(&x) && y < 500 => 235,
        _ if (square..square + 100).contains(&x) && (550..650).contains(&y) => 180,
        _ => 60,
    };
    picture(|plane, x, y| if plane == 0 { luma(x, y) } else { 128 })
}

fn playing(clip: &[u8], n: usize) -> CFRetained<CVPixelBuffer> {
    const LUMA: usize = WIDTH * HEIGHT;
    let start = clip.iter().position(|&byte| byte == b'\n').unwrap() + 1;
    let frames = clip[start..].chunks_exact("FRAME\n".len() + LUMA * 3 / 2);
    let frame = &frames.clone().nth(n % frames.len()).unwrap()["FRAME\n".len()..];
    // The clip keeps black at 16 and white at 235, this buffer uses it all.
    let full = |byte: u8, zero: i32, range: i32, to: i32| ((byte as i32 - zero) * 255 / range + to).clamp(0, 255) as u8;
    picture(|plane, x, y| match plane {
        0 => full(frame[y * WIDTH + x], 16, 219, 0),
        _ => full(frame[LUMA + x % 2 * LUMA / 4 + y * WIDTH / 2 + x / 2], 128, 224, 128),
    })
}

fn picture(at: impl Fn(usize, usize, usize) -> u8) -> CFRetained<CVPixelBuffer> {
    unsafe {
        // Backed by an IOSurface, like a real camera's.
        let attributes = CFDictionary::from_slices(
            &[kCVPixelBufferIOSurfacePropertiesKey],
            &[&*CFDictionary::<CFType, CFType>::empty()],
        );
        let mut buffer = std::ptr::null_mut();
        let made = CVPixelBufferCreate(
            None,
            WIDTH,
            HEIGHT,
            kCVPixelFormatType_420YpCbCr8BiPlanarFullRange,
            Some(attributes.as_opaque()),
            NonNull::from(&mut buffer),
        );
        assert_eq!(made, kCVReturnSuccess);
        let buffer = CFRetained::from_raw(NonNull::new(buffer).unwrap());
        CVPixelBufferLockBaseAddress(&buffer, CVPixelBufferLockFlags::empty());
        for plane in 0..2 {
            let start = CVPixelBufferGetBaseAddressOfPlane(&buffer, plane).cast::<u8>();
            let stride = CVPixelBufferGetBytesPerRowOfPlane(&buffer, plane);
            for y in 0..HEIGHT / (plane + 1) {
                let row = std::slice::from_raw_parts_mut(start.add(y * stride), WIDTH);
                for (x, byte) in row.iter_mut().enumerate() {
                    *byte = at(plane, x, y);
                }
            }
        }
        CVPixelBufferUnlockBaseAddress(&buffer, CVPixelBufferLockFlags::empty());
        buffer
    }
}
