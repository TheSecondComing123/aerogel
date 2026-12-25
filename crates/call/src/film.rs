//! Writes pictures and sound into a movie file, a few seconds at a time, so a crash costs only the
//! last of them.
use std::path::Path;
use std::ptr::{NonNull, null, null_mut};

use block2::RcBlock;
use livekit::webrtc::native::yuv_helper::i420_to_nv12;
use livekit::webrtc::video_frame::I420Buffer;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::msg_send;
use objc2_av_foundation::{
    AVAssetWriter, AVAssetWriterInput, AVAssetWriterInputPixelBufferAdaptor, AVFileTypeMPEG4, AVMediaTypeAudio,
    AVMediaTypeVideo, AVVideoAllowFrameReorderingKey, AVVideoAverageBitRateKey, AVVideoCodecKey, AVVideoCodecTypeH264, AVVideoColorPrimaries_ITU_R_709_2,
    AVVideoColorPrimariesKey, AVVideoColorPropertiesKey, AVVideoCompressionPropertiesKey, AVVideoHeightKey,
    AVVideoMaxKeyFrameIntervalDurationKey, AVVideoTransferFunction_ITU_R_709_2, AVVideoTransferFunctionKey,
    AVVideoWidthKey, AVVideoYCbCrMatrix_ITU_R_601_4, AVVideoYCbCrMatrixKey,
};
use objc2_avf_audio::{AVEncoderBitRateKey, AVFormatIDKey, AVNumberOfChannelsKey, AVSampleRateKey};
use objc2_core_audio_types::{
    AudioStreamBasicDescription, kAudioFormatLinearPCM, kAudioFormatMPEG4AAC, kLinearPCMFormatFlagIsPacked,
    kLinearPCMFormatFlagIsSignedInteger,
};
use objc2_core_foundation::CFRetained;
use objc2_core_media::{
    CMAudioFormatDescriptionCreate, CMAudioSampleBufferCreateReadyWithPacketDescriptions, CMBlockBuffer, CMSampleBuffer,
    CMTime, CMTimeFlags, kCMBlockBufferAssureMemoryNowFlag,
};
use objc2_core_video::{
    CVPixelBufferGetBaseAddressOfPlane, CVPixelBufferGetBytesPerRowOfPlane, CVPixelBufferLockBaseAddress,
    CVPixelBufferLockFlags, CVPixelBufferPool, CVPixelBufferUnlockBaseAddress, kCVPixelBufferHeightKey,
    kCVPixelBufferPixelFormatTypeKey, kCVPixelBufferWidthKey, kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange,
};
use objc2_foundation::{NSDictionary, NSNumber, NSString, NSURL};

use crate::ear::RATE;

pub const WIDTH: u32 = 1280;
pub const HEIGHT: u32 = 720;

pub struct Film {
    writer: Retained<AVAssetWriter>,
    pictures: Retained<AVAssetWriterInput>,
    adaptor: Retained<AVAssetWriterInputPixelBufferAdaptor>,
    sound: Retained<AVAssetWriterInput>,
    /// Of sound, on one channel.
    samples: u64,
}

fn time(value: u64, timescale: i32) -> CMTime {
    CMTime { value: value as i64, timescale, flags: CMTimeFlags::Valid, epoch: 0 }
}

fn settings<const N: usize>(all: [(&NSString, &AnyObject); N]) -> Retained<NSDictionary<NSString, AnyObject>> {
    NSDictionary::from_slices(&all.map(|(key, _)| key), &all.map(|(_, value)| value))
}

impl Film {
    /// There must be no file at `path` yet.
    pub fn start(path: &Path) -> Result<Self, String> {
        let number = NSNumber::new_u32;
        // SAFETY: the keys and values are those AVFoundation documents.
        unsafe {
            let url = NSURL::fileURLWithPath(&NSString::from_str(&path.to_string_lossy()));
            let writer = AVAssetWriter::assetWriterWithURL_fileType_error(&url, AVFileTypeMPEG4.unwrap())
                .map_err(|e| e.localizedDescription().to_string())?;
            writer.setMovieFragmentInterval(time(5, 1));
            writer.setInitialMovieFragmentInterval(time(1, 1));

            let encoder = settings([
                // With it, a picture that comes a little early or late breaks the file.
                (AVVideoAllowFrameReorderingKey.unwrap(), &NSNumber::new_bool(false)),
                (AVVideoAverageBitRateKey.unwrap(), &number(2_000_000)),
                (AVVideoMaxKeyFrameIntervalDurationKey.unwrap(), &number(2)),
            ]);
            // How libwebrtc writes colors down.
            let colors = settings([
                (AVVideoColorPrimariesKey.unwrap(), AVVideoColorPrimaries_ITU_R_709_2.unwrap()),
                (AVVideoTransferFunctionKey.unwrap(), AVVideoTransferFunction_ITU_R_709_2.unwrap()),
                (AVVideoYCbCrMatrixKey.unwrap(), AVVideoYCbCrMatrix_ITU_R_601_4.unwrap()),
            ]);
            let pictures = AVAssetWriterInput::assetWriterInputWithMediaType_outputSettings(
                AVMediaTypeVideo.unwrap(),
                Some(&settings([
                    (AVVideoCodecKey.unwrap(), AVVideoCodecTypeH264.unwrap()),
                    (AVVideoWidthKey.unwrap(), &number(WIDTH)),
                    (AVVideoHeightKey.unwrap(), &number(HEIGHT)),
                    (AVVideoCompressionPropertiesKey.unwrap(), &encoder),
                    (AVVideoColorPropertiesKey.unwrap(), &colors),
                ])),
            );
            let key = |key: &'static objc2_core_foundation::CFString| &*std::ptr::from_ref(key).cast::<NSString>();
            let adaptor = AVAssetWriterInputPixelBufferAdaptor::assetWriterInputPixelBufferAdaptorWithAssetWriterInput_sourcePixelBufferAttributes(
                &pictures,
                Some(&settings([
                    (key(kCVPixelBufferPixelFormatTypeKey), &number(kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange)),
                    (key(kCVPixelBufferWidthKey), &number(WIDTH)),
                    (key(kCVPixelBufferHeightKey), &number(HEIGHT)),
                ])),
            );
            let sound = AVAssetWriterInput::assetWriterInputWithMediaType_outputSettings(
                AVMediaTypeAudio.unwrap(),
                Some(&settings([
                    (AVFormatIDKey.unwrap(), &number(kAudioFormatMPEG4AAC)),
                    (AVSampleRateKey.unwrap(), &number(RATE)),
                    (AVNumberOfChannelsKey.unwrap(), &number(1)),
                    (AVEncoderBitRateKey.unwrap(), &number(96_000)),
                ])),
            );
            for input in [&pictures, &sound] {
                input.setExpectsMediaDataInRealTime(true);
                writer.addInput(input);
            }
            let film = Self { writer, pictures, adaptor, sound, samples: 0 };
            if !film.writer.startWriting() {
                return Err(film.trouble());
            }
            film.writer.startSessionAtSourceTime(time(0, 1));
            Ok(film)
        }
    }

    fn trouble(&self) -> String {
        unsafe { self.writer.error() }.map_or("nothing was written".into(), |e| {
            // Which says more than it does itself.
            let why = e.underlyingErrors().firstObject();
            why.map_or(e.localizedDescription().to_string(), |why| format!("{} {}", why.domain(), why.code()))
        })
    }

    /// Later than the one before. Left out if the encoder is behind.
    pub fn picture(&mut self, picture: &I420Buffer, ms: u64) -> Result<(), String> {
        // SAFETY: the pool makes them as asked for above, and each is ours alone until it is handed on.
        unsafe {
            if !self.pictures.isReadyForMoreMediaData() {
                return Ok(());
            }
            let pool = self.adaptor.pixelBufferPool().ok_or_else(|| self.trouble())?;
            let mut buffer = null_mut();
            CVPixelBufferPool::create_pixel_buffer(None, &pool, NonNull::from(&mut buffer));
            let buffer = CFRetained::from_raw(NonNull::new(buffer).ok_or("no room for a picture")?);
            CVPixelBufferLockBaseAddress(&buffer, CVPixelBufferLockFlags::empty());
            let plane = |i: usize, rows: u32| {
                let stride = CVPixelBufferGetBytesPerRowOfPlane(&buffer, i);
                let start = CVPixelBufferGetBaseAddressOfPlane(&buffer, i).cast::<u8>();
                (std::slice::from_raw_parts_mut(start, stride * rows as usize), stride as u32)
            };
            let ((to_y, to_stride), (to_uv, to_stride_uv)) = (plane(0, HEIGHT), plane(1, HEIGHT / 2));
            let ((y, u, v), (stride, stride_u, stride_v)) = (picture.data(), picture.strides());
            i420_to_nv12(y, stride, u, stride_u, v, stride_v, to_y, to_stride, to_uv, to_stride_uv, WIDTH as i32, HEIGHT as i32);
            CVPixelBufferUnlockBaseAddress(&buffer, CVPixelBufferLockFlags::empty());
            match self.adaptor.appendPixelBuffer_withPresentationTime(&buffer, time(ms, 1000)) {
                true => Ok(()),
                false => Err(self.trouble()),
            }
        }
    }

    /// Goes on from the last of it. Left out if the encoder is behind, and silent there.
    pub fn sound(&mut self, samples: &[i16]) -> Result<(), String> {
        let at = time(self.samples, RATE as i32);
        self.samples += samples.len() as u64;
        // SAFETY: the description fits the samples, which are copied.
        unsafe {
            if !self.sound.isReadyForMoreMediaData() {
                return Ok(());
            }
            let format = AudioStreamBasicDescription {
                mSampleRate: RATE as f64,
                mFormatID: kAudioFormatLinearPCM,
                mFormatFlags: kLinearPCMFormatFlagIsSignedInteger | kLinearPCMFormatFlagIsPacked,
                mBytesPerPacket: 2,
                mFramesPerPacket: 1,
                mBytesPerFrame: 2,
                mChannelsPerFrame: 1,
                mBitsPerChannel: 16,
                mReserved: 0,
            };
            let mut described = null();
            CMAudioFormatDescriptionCreate(None, NonNull::from(&format), 0, null(), 0, null(), None, NonNull::from(&mut described));
            let described = CFRetained::from_raw(NonNull::new(described.cast_mut()).ok_or("no format")?);
            let size = size_of_val(samples);
            let mut data = null_mut();
            CMBlockBuffer::create_with_memory_block(None, null_mut(), size, None, null(), 0, size, kCMBlockBufferAssureMemoryNowFlag, NonNull::from(&mut data));
            let data = CFRetained::from_raw(NonNull::new(data).ok_or("no room for sound")?);
            CMBlockBuffer::replace_data_bytes(NonNull::from(samples).cast(), &data, 0, size);
            let mut sample: *mut CMSampleBuffer = null_mut();
            CMAudioSampleBufferCreateReadyWithPacketDescriptions(None, &data, &described, samples.len() as isize, at, null(), NonNull::from(&mut sample));
            let sample = CFRetained::from_raw(NonNull::new(sample).ok_or("no room for sound")?);
            match self.sound.appendSampleBuffer(&sample) {
                true => Ok(()),
                false => Err(self.trouble()),
            }
        }
    }

    /// Waits until the file is whole.
    pub fn finish(self) -> Result<(), String> {
        let (done, wait) = std::sync::mpsc::channel();
        unsafe {
            self.pictures.markAsFinished();
            self.sound.markAsFinished();
            let done = RcBlock::new(move || done.send(()).unwrap_or_default());
            let _: () = msg_send![&self.writer, finishWritingWithCompletionHandler: &*done];
            wait.recv().ok();
            match self.writer.error() {
                Some(_) => Err(self.trouble()),
                None => Ok(()),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Eight seconds, and what is in the file after `end`.
    fn filmed(name: &str, end: impl FnOnce(Film)) -> impl Fn(&[u8]) -> bool {
        let path = std::env::temp_dir().join(format!("aerogel-film-{name}-{}.mp4", std::process::id()));
        std::fs::remove_file(&path).ok();
        let mut film = Film::start(&path).unwrap();
        let picture = I420Buffer::new_black(WIDTH, HEIGHT);
        for n in 0..120 {
            film.picture(&picture, n * 67 + n % 3).unwrap();
            film.sound(&[0; RATE as usize / 15]).unwrap();
            // The encoder leaves out what comes faster.
            std::thread::sleep(std::time::Duration::from_millis(8));
        }
        end(film);
        let data = std::fs::read(&path).unwrap();
        std::fs::remove_file(&path).unwrap();
        move |name| data.windows(4).any(|x| x == name)
    }

    #[test]
    fn pictures_come_unevenly() {
        let has = filmed("whole", |film| film.finish().unwrap());
        assert!(has(b"moov") && has(b"avc1") && has(b"mp4a"));
    }

    #[test]
    fn a_crash_leaves_what_was_filmed_before() {
        let has = filmed("cut", std::mem::forget);
        assert!(has(b"moov") && has(b"avc1") && has(b"mp4a") && has(b"moof"));
    }
}
