# Typed Rust ScreenCaptureKit ingress (default-off)

`call/sck-proof` is an isolated research feature. It does **not** replace
`share::start`, present a picker, request access, start SCStream, open camera,
or publish a room track. Normal builds do not compile the ingress or new
framework dependency. Source-level configuration follows the earlier
validated ScreenCaptureKit Swift type-check proof.

## Exact APIs and responsibilities

* Pinned `objc2-screen-capture-kit 0.3.2` provides typed
  `SCStreamOutput`, `SCStreamDelegate`, `SCStreamConfiguration`,
  `SCStream` and `SCContentSharingPickerObserver`. It uses the same
  objc2/core-media/dispatch crates as the existing call crate.
  The new lock entry uses the SHA-256 of the crates.io release archive
  (`74b7c539...11394`); verify lock resolution on hosted macOS.
* `prepare` only constructs an SCStream and installs the output on a serial
  queue using an explicitly authorized picker filter, with 420v pixel format,
  three-frame queue, desired dimensions, 15/60 fps and no audio. It does not
  call start. Current DesktopCapturer is still the only running app backend.
* `sample.image_buffer()` in existing pinned objc2-core-media returns an
  owned CFRetained reference. Complete SCK status and actual pixel format/
  dimensions are verified; blank/suspended/stopped or terminal SCK error
  revoke the generation. No CPU image bytes are read in the real callback.
* Ingress reuses the one-frame source gate, retains an immutable
  `camera::Picture`, wakes a worker without polling, and transfers its owned
  CF reference exactly as the current camera path does. The native wrapper's
  returned CVPixelBuffer pointer is checked against the original before
  submitting to LiveKit, but that does not prove encoder-internal zero-copy.
  No stream is announced before an admitted and wrapped frame.
* A hosted Mac synthetic test allocates/fills a tiny IOSurface-backed 420v
  buffer, invokes the same callback's `receive` method, waits for the
  NativeVideoSource, checks exact pointer identity, and verifies the held
  output object cannot forward later samples after ingress drop. No SCK
  instance, real capture, or room is used; there is no remote decoder or
  performance claim. The actual ObjC sample delegate is typechecked by the
  compiler but not exercised with a real CMSampleBuffer in this test.

## Hosted compilation/test only

```sh
cargo test --locked -p call --features sck-proof --lib sck_ingress
```

The cloud Linux host cannot execute this Apple-framework test. Keep it
separate until it compiles/links/runs on a disposable hosted macOS runner.
The pure Rust mailbox is tested separately under Linux. Nothing is launched
just by importing the compiled feature.

## Smallest route to integration

1. Add a main-thread owner using one `SCContentSharingPicker.sharedPicker`
   and one `SCContentSharingPickerObserver`. `present()` happens only after
   explicit Share/Change action. Do not use the WebRTC picker simultaneously.
   Observer receives filter/optional stream, not a source enumeration.
   Register/unregister exactly once; cancel keeps old source; picker failure
   reports an error. No automatic retry or capture authorization.
2. On accepted selection, calculate actual requested dimensions from
   contentRect × pointPixelScale, cap preserving aspect ratio and even pixels.
   Prepare a new stream with that selected filter, retain delegate and sample
   queue until stop completion; call startCaptureWithCompletionHandler only
   once the owner accepts the user selection.
3. Bind prepared stream identity to generation; use existing `ask/cancel/end`
   gate. First accepted new generation replaces any queued old picture;
   owner stops retired stream without ending new current generation. If system
   updates existing stream's filter, revoke old generation before processing
   new scope. Revocation, blank/lock, terminal stop, and local Stop close gate
   immediately, cancel pending selections, then unpublish existing track and
   stop SCK. Don't auto-resume.
4. Bridge receiver of first wrapped source to existing `Share.source`; arrange
   publisher so a track isn't announced before real authorized picture. Initial
   proof intentionally fixes dimensions and only emits once. Production must
   handle source change notifications/current aspect/resize and stop events
   instead of guessing (not implemented); exact stop/leave order must ensure
   queued RTC frames cannot be published after unpublish.
5. Inspect frame PTS/geometry and native SDK encoder stats, retention and
   sample queue residency. Apple's 3-surface depth at 60 fps means retained
   capture surfaces may stall acquisition if held over ~33 ms. Measure with
   actual authorized Mac screen and remote decoder, plus permission/cancel/
   window-close/lock/revocation and reselect tests, before enabling new backend.

Official references:
[ScreenCaptureKit sample](https://developer.apple.com/documentation/screencapturekit/capturing-screen-content-in-macos);
[system picker](https://developer.apple.com/documentation/screencapturekit/sccontentsharingpicker);
[picker observer](https://developer.apple.com/documentation/screencapturekit/sccontentsharingpickerobserver);
[stream callbacks](https://developer.apple.com/documentation/screencapturekit/scstreamoutput);
[queue depth and surface lifetime](https://developer.apple.com/videos/play/wwdc2022/10155/).
