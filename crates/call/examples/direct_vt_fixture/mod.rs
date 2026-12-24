mod pattern;
use objc2_core_foundation::{CFDictionary, CFRetained, CFType};
use objc2_core_video::{
    CVPixelBuffer, CVPixelBufferCreate, CVPixelBufferGetBaseAddressOfPlane,
    CVPixelBufferGetBytesPerRowOfPlane, CVPixelBufferLockBaseAddress, CVPixelBufferLockFlags,
    CVPixelBufferUnlockBaseAddress, kCVPixelBufferIOSurfacePropertiesKey,
    kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange, kCVReturnSuccess,
};
pub use pattern::{BITRATE, FPS, HEIGHT, Pattern, WIDTH, deadline};
use std::ptr::NonNull;

pub fn frame(kind: Pattern, index: u32) -> Result<CFRetained<CVPixelBuffer>, String> {
    unsafe {
        let attributes = CFDictionary::from_slices(
            &[kCVPixelBufferIOSurfacePropertiesKey],
            &[&*CFDictionary::<CFType, CFType>::empty()],
        );
        let mut ptr = std::ptr::null_mut();
        let rc = CVPixelBufferCreate(
            None,
            WIDTH,
            HEIGHT,
            kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange,
            Some(attributes.as_opaque()),
            NonNull::from(&mut ptr),
        );
        if rc != kCVReturnSuccess {
            return Err(format!("CVPixelBufferCreate: {rc}"));
        }
        let image = CFRetained::from_raw(NonNull::new(ptr).ok_or("nil pixel buffer")?);
        let flags = CVPixelBufferLockFlags::empty();
        let rc = CVPixelBufferLockBaseAddress(&image, flags);
        if rc != kCVReturnSuccess {
            return Err(format!("CVPixelBufferLockBaseAddress: {rc}"));
        }
        let mut valid = true;
        for plane in 0..2 {
            let base = CVPixelBufferGetBaseAddressOfPlane(&image, plane).cast::<u8>();
            let stride = CVPixelBufferGetBytesPerRowOfPlane(&image, plane);
            if base.is_null() || stride < WIDTH {
                valid = false;
                break;
            }
            for row in 0..HEIGHT / (plane + 1) {
                let bytes = std::slice::from_raw_parts_mut(base.add(row * stride), stride);
                bytes.fill(0);
                pattern::fill_row(kind, index, plane, row, &mut bytes[..WIDTH]);
            }
        }
        let rc = CVPixelBufferUnlockBaseAddress(&image, flags);
        if rc != kCVReturnSuccess {
            return Err(format!("CVPixelBufferUnlockBaseAddress: {rc}"));
        }
        if !valid {
            return Err("invalid planes/stride".to_owned());
        }
        Ok(image)
    }
}
