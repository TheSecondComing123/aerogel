# Native encode path: what is known, and what the hardware test must prove

Scope: ScreenCaptureKit developer harness, PR #10, not a performance claim
or a change to the shipping GPUI/DesktopCapturer path.

## Verified from the pinned checkout

- `crates/call/src/share.rs` (old path, `Screen::show`): CPU compares
  and copies BGRA, converts to I420 via libyuv, then scales if needed.
  It allocates/converts new I420 for changing content; immutable cached
  frame is reused for static content.
- `crates/call/src/sck_ingress.rs` (new proof): SCK requests 420v
  bi-planar NV12, configured output dimensions and min frame interval;
  callback accepts matching format/dims only, wraps a retained pixel
  buffer using `NativeBuffer::from_cv_pixel_buffer`. Same pointer plus
  width/height checked before handing to `NativeVideoSource`. Queue
  depth three and latest-frame mailbox avoid unbounded pending work.
  This eliminates **application-side** BGRA comparison/conversion/scale
  on moving native frames. The integrated opt-in static replay still may
  copy a current NV12 frame after fresh submission; its separate timing is
  reported by `status`. It is not proof of zero copies inside WebRTC or an
  eventual VideoToolbox encoder.
- `vendor/libwebrtc/src/native/video_frame.rs` crosses FFI into
  `new_native_buffer_from_platform_image_buffer`;
  `native/video_source.rs` calls `on_captured_frame` and returns whether
  WebRTC's source adapter forwards or drops. Forwarded != encoded/decoded.
- `sck_ingress.rs::publish_options`: H.264 one encoding (simulcast off)
  and explicit caps: Motion aspect-fit 1080p60/8 Mbps, MaintainFramerate;
  Clarity aspect-fit 1440p30/5 Mbps, MaintainResolution. Caps are not a
  promised actual frame rate or bitrate. Harness selects Motion only.
  `vendor/livekit/src/room/options.rs` sets encoder default Auto while
  explicit caps bypass the default codec-dependent bitrate presets.
- The raw source codec decision in
  `vendor/livekit/src/room/participant/local_participant.rs::negotiable_video_codec`
  checks the factory's producible codecs and may fall back to VP8 when the
  requested codec cannot be produced. The caller does not prove H.264 just
  by asking for it. `rtc_engine/rtc_session.rs::create_sender_for_pc` sets
  the backend preference and sender degradation/FEC parameters; the
  selected H.264 profile preference starts with 42e01f, but remaining
  matching profiles may also be offered. Read negotiated codec/profile;
  do not infer a hard 720p ceiling solely from that preference (H.264 RTP
  level asymmetry is defined in RFC 6184).
- `vendor/libwebrtc/src/rtp_sender.rs::VideoEncoderBackend` offers
  Auto, Software, Hardware, VideoToolbox, others, and pre-encoded. A
  requested backend is a **preference** with compatible fallback; runtime
  `list_available` only advertises capability. Auto remains unchanged.
  `TrackPublishOptions::scalability_mode` concerns VP9/AV1 SVC, not H.264
  layering, and changing this is not a credible win without a native
  receiver-compatible encode/decode benchmark.

## Probe telemetry

After a successful owner grant, an isolated async task polls the actual
local screen track's sender stats every ~2 s. Stop/revoke/leave aborts
the task; timeout stops telemetry instead of piling up unanswered native
requests. It never runs on the SCK callback and does not log RTP/session
IDs, endpoint addresses, token/key, frame contents or full stats dumps.
The allowlisted primary codec uses the actual outbound RTP codec ID
matched against codec stats; auxiliary RTX/FEC are not added to primary
counts. Missing/ambiguous primary stats are reported, not turned into a
success or a zero. Duplicate/stale/reset counters or changed identity/
implementation do not produce interval rates. Delta calculations use
local wall elapsed between samples. The first sample has no rate.

Metrics include actual negotiated codec and H.264 profile if reported,
encoder implementation name, SDK power-efficiency hint, encoded frame
size/rate/count, send count/RTP bytes, target bitrate, keyframe counts,
quality limitation reason, resolution change count, interval encoded/sent
FPS, RTP bps and mean encode time per frame. The SDK's typed dictionary
defaults omitted properties; false and no-limit/zero may be unreported.
The probe explicitly labels these ambiguous fields. A true power-efficiency
hint is not direct proof of hardware acceleration; W3C describes it as an
implementation advisory. Apple exposes
`kVTCompressionPropertyKey_UsingHardwareAcceleratedVideoEncoder` on the
actual compression session, but this SDK's Rust-facing source API does
not expose that session. Claim hardware selection only with backend
evidence and corroborated real-device measurements, or direct evidence
from the exact encoder hierarchy.

References:
- [W3C outbound RTP statistics](https://www.w3.org/TR/webrtc-stats/#outboundrtpstats-dict)
- [Apple hardware-encoder session property](https://developer.apple.com/documentation/videotoolbox/kvtcompressionpropertykey_usinghardwareacceleratedvideoencoder)
- [RFC 6184 H.264 RTP negotiation](https://www.rfc-editor.org/rfc/rfc6184.html#section-8.2.2)

## Next controlled A/B (not yet run)

1. Follow DEVELOPER.md, explicit one-source loopback lab, fresh process and
   consent per run. Use same calibrated 1080p60 fixture and subscriber;
   no physical screen capture in CI.
2. Record at least three 60–120s motion runs with current Auto, no changes
   to input dimensions, frame rate, codec or cap. Include separate static
   late-join diagnostic. Compare source and handoff counters against
   these encoded counters and receiver unique decoded/presented frames.
3. If actual stats are software despite advertised VideoToolbox, create
   a distinct opt-in backend preference A/B, Auto vs VideoToolbox vs
   Software. Verify **actual** encoder selected or record fallback;
   no forcing production codec/encoder based on capability alone.
4. Test H.264 profile/bitrate/quality limits and CPU vs bandwidth
   separately. If native ingress >=55 fps but encoded rate falls behind,
   prioritize measured encoder bottleneck; if encoded >=55 but receiver
   does not, inspect transport and decode/presentation rather than
   optimizing SCK. Count unique visible receiver frames, not callback
   count, adapter success, encoded duplicates or SDK FPS alone.
5. Measure physical CPU/energy/thermal, encoder interval time, actual
   bitrate and resolution, remote motion cadence and text legibility.
   Same-Mac loopback is not a long-haul, two-device or Zoom comparison.

No user device test, app start, permission automation, new public service,
or actual hardware/codec A/B has been performed by this patch.
