# Event-driven ScreenCaptureKit feasibility (compile-only)

This is an isolated design proof, not a production integration or executable.
No Apple device, capture permission, app window, real sample or network has
been used to verify it.

* Current `crates/call/src/share.rs: capture()` uses the pinned WebRTC
  `DesktopCapturer::start_capture(None, callback)`. The SDK's
  `vendor/libwebrtc/src/desktop_capturer.rs` explicitly requires
  `capture_frame()` for each callback and exposes only BGRA bytes, not the
  `CVPixelBuffer`. The existing source selection is the SDK's internal
  ScreenCaptureKit system picker; a new direct SCK backend must own the
  system picker instead, never mix two active pickers.
* Apple's [ScreenCaptureKit guide](https://developer.apple.com/documentation/screencapturekit/capturing-screen-content-in-macos)
  and [SCStreamOutput](https://developer.apple.com/documentation/screencapturekit/scstreamoutput)
  provide push callbacks after `startCapture`; the stream controls cadence and
  desired output size/pixel format. [WWDC22](https://developer.apple.com/videos/play/wwdc2022/10155/)
  specifically describes 420v for encoding and retaining frames too long
  exhausting the finite surface pool. Start with `queueDepth=3`, [Apple's
  minimum](https://developer.apple.com/documentation/screencapturekit/scstreamconfiguration/queuedepth),
  one latest-frame slot, and prompt release. With 60 fps and depth 3, only
  about 33 ms of capture-queue residency is advisable.
* [SCContentSharingPicker](https://developer.apple.com/documentation/screencapturekit/sccontentsharingpicker)
  and [observer](https://developer.apple.com/documentation/screencapturekit/sccontentsharingpickerobserver)
  provide the filter/associated stream, user cancellation, and error; do not
  enumerate or bypass selection. On actual integration, require macOS 14+
  with existing backend as fallback for older versions rather than bypassing
  consent. Register the observer on main, dispatch its callbacks to the
  owner, and present only on the app's explicit Share/Change action.
* `SelectedCapture.swift` shows the exact SCK callback and reference contract.
  For the eventual Rust bridge the callback's owned pointer becomes
  `CFRetained::from_raw(NonNull::new(ptr.cast()).unwrap())` like the fake
  camera, on every path. Wrap this retained surface in a Send wrapper only
  while immutable, mirroring `camera::Picture`. The publisher worker transfers
  its one reference into `NativeBuffer::from_cv_pixel_buffer` using
  `CFRetained::into_raw`. Pinned `webrtc-sys 0.4.1`
  `src/objc_video_frame_buffer.mm` constructs an RTCCVPixelBuffer then
  releases the input reference. Do not pass a merely borrowed sample-buffer
  pointer or reuse/modify surfaces.
* `latest.rs` is a portable proof of a one-frame, generation-tagged mailbox,
  reusing Aerogel's existing source policy:
  - no polling timer; wake worker only for admitted complete frame
  - no unbounded queues or CPU BGRA copying; only complete frame status admitted,
    blank/suspended/stopped terminalize conservatively
  - callback drops on producer contention; pending switch commits on first
    valid frame, erases queued old frame, and ignores stale callbacks
  - explicit Stop or revocation invalidates the gate before stopping streams;
    synchronizes against synchronous SDK handoff, clears queued frames,
    closes worker, and requires immediate track unpublish.
* Separate owner lifecycle remains to implement: only one picker request
  outstanding; on cancellation preserve old source, pending errors preserve
  current. For a new independent selection, create a new generation and stream;
  first admitted new frame retires old SCStream on main. For system-driven
  update to an existing stream, revoke old generation immediately (never
  silently reuse it with changed permission scope), build new generation from
  new filter, and only publish after a valid new picture. Stop/error/lock of
  current source invalidates any pending selection; do not auto-resume. Keep
  output delegate alive until stop completion. Picker callbacks must be
  matched to their owner/current stream; late callbacks after Stop ignored.
* Actual dimensions should come from validated selected filter
  `contentRect * pointPixelScale`, aspect-preserving cap with even sides
  (`share_policy::Layout` equivalent), then validate first returned CVPixelBuffer
  dimensions and format. Retain capture PTS instead of stamping after the fact
  for latency measurement. Not implemented in this proof: window movement/resizing,
  picker indicator UI, dynamic size/rate changes, exact SDK timestamps, stream
  owner glue, overlay behavior, and call event publishing. Keep H.264 current
  behavior until real benchmark evidence. SDK may convert/copy internally;
  native buffer ownership is not end-to-end zero-copy proof.

## Checks

Portable lifecycle tests, including existing source-policy tests:

```sh
rustc --edition 2024 --test experiments/sck-event/latest.rs -o /tmp/sck-latest-tests
/tmp/sck-latest-tests
```

On a hosted Mac with SDK 14 or later, **type-check only**, not a capture run:

```sh
xcrun swiftc -swift-version 5 -target arm64-apple-macos14.0 \\
  -typecheck experiments/sck-event/SelectedCapture.swift
```

Do not run or ship this proof. Physical validation (only with explicit
permission and normal system selection) must cover cancel/selection change,
window close, screen lock, user Stop/revocation, no stale frames after
unpublish, and observed encoder and decoder rates with actual screen output.
