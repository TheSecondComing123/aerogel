//! A moving test picture in place of the camera, for scripted runs. Dark gray with a white bar
//! near the left edge and a square crossing below it, so a mirrored view is easy to tell.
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
        for n in 0.. {
            sink.deliver(picture(n));
            if stopped.recv_timeout(Duration::from_millis(33)) != Err(RecvTimeoutError::Timeout) {
                return;
            }
        }
    });
    FakeCamera { _stop }
}

fn picture(n: usize) -> CFRetained<CVPixelBuffer> {
    let square = n * 8 % (WIDTH - 100);
    let luma = |x: usize, y: usize| match () {
        _ if (80..160).contains(&x) && y < 500 => 235,
        _ if (square..square + 100).contains(&x) && (550..650).contains(&y) => 180,
        _ => 60,
    };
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
                    *byte = if plane == 0 { luma(x, y) } else { 128 };
                }
            }
        }
        CVPixelBufferUnlockBaseAddress(&buffer, CVPixelBufferLockFlags::empty());
        buffer
    }
}
