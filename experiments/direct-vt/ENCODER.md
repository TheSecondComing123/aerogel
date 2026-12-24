# Direct H.264 encoder experiment

Feature: `call/direct-vt`. No production caller, screen permission, SDK dependency upgrade,
or automatic fallback. This module is local and Mac-only. It requires low-latency
hardware H.264 with constrained-baseline AutoLevel, real-time mode, no frame
reordering, 2 second maximum keyframe interval, expected FPS and average bitrate.
Query actual hardware selection after the first output (`is_hardware`); do not
infer it from encoder configuration. Optional explicit `set_max_qp` is available
for a separate quality-vs-rate experiment; not enabled by default.

## API and ownership

- Create one `Encoder` on an owning thread with width, height, FPS and bitrate.
- Input is a matching immutable full/video-range NV12 CVPixelBuffer with positive,
  strictly increasing microsecond timestamps. VT retains the buffer; the caller
  must not mutate/reuse the underlying IOSurface while VT retains it.
- At most four raw-submitted-or-output-pending frames. `Busy` means raw input was not
  submitted, so dropping it does not invalidate H.264 references.
- The callback captures its completion timestamp, copies the compressed CMBlockBuffer
  (supports fragmented storage), validates complete AVCC lengths and NAL types,
  emits Annex B with SPS/PPS on every actual IDR, then uses nonblocking queue send.
  No raw pixels, user data, screenshots, token, or frame metadata are persisted.
- Every submitted timestamp must be returned exactly and in order. A requested
  keyframe must contain an actual IDR NAL. Callback errors, output drops, gaps,
  unexpected ordering and failed force-keyframe requests poison the session;
  callers must stop publishing or restart and require a fresh IDR. Never continue
  transmitting delta frames after losing a preceding encoded access unit.
- Rate changes use `set_rate(bitrate_bps, fps)`, with explicit failure on partial
  application. Bitrate is a target, not measured throughput.
- Call `finish()` once to complete pending frames, drain remaining valid output,
  and drop the encoder. The callback context is retained through completion and
  compression-session invalidation; the C callback catches panic and queues at most
  four bounded access units. No per-frame `VTCompressionSessionCompleteFrames`.

## Evidence and limitations

- Apple APIs: [VTCompressionSession](https://developer.apple.com/documentation/videotoolbox/vtcompressionsession-api-collection),
  [low-latency encoder WWDC](https://developer.apple.com/videos/play/wwdc2021/10158/),
  [actual hardware status](https://developer.apple.com/documentation/videotoolbox/kvtcompressionpropertykey_usinghardwareacceleratedvideoencoder),
  [required hardware](https://developer.apple.com/documentation/videotoolbox/kvtvideoencoderspecification_requirehardwareacceleratedvideoencoder),
  [constrained baseline](https://developer.apple.com/documentation/videotoolbox/kvtprofilelevel_h264_constrainedbaseline_autolevel),
  [QP cap](https://developer.apple.com/documentation/videotoolbox/kvtcompressionpropertykey_maxallowedframeqp).
- LiveKit requires complete [Annex B H.264 access units](https://docs.livekit.io/transport/media/pre-encoded/),
  with parameter sets on each keyframe, fixed codec and spatial layer.
- The pinned SDK advertises H.264 profile-level-id 42e01f in passthrough by default.
  1080p60 needs a compatible level (normally 4.2); do not rewrite SPS to pretend it
  is level 3.1. Verify actual video stream SPS + final negotiation/receiver support.
- Portable parser tests can run with `rustc --edition 2024 --test crates/call/src/direct_vt_bitstream.rs`.
  Mac compile/link, hardware output, parser compatibility with actual Apple frames,
  callback ordering, forced keyframes, receiver decode and end-to-end fitness are
  separate gates. Linux parser tests cannot establish any of these. Hosted virtual
  machines may not expose hardware VideoToolbox. A supported physical Mac is needed.
- This module does not solve static source feedback starvation, E2EE/lease/publish
  lifecycle, congestion recovery, negotiation and replacement tracks. Production
  activation is explicitly out of scope.
