//! Mac-only, developer-only direct encoder. Never attaches to a production call.
//! Hardware and low latency are requirements, not hints; no software fallback.
//! Compression output is independently validated, then queued without blocking.
use crate::direct_vt_bitstream::{MAX_ACCESS_UNIT, avcc_to_annex_b};
use objc2_core_foundation::{CFBoolean, CFDictionary, CFNumber, CFRetained, CFString, CFType};
use objc2_core_media::{
    CMSampleBuffer, CMTime, CMTimeFlags, CMVideoFormatDescriptionGetH264ParameterSetAtIndex,
    kCMTimeInvalid,
};
use objc2_core_video::{
    CVPixelBuffer, CVPixelBufferGetHeight, CVPixelBufferGetPixelFormatType, CVPixelBufferGetWidth,
    kCVPixelFormatType_420YpCbCr8BiPlanarFullRange,
    kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange,
};
use std::{
    collections::VecDeque,
    ffi::c_void,
    ptr::{self, NonNull},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst},
        mpsc::{Receiver, SyncSender, TryRecvError, sync_channel},
    },
    time::Instant,
};

const MAX_PENDING: usize = 4;
const H264: u32 = u32::from_be_bytes(*b"avc1");
const FRAME_DROPPED: u32 = 1 << 1;
type Session = *mut c_void;
type Callback = unsafe extern "C" fn(*mut c_void, *mut c_void, i32, u32, *const CMSampleBuffer);

// The only unsafe interface absent from existing objc2 bindings. These are Apple's
// VideoToolbox C APIs. Existing bindings provide CoreFoundation/CoreMedia/CoreVideo.
#[link(name = "VideoToolbox", kind = "framework")]
unsafe extern "C" {
    static kVTVideoEncoderSpecification_EnableLowLatencyRateControl: &'static CFString;
    static kVTVideoEncoderSpecification_RequireHardwareAcceleratedVideoEncoder: &'static CFString;
    static kVTCompressionPropertyKey_RealTime: &'static CFString;
    static kVTCompressionPropertyKey_AllowFrameReordering: &'static CFString;
    static kVTCompressionPropertyKey_ProfileLevel: &'static CFString;
    static kVTProfileLevel_H264_ConstrainedBaseline_AutoLevel: &'static CFString;
    static kVTCompressionPropertyKey_ExpectedFrameRate: &'static CFString;
    static kVTCompressionPropertyKey_AverageBitRate: &'static CFString;
    static kVTCompressionPropertyKey_MaxKeyFrameIntervalDuration: &'static CFString;
    static kVTCompressionPropertyKey_MaxAllowedFrameQP: &'static CFString;
    static kVTCompressionPropertyKey_UsingHardwareAcceleratedVideoEncoder: &'static CFString;
    static kVTEncodeFrameOptionKey_ForceKeyFrame: &'static CFString;
    fn VTCompressionSessionCreate(
        allocator: *const c_void,
        width: i32,
        height: i32,
        codec: u32,
        encoder: *const CFDictionary,
        attributes: *const CFDictionary,
        compressed_allocator: *const c_void,
        callback: Option<Callback>,
        context: *mut c_void,
        session: *mut Session,
    ) -> i32;
    fn VTSessionSetProperty(session: Session, key: &CFString, value: &CFType) -> i32;
    fn VTSessionCopyProperty(
        session: Session,
        key: &CFString,
        allocator: *const c_void,
        value: *mut *mut CFType,
    ) -> i32;
    fn VTCompressionSessionPrepareToEncodeFrames(session: Session) -> i32;
    fn VTCompressionSessionEncodeFrame(
        session: Session,
        image: &CVPixelBuffer,
        pts: CMTime,
        duration: CMTime,
        options: *const CFDictionary,
        context: *mut c_void,
        info: *mut u32,
    ) -> i32;
    fn VTCompressionSessionCompleteFrames(session: Session, until: CMTime) -> i32;
    fn VTCompressionSessionInvalidate(session: Session);
}

#[derive(Debug, Clone, Copy)]
pub struct Config {
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub bitrate_bps: u32,
}

#[derive(Debug)]
pub enum Error {
    Invalid(&'static str),
    Status(&'static str, i32),
    Busy,
    Failed,
    Finished,
}
impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{self:?}")
    }
}
impl std::error::Error for Error {}

#[derive(Debug)]
pub struct AccessUnit {
    pub annex_b: Vec<u8>,
    pub timestamp_us: i64,
    pub keyframe: bool,
    /// Callback entry, before bitstream validation/copy and queueing.
    pub completed_at: Instant,
}

#[derive(Debug, Clone, Copy)]
pub struct Stats {
    pub submitted: usize,
    pub output: usize,
    pub dropped: usize,
    pub errors: usize,
    pub in_flight: usize,
}
struct State {
    output_tx: SyncSender<AccessUnit>,
    submitted: AtomicUsize,
    output: AtomicUsize,
    in_flight: AtomicUsize,
    dropped: AtomicUsize,
    errors: AtomicUsize,
    failed: AtomicBool,
}

pub struct Encoder {
    session: Session,
    // Arc allocation is stable until completion/invalidation quiesces callbacks.
    // The owner never shares or clones Session; callback sees only atomics and SyncSender.
    state: Arc<State>,
    output_rx: Receiver<AccessUnit>,
    force_keyframe: CFRetained<CFDictionary<CFString, CFBoolean>>,
    config: Config,
    last_input: i64,
    last_output: i64,
    outstanding: VecDeque<(i64, bool)>,
    finished: bool,
}

impl Encoder {
    pub fn new(config: Config) -> Result<Self, Error> {
        if config.width < 2
            || config.height < 2
            || config.width > 3840
            || config.height > 2160
            || config.width % 2 != 0
            || config.height % 2 != 0
        {
            return Err(Error::Invalid("NV12 dimensions"));
        }
        validate_rate(config.bitrate_bps, config.fps)?;
        let (output_tx, output_rx) = sync_channel(MAX_PENDING);
        let state = Arc::new(State {
            output_tx,
            submitted: AtomicUsize::new(0),
            output: AtomicUsize::new(0),
            in_flight: AtomicUsize::new(0),
            dropped: AtomicUsize::new(0),
            errors: AtomicUsize::new(0),
            failed: AtomicBool::new(false),
        });
        unsafe {
            let yes = CFBoolean::new(true);
            let spec = CFDictionary::from_slices(
                &[
                    kVTVideoEncoderSpecification_EnableLowLatencyRateControl,
                    kVTVideoEncoderSpecification_RequireHardwareAcceleratedVideoEncoder,
                ],
                &[yes, yes],
            );
            let force_keyframe =
                CFDictionary::from_slices(&[kVTEncodeFrameOptionKey_ForceKeyFrame], &[yes]);
            let mut session = ptr::null_mut();
            let creation = VTCompressionSessionCreate(
                ptr::null(),
                config.width as i32,
                config.height as i32,
                H264,
                spec.as_opaque(),
                ptr::null(),
                ptr::null(),
                Some(output_callback),
                Arc::as_ptr(&state).cast_mut().cast(),
                &mut session,
            );
            if creation != 0 {
                if !session.is_null() {
                    VTCompressionSessionInvalidate(session);
                    drop(CFRetained::from_raw(
                        NonNull::new(session.cast::<CFType>()).unwrap(),
                    ));
                }
                return Err(Error::Status("VTCompressionSessionCreate", creation));
            }
            if session.is_null() {
                return Err(Error::Invalid("null VT session"));
            }
            // Own the session immediately so a subsequent failed property tears
            // down the created encoder and its callback context.
            let mut this = Self {
                session,
                state,
                output_rx,
                force_keyframe,
                config,
                last_input: 0,
                last_output: 0,
                outstanding: VecDeque::with_capacity(MAX_PENDING),
                finished: false,
            };
            this.property("RealTime", kVTCompressionPropertyKey_RealTime, yes)?;
            this.property(
                "AllowFrameReordering",
                kVTCompressionPropertyKey_AllowFrameReordering,
                CFBoolean::new(false),
            )?;
            this.property(
                "ProfileLevel",
                kVTCompressionPropertyKey_ProfileLevel,
                kVTProfileLevel_H264_ConstrainedBaseline_AutoLevel,
            )?;
            this.property(
                "MaxKeyFrameIntervalDuration",
                kVTCompressionPropertyKey_MaxKeyFrameIntervalDuration,
                &CFNumber::new_f64(2.0),
            )?;
            this.set_rate(config.bitrate_bps, config.fps)?;
            check(
                "VTCompressionSessionPrepareToEncodeFrames",
                VTCompressionSessionPrepareToEncodeFrames(session),
            )?;
            Ok(this)
        }
    }

    fn property(&self, name: &'static str, key: &CFString, value: &CFType) -> Result<(), Error> {
        check(name, unsafe {
            VTSessionSetProperty(self.session, key, value)
        })
    }
    pub fn set_rate(&mut self, bitrate_bps: u32, fps: u32) -> Result<(), Error> {
        self.check_active()?;
        validate_rate(bitrate_bps, fps)?;
        unsafe {
            // Fail closed if one property changed and the other fails.
            let result = self
                .property(
                    "ExpectedFrameRate",
                    kVTCompressionPropertyKey_ExpectedFrameRate,
                    &CFNumber::new_i32(fps as i32),
                )
                .and_then(|()| {
                    self.property(
                        "AverageBitRate",
                        kVTCompressionPropertyKey_AverageBitRate,
                        &CFNumber::new_i32(bitrate_bps as i32),
                    )
                });
            if result.is_err() {
                self.state.fail();
            }
            result?;
        }
        self.config.bitrate_bps = bitrate_bps;
        self.config.fps = fps;
        Ok(())
    }

    pub fn set_bitrate(&mut self, bitrate_bps: u32) -> Result<(), Error> {
        self.set_rate(bitrate_bps, self.config.fps)
    }

    /// Explicit quality tradeoff for experiments. Not automatically enabled:
    /// capping QP can overshoot bitrate or cause encoder-side frame drops.
    pub fn set_max_qp(&mut self, qp: u32) -> Result<(), Error> {
        self.check_active()?;
        if qp > 51 {
            return Err(Error::Invalid("H.264 QP must be <= 51"));
        }
        let result = unsafe {
            self.property(
                "MaxAllowedFrameQP",
                kVTCompressionPropertyKey_MaxAllowedFrameQP,
                &CFNumber::new_i32(qp as i32),
            )
        };
        if result.is_err() {
            self.state.fail();
        }
        result
    }

    /// Query hardware selection; do not infer it solely from encoder specification.
    /// Call after encoding at least the first frame.
    pub fn is_hardware(&self) -> Result<bool, Error> {
        let mut out = ptr::null_mut();
        unsafe {
            check(
                "UsingHardwareAcceleratedVideoEncoder",
                VTSessionCopyProperty(
                    self.session,
                    kVTCompressionPropertyKey_UsingHardwareAcceleratedVideoEncoder,
                    ptr::null(),
                    &mut out,
                ),
            )?;
            let value = CFRetained::from_raw(
                NonNull::new(out).ok_or(Error::Invalid("null hardware status"))?,
            );
            let boolean = value
                .downcast::<CFBoolean>()
                .map_err(|_| Error::Invalid("non-Boolean hardware status"))?;
            Ok(boolean.value())
        }
    }

    /// Nonblocking bounded submission. Busy means the raw frame was *not* submitted;
    /// skipping that raw frame does not break the encoded prediction chain.
    /// Submitted CVPixelBuffers must remain immutable (VT retains the image).
    pub fn encode(
        &mut self,
        image: &CVPixelBuffer,
        timestamp_us: i64,
        force_keyframe: bool,
    ) -> Result<(), Error> {
        self.check_active()?;
        if timestamp_us <= self.last_input {
            return Err(Error::Invalid("non-positive/non-monotonic timestamp"));
        }
        if self.outstanding.len() >= MAX_PENDING {
            return Err(Error::Busy);
        }
        let format = CVPixelBufferGetPixelFormatType(image);
        if (format != kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange
            && format != kCVPixelFormatType_420YpCbCr8BiPlanarFullRange)
            || CVPixelBufferGetWidth(image) != self.config.width as usize
            || CVPixelBufferGetHeight(image) != self.config.height as usize
        {
            return Err(Error::Invalid("expected matching NV12 pixel buffer"));
        }
        self.state.in_flight.fetch_add(1, SeqCst);
        self.state.submitted.fetch_add(1, SeqCst);
        let force_keyframe = self.last_input == 0 || force_keyframe;
        self.outstanding.push_back((timestamp_us, force_keyframe));
        let options = if force_keyframe {
            self.force_keyframe.as_opaque() as *const CFDictionary
        } else {
            ptr::null()
        };
        let mut info = 0;
        let status = unsafe {
            VTCompressionSessionEncodeFrame(
                self.session,
                image,
                CMTime::new(timestamp_us, 1_000_000),
                CMTime::new(1, self.config.fps as i32),
                options,
                ptr::null_mut(),
                &mut info,
            )
        };
        if status != 0 {
            // No subsequent frames are permitted after any submit error.
            self.state.fail();
            return Err(Error::Status("VTCompressionSessionEncodeFrame", status));
        }
        self.last_input = timestamp_us;
        if info & FRAME_DROPPED != 0 {
            self.state.fail();
            return Err(Error::Failed);
        }
        if self.state.failed.load(SeqCst) {
            return Err(Error::Failed);
        }
        Ok(())
    }

    pub fn try_recv(&mut self) -> Result<Option<AccessUnit>, Error> {
        // On any callback drop/error, do not forward queued dependent frames.
        if self.state.failed.load(SeqCst) {
            return Err(Error::Failed);
        }
        match self.output_rx.try_recv() {
            Ok(unit) => {
                let expected = self.outstanding.pop_front();
                if self.state.failed.load(SeqCst)
                    || unit.timestamp_us <= self.last_output
                    || !expected.is_some_and(|(timestamp, force)| {
                        timestamp == unit.timestamp_us && (!force || unit.keyframe)
                    })
                {
                    self.state.fail();
                    return Err(Error::Failed);
                }
                self.last_output = unit.timestamp_us;
                Ok(Some(unit))
            }
            Err(TryRecvError::Empty) => Ok(None),
            Err(TryRecvError::Disconnected) => Err(Error::Failed),
        }
    }

    /// Flush pending encoder work once, not per frame. Caller still drains try_recv.
    pub fn finish(&mut self) -> Result<(), Error> {
        if !self.finished {
            self.finished = true;
            let result = check("VTCompressionSessionCompleteFrames", unsafe {
                VTCompressionSessionCompleteFrames(self.session, kCMTimeInvalid)
            });
            if result.is_err() {
                self.state.fail();
            }
            result?;
        }
        if self.state.failed.load(SeqCst) || self.state.in_flight.load(SeqCst) != 0 {
            return Err(Error::Failed);
        }
        Ok(())
    }
    pub fn stats(&self) -> Stats {
        let s = &self.state;
        Stats {
            submitted: s.submitted.load(SeqCst),
            output: s.output.load(SeqCst),
            dropped: s.dropped.load(SeqCst),
            errors: s.errors.load(SeqCst),
            in_flight: s.in_flight.load(SeqCst),
        }
    }
    fn check_active(&self) -> Result<(), Error> {
        if self.state.failed.load(SeqCst) {
            Err(Error::Failed)
        } else if self.finished {
            Err(Error::Finished)
        } else {
            Ok(())
        }
    }
}

impl Drop for Encoder {
    fn drop(&mut self) {
        // Invalidate before releasing owner/context; invalidation quiesces
        // outstanding work and callbacks belonging to the compression session.
        unsafe {
            // Stop accepting and producing output, and drain before invalidation.
            // Best-effort on a failed encoder; context remains alive until teardown.
            self.state.failed.store(true, SeqCst);
            if !self.finished {
                let _ = VTCompressionSessionCompleteFrames(self.session, kCMTimeInvalid);
            }
            VTCompressionSessionInvalidate(self.session);
            drop(CFRetained::from_raw(
                NonNull::new(self.session.cast::<CFType>()).unwrap(),
            ));
        }
    }
}

impl State {
    fn fail(&self) {
        self.errors.fetch_add(1, SeqCst);
        self.failed.store(true, SeqCst);
    }
    fn dropped(&self) {
        self.dropped.fetch_add(1, SeqCst);
        self.failed.store(true, SeqCst);
    }
}

unsafe extern "C" fn output_callback(
    context: *mut c_void,
    _frame: *mut c_void,
    status: i32,
    flags: u32,
    sample: *const CMSampleBuffer,
) {
    let completed_at = Instant::now();
    let state = unsafe { &*context.cast::<State>() };
    // No panic may cross the C ABI. Queue and allocation sizes are bounded.
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if flags & FRAME_DROPPED != 0 {
            state.dropped();
            return;
        }
        if status != 0 || sample.is_null() {
            state.fail();
            return;
        }
        if state.failed.load(SeqCst) {
            return;
        }
        match unsafe { read_sample(&*sample, completed_at) } {
            Ok(unit) => {
                if state.output_tx.try_send(unit).is_ok() {
                    state.output.fetch_add(1, SeqCst);
                } else {
                    state.dropped();
                }
            }
            Err(_) => state.fail(),
        }
    }));
    if result.is_err() {
        state.fail();
    }
    if state
        .in_flight
        .fetch_update(SeqCst, SeqCst, |n| n.checked_sub(1))
        .is_err()
    {
        state.fail();
    }
}

unsafe fn read_sample(
    sample: &CMSampleBuffer,
    completed_at: Instant,
) -> Result<AccessUnit, &'static str> {
    let block = unsafe { sample.data_buffer() }.ok_or("sample has no compressed buffer")?;
    let descriptor = unsafe { sample.format_description() }.ok_or("sample has no format")?;
    let size = unsafe { block.data_length() };
    if size == 0 || size > MAX_ACCESS_UNIT {
        return Err("invalid buffer size");
    }
    let mut avcc = vec![0u8; size];
    if unsafe { block.copy_data_bytes(0, size, NonNull::new(avcc.as_mut_ptr().cast()).unwrap()) }
        != 0
    {
        return Err("compressed buffer copy");
    }
    // Format description owns the NAL bytes until descriptor is released.
    let mut count = 0usize;
    let mut length_size = 0;
    if unsafe {
        CMVideoFormatDescriptionGetH264ParameterSetAtIndex(
            &descriptor,
            0,
            ptr::null_mut(),
            ptr::null_mut(),
            &mut count,
            &mut length_size,
        )
    } != 0
        || count > 32
        || count < 2
    {
        return Err("invalid H.264 format description");
    }
    let mut params = Vec::with_capacity(count);
    for index in 0..count {
        let mut nal = ptr::null();
        let mut len = 0;
        if unsafe {
            CMVideoFormatDescriptionGetH264ParameterSetAtIndex(
                &descriptor,
                index,
                &mut nal,
                &mut len,
                ptr::null_mut(),
                ptr::null_mut(),
            )
        } != 0
            || nal.is_null()
            || len == 0
            || len > 64 * 1024
        {
            return Err("invalid H.264 parameter set");
        }
        params.push(unsafe { std::slice::from_raw_parts(nal, len) });
    }
    let (annex_b, keyframe) = avcc_to_annex_b(&avcc, length_size as usize, &params)?;
    let pts = unsafe { sample.presentation_time_stamp() };
    if !pts.flags.contains(CMTimeFlags::Valid)
        || pts.flags.intersects(CMTimeFlags::ImpliedValueFlagsMask)
        || pts.epoch != 0
        || pts.timescale <= 0
    {
        return Err("invalid sample PTS");
    }
    let micros = i128::from(pts.value) * 1_000_000 / i128::from(pts.timescale);
    let timestamp_us = i64::try_from(micros).map_err(|_| "PTS overflow")?;
    if timestamp_us <= 0 {
        return Err("non-positive sample PTS");
    }
    Ok(AccessUnit {
        annex_b,
        timestamp_us,
        keyframe,
        completed_at,
    })
}

fn check(operation: &'static str, status: i32) -> Result<(), Error> {
    if status == 0 {
        Ok(())
    } else {
        Err(Error::Status(operation, status))
    }
}

fn validate_rate(bps: u32, fps: u32) -> Result<(), Error> {
    if !(64_000..=100_000_000).contains(&bps) || !(1..=120).contains(&fps) {
        return Err(Error::Invalid("rate outside research bounds"));
    }
    Ok(())
}
