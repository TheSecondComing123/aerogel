//! Experiment only: an IOSurface-backed synthetic NV12 screen. No capture permissions.
//! The current BGRA fixture and this one use the same reference page. This path
//! converts/scales that page once, then scrolls its planes directly at output size.
use super::{Capture, Screen, FAKE_WIDTH, FAKE_HEIGHT, LONGEST, fake_page, profile_enabled, epoch_ms};
use crate::share_policy::{Admission, Layout};
use std::ptr::NonNull;
use std::sync::atomic::Ordering;
use std::time::Instant;

use livekit::webrtc::native::yuv_helper::argb_to_i420;
use livekit::webrtc::video_frame::{I420Buffer, VideoBuffer, VideoFrame, VideoRotation, native::NativeBuffer};
use livekit::webrtc::video_source::VideoResolution;
use livekit::webrtc::video_source::native::NativeVideoSource;
use objc2_core_foundation::{CFDictionary, CFRetained, CFType};
use objc2_core_video::{
    CVPixelBuffer, CVPixelBufferCreate, CVPixelBufferGetBaseAddressOfPlane,
    CVPixelBufferGetBytesPerRowOfPlane, CVPixelBufferLockBaseAddress, CVPixelBufferLockFlags,
    CVPixelBufferUnlockBaseAddress, kCVPixelBufferIOSurfacePropertiesKey,
    kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange, kCVReturnSuccess,
};

pub(super) fn enabled() -> bool {
    std::env::var_os("AEROGEL_FAKE_SHARE").is_some_and(|v| v == "scroll")
        && std::env::var_os("AEROGEL_SHARE_PATH").is_some_and(|v| v == "nv12")
}

pub(super) fn capture(mut show: impl FnMut(CFRetained<CVPixelBuffer>) + 'static) -> Capture {
    let raw = fake_page();
    let layout = Layout::new(FAKE_WIDTH as u32, FAKE_HEIGHT as u32, FAKE_WIDTH as u32 * 4, raw.len()).unwrap();
    let (width, height) = layout.output(LONGEST);
    let (w,h) = (width as usize, height as usize);
    let mut input = I420Buffer::new(FAKE_WIDTH as u32, FAKE_HEIGHT as u32);
    let (sy,su,sv) = input.strides();
    let (y,u,v) = input.data_mut();
    argb_to_i420(&raw, FAKE_WIDTH as u32 * 4, y, sy, u, su, v, sv, FAKE_WIDTH as i32, FAKE_HEIGHT as i32);
    let page = input.scale(width as i32, height as i32);
    let (sy,su,sv) = page.strides();
    let (y,u,v) = page.data();
    let mut luma = Vec::with_capacity(w*h);
    let mut chroma = Vec::with_capacity(w*h/2);
    for row in 0..h {
        luma.extend_from_slice(&y[row*sy as usize..row*sy as usize+w]);
    }
    for row in 0..h/2 {
        for col in 0..w/2 {
            chroma.push(u[row*su as usize+col]);
            chroma.push(v[row*sv as usize+col]);
        }
    }
    let size = objc2_core_foundation::CGSize { width: 720., height: 450. };
    crate::place::pretend(objc2_core_foundation::CGRect { origin: Default::default(), size });

    let started = Instant::now();
    let profile = profile_enabled();
    let mut previous = None;
    let mut samples = 0;
    Box::new(move || {
        let generation = (profile && samples < 1200).then(Instant::now);
        // Round to even Y rows so UV scrolls by whole samples. Keep the same
        // phase/speed as the raw fixture after scaling to output size.
        let line = (started.elapsed().as_millis() as usize / 2 % FAKE_HEIGHT * h / FAKE_HEIGHT) & !1;
        let buffer = unsafe {
            let attributes = CFDictionary::from_slices(
                &[kCVPixelBufferIOSurfacePropertiesKey],
                &[&*CFDictionary::<CFType, CFType>::empty()],
            );
            let mut buffer = std::ptr::null_mut();
            assert_eq!(CVPixelBufferCreate(
                None, w, h, kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange,
                Some(attributes.as_opaque()), NonNull::from(&mut buffer),
            ), kCVReturnSuccess);
            let buffer = CFRetained::from_raw(NonNull::new(buffer).unwrap());
            assert_eq!(CVPixelBufferLockBaseAddress(&buffer, CVPixelBufferLockFlags::empty()), kCVReturnSuccess);
            for (plane, data, rows, offset) in [(0, &luma, h, line), (1, &chroma, h/2, line/2)] {
                let base = CVPixelBufferGetBaseAddressOfPlane(&buffer, plane).cast::<u8>();
                let stride = CVPixelBufferGetBytesPerRowOfPlane(&buffer, plane);
                assert!(!base.is_null() && stride >= w);
                for row in 0..rows {
                    let src = (row+offset)%rows*w;
                    let dst = std::slice::from_raw_parts_mut(base.add(row*stride), stride);
                    dst.fill(if plane == 0 { 16 } else { 128 }); // initialize even row padding
                    dst[..w].copy_from_slice(&data[src..src+w]);
                }
            }
            // The same marker, normalized to the output dimensions.
            let now = std::time::SystemTime::UNIX_EPOCH.elapsed().unwrap().as_millis();
            let bits = 1 | (now & 0xff_ffff) << 1;
            let marker_h = (72*h/FAKE_HEIGHT) & !1;
            let marker_w = (26*72*w/FAKE_WIDTH) & !1;
            for plane in 0..2 {
                let base = CVPixelBufferGetBaseAddressOfPlane(&buffer, plane).cast::<u8>();
                let stride = CVPixelBufferGetBytesPerRowOfPlane(&buffer, plane);
                for row in 0..marker_h/(plane+1) {
                    let dst = std::slice::from_raw_parts_mut(base.add(row*stride), marker_w);
                    if plane == 0 {
                        for (x, luma) in dst.iter_mut().enumerate() {
                            let bit = x*FAKE_WIDTH/w/72;
                            *luma = if bits >> bit & 1 == 1 { 235 } else { 16 };
                        }
                    } else {
                        dst.fill(128);
                    }
                }
            }
            assert_eq!(CVPixelBufferUnlockBaseAddress(&buffer, CVPixelBufferLockFlags::empty()), kCVReturnSuccess);
            buffer
        };
        if let Some(generation) = generation {
            let filled = Instant::now();
            let interval = previous.replace(generation).map_or(0, |p| (generation-p).as_micros());
            samples += 1;
            eprintln!("share-profile generation epoch_ms={} path=nv12 interval_us={} fill_us={}",
                epoch_ms(), interval, (filled-generation).as_micros());
        }
        show(buffer);
    })
}

impl Screen {
    pub(super) fn show_native(&mut self, id: u64, image: CFRetained<CVPixelBuffer>) {
        if self.stopped.load(Ordering::Acquire) || self.sources.frame(id) == Admission::Stale {
            return;
        }
        let profile = self.profile && self.profile_samples < 1200;
        let start = profile.then(Instant::now);
        // SDK wrapper adopts the CoreFoundation reference, just like camera::Sink::deliver.
        // Never mutate this surface again; next frame has a fresh allocation.
        let buffer = unsafe { NativeBuffer::from_cv_pixel_buffer(CFRetained::into_raw(image).as_ptr().cast()) };
        let (width,height) = (buffer.width(), buffer.height());
        let frame = VideoFrame::new(VideoRotation::VideoRotation0, buffer);
        let prepared = profile.then(Instant::now);
        if self.stopped.load(Ordering::Acquire) {
            return;
        }
        let new = self.source.is_none();
        let source = self.source.get_or_insert_with(|| NativeVideoSource::new(VideoResolution {width,height}, true));
        let submission = profile.then(Instant::now);
        let forwarded = source.capture_frame(&frame);
        if profile {
            let submitted = Instant::now();
            let (start, prepared, submission) = (start.unwrap(), prepared.unwrap(), submission.unwrap());
            self.profile_samples += 1;
            eprintln!("share-profile frame epoch_ms={} source={} path=nv12 wrap_us={} source_setup_us={} submit_us={} forwarded={} show_us={}",
                epoch_ms(), id, (prepared-start).as_micros(), (submission-prepared).as_micros(),
                (submitted-submission).as_micros(), forwarded, (submitted-start).as_micros());
        }
        if new {
            self.announce();
        }
    }
}
