//! Separate research-only copy. A fresh IOSurface-backed 420v buffer, never
//! reused while WebRTC can retain it. No screen, sample stream or capture permission.
use std::ptr::NonNull;

use objc2_core_foundation::{CFDictionary, CFRetained, CFType};
use objc2_core_video::{
    CVPixelBuffer, CVPixelBufferCreate, CVPixelBufferGetWidth, CVPixelBufferGetHeight,
    CVPixelBufferGetPixelFormatType, CVPixelBufferGetPlaneCount, CVPixelBufferGetWidthOfPlane,
    CVPixelBufferGetHeightOfPlane, CVPixelBufferGetBaseAddressOfPlane, CVPixelBufferGetBytesPerRowOfPlane,
    CVPixelBufferLockBaseAddress, CVPixelBufferLockFlags, CVPixelBufferUnlockBaseAddress,
    kCVPixelBufferIOSurfacePropertiesKey, kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange, kCVReturnSuccess,
};

/// Own independent pixels, not a retained ScreenCaptureKit pool surface. Private
/// constructor prevents the cache being accidentally populated with the input.
pub(crate) struct OwnedNv12(CFRetained<CVPixelBuffer>);

struct Lock<'a> {
    image: &'a CVPixelBuffer,
    flags: CVPixelBufferLockFlags,
    locked: bool,
}

impl<'a> Lock<'a> {
    fn new(image: &'a CVPixelBuffer, flags: CVPixelBufferLockFlags) -> Option<Self> {
        if unsafe { CVPixelBufferLockBaseAddress(image, flags) } != kCVReturnSuccess { return None; }
        Some(Self { image, flags, locked: true })
    }

    fn unlock(mut self) -> bool {
        let ok = unsafe { CVPixelBufferUnlockBaseAddress(self.image, self.flags) } == kCVReturnSuccess;
        self.locked = false;
        ok
    }
}

impl Drop for Lock<'_> {
    fn drop(&mut self) {
        if self.locked { unsafe { CVPixelBufferUnlockBaseAddress(self.image, self.flags); } }
    }
}

fn allocate(width: usize, height: usize) -> Option<CFRetained<CVPixelBuffer>> {
    unsafe {
        let attributes = CFDictionary::from_slices(
            &[kCVPixelBufferIOSurfacePropertiesKey],
            &[&*CFDictionary::<CFType, CFType>::empty()],
        );
        let mut ptr = std::ptr::null_mut();
        let result = CVPixelBufferCreate(None, width, height,
            kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange, Some(attributes.as_opaque()), NonNull::from(&mut ptr));
        if result != kCVReturnSuccess { return None; }
        Some(CFRetained::from_raw(NonNull::new(ptr)?))
    }
}

fn has_layout(image: &CVPixelBuffer, width: usize, height: usize) -> bool {
    CVPixelBufferGetPixelFormatType(image) == kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange
        && CVPixelBufferGetWidth(image) == width && CVPixelBufferGetHeight(image) == height
        && CVPixelBufferGetPlaneCount(image) == 2
        && CVPixelBufferGetWidthOfPlane(image,0) == width && CVPixelBufferGetHeightOfPlane(image,0) == height
        && CVPixelBufferGetWidthOfPlane(image,1) == width/2 && CVPixelBufferGetHeightOfPlane(image,1) == height/2
}

impl OwnedNv12 {
    /// Synchronous bounded copy on the publisher worker; never perform this
    /// allocation or plane copy on the SCK sample callback queue.
    pub(crate) fn copy(image: &CVPixelBuffer, expected: (usize,usize)) -> Option<Self> {
        let (width,height) = expected;
        if width < 2 || height < 2 || width > 2560 || height > 1440 || width%2 != 0 || height%2 != 0
            || !has_layout(image,width,height) { return None; }
        let dest = allocate(width,height)?;
        if !has_layout(&dest,width,height) { return None; }
        let input_lock = Lock::new(image,CVPixelBufferLockFlags::ReadOnly)?;
        let dest_lock = Lock::new(&dest,CVPixelBufferLockFlags::empty())?;
        unsafe {
            for plane in 0..2 {
                let src = CVPixelBufferGetBaseAddressOfPlane(image,plane).cast::<u8>();
                let dst = CVPixelBufferGetBaseAddressOfPlane(&dest,plane).cast::<u8>();
                let ss = CVPixelBufferGetBytesPerRowOfPlane(image,plane);
                let ds = CVPixelBufferGetBytesPerRowOfPlane(&dest,plane);
                if src.is_null() || dst.is_null() || ss < width || ds < width { return None; }
                for row in 0..height/(plane+1) {
                    let input = std::slice::from_raw_parts(src.add(row*ss),width);
                    let output = std::slice::from_raw_parts_mut(dst.add(row*ds),ds);
                    output[..width].copy_from_slice(input);
                    output[width..].fill(if plane == 0 {16} else {128});
                }
            }
        }
        if !dest_lock.unlock() || !input_lock.unlock() { return None; }
        // This test proof copies pixel bytes only. Real integration must preserve
        // vetted color matrix/range/primaries attachments; don't copy arbitrary
        // attachment references that could tie back to SCK's original surface.
        Some(Self(dest))
    }

    /// A replay owns a new CF reference to the independent immutable cache.
    /// NativeBuffer adopts this reference. No SCK-originating pointer survives.
    pub(crate) fn retain_for_replay(&self) -> CFRetained<CVPixelBuffer> { self.0.clone() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use livekit::webrtc::video_frame::native::NativeBuffer;

    fn fill(image: &CVPixelBuffer, y: u8, uv: u8) {
        let lock = Lock::new(image, CVPixelBufferLockFlags::empty()).unwrap();
        for p in 0..2 {
            unsafe {
                let base = CVPixelBufferGetBaseAddressOfPlane(image,p).cast::<u8>();
                let stride = CVPixelBufferGetBytesPerRowOfPlane(image,p);
                assert!(!base.is_null());
                for row in 0..CVPixelBufferGetHeightOfPlane(image,p) {
                    std::slice::from_raw_parts_mut(base.add(row*stride),stride).fill(if p==0 {y} else {uv});
                }
            }
        }
        assert!(lock.unlock());
    }

    fn bytes(image: &CVPixelBuffer) -> (u8,u8) {
        let lock = Lock::new(image,CVPixelBufferLockFlags::ReadOnly).unwrap();
        let value = unsafe {
            (*CVPixelBufferGetBaseAddressOfPlane(image,0).cast::<u8>(),
             *CVPixelBufferGetBaseAddressOfPlane(image,1).cast::<u8>())
        };
        assert!(lock.unlock());
        value
    }

    #[test]
    fn copied_surface_is_independent_and_native_wrapper_adopts_owned_reference() {
        let source = allocate(64,64).unwrap();
        fill(&source,200,90);
        assert!(OwnedNv12::copy(&source,(62,64)).is_none());
        let cached = OwnedNv12::copy(&source,(64,64)).unwrap();
        let replay = cached.retain_for_replay();
        assert_ne!(CFRetained::as_ptr(&source),CFRetained::as_ptr(&replay));
        fill(&source,16,128);
        assert_eq!(bytes(&replay),(200,90));
        drop(source); // independent cache remains readable after original release
        let ptr = CFRetained::into_raw(replay).as_ptr().cast();
        let native = unsafe { NativeBuffer::from_cv_pixel_buffer(ptr) };
        assert!(objc2::rc::autoreleasepool(|_| native.get_cv_pixel_buffer() == ptr));
        drop(native);
        assert_eq!(bytes(&cached.retain_for_replay()),(200,90));
    }
}
