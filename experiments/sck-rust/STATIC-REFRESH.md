# Static bootstrap/late-join replay (opt-in developer harness only)

Static SCK content is not an ordinary 60-fps camera. The pinned
`vendor/libwebrtc/src/native/video_source.rs` increments captured_frames
before returning the adapter-forwarded result. Its initial raw black
keepalive task exits as soon as any frame was submitted, even if it never
reached an attached/negotiated sender. SCK may deliver one new Complete
frame followed by Idle forever. First native-buffer pointer identity on
the publisher is therefore not first remote decoded picture.

Apple [SCFrameStatus.started](https://developer.apple.com/documentation/screencapturekit/scframestatus/started)
describes the first frame sent after stream starts; [Complete](https://developer.apple.com/documentation/screencapturekit/scframestatus/complete)
means a new successfully generated frame. [Apple sample](https://developer.apple.com/documentation/screencapturekit/capturing-screen-content-in-macos)
admits only Complete. [WWDC22](https://developer.apple.com/videos/play/wwdc2022/10156/)
specifies that Idle has no new IOSurface. Therefore the prototype treats
Started as a separate diagnostic status (not sufficient to admit frame).
Complete still requires valid, data-ready CMSampleBuffer, image reference,
expected video-range NV12 format, exact dimensions/planes. Blank,
Suspended and Stopped terminalize; invalid samples or unknown status
advance an uncertainty watermark to quarantine the previous queued originals
and cached replay, without inventing a Complete observation or asserting
terminal. A newer valid Complete resumes ordinary motion. A real static
window must be tested for whether Complete follows Started. Never fabricate
a missing image or accept a Started buffer blindly.

## One cache per authorized generation

- On every Complete with readable sample status (even unready or missing
  the usable payload), assign a monotonic generation-local frame sequence, invalidate the older cached sequence **even if the
  mailbox dropped this callback**. Do not use periodic snapshots as if
  they were current. The pure model serializes this transition; actual
  callback publishes newest sequence atomically so it never waits
  for a slow handoff/copy. Worker checks latest sequence on copy installation
  and again under the publication generation gate immediately before replay.
  A separate monotonic uncertainty floor applies only to invalid/unready
  samples and unknown status (including Started, which is diagnostic).
  Ordinary valid Complete callbacks may arrive faster than the worker:
  they never set that floor, so originals can still flow while replay
  requires exact latest equality.
- A validated fresh native SDK submission permits source-readiness even if
  independent cache copying fails or a newer callback arrives during copying.
  Replay still requires an independently owned copy of the newest sequence.
  Fresh submission happens before copy; ack arms replay even if the latest
  copy is not yet available. The cache stores one immutable independent frame only. This research
  helper copies actual 420v NV12 planes at bounded dimensions into a fresh
  IOSurface-backed CVPixelBuffer, honors input/output row strides and
  initializes padding. It locks source read-only and destination writable,
  releases both, never holds the original SCK surface in the cache, never
  mutates an image after handing to SDK. Replay clones only the owned
  independent reference, adopted by NativeBuffer exactly as camera uses.
  Color attachment whitelist (matrix/primaries/transfer/range) still needs
  real validation; copying arbitrary attachment references could retain SCK
  resources.
- Only an actual publication success **plus current authorized unmute**
  informs publication_ack(id, stable RTC track id). First replay may be
  attempted on the next worker idle tick (up to 100 ms while quiet), not
  another publication. Match publisher
  `RoomEvent::LocalTrackSubscribed {track}`, pinned vendor/livekit room/mod.rs
  144 and 1789; it may only fire for first subscriber, so an idle 1 Hz
  cache replay is also eligible. ParticipantConnected is not proof of
  subscription, can optionally prompt recheck, never new publication.
  Stable track identity from lease, not SID or any subscriber event.
- Coalesce duplicate notifications, limit attempts to 1 Hz even when SDK
  adapter rejects, retry pending on false. A successful submission is not
  proof encoding or browser presentation. Moving screens normally flow
  fresh frames; idle-only tick may replay current owned image.
- Refresh reuses the existing source/track. Give the submission a current
  valid RTC timestamp (the original PTS remains acquisition/optical-age
  evidence, not new capture). Replays are tagged and excluded from unique
  acquisition or honest motion-FPS claims. SDK keyframe/PLI response and
  real receiver presentation require end-to-end measurement.
- Revoke atomically closes the handoff gate. The worker clears the owned
  cache on exit and Ingress drop drains/joins synchronously. An already
  in-flight SDK call may finish; do not claim hard bounded teardown if it
  wedges. The final gate and watermark check is the handoff admission
  point. A call already admitted may enter or return from the SDK after an
  asynchronous revoke; no new admission after the revoke is observed.
  Synchronous drain confirms the admitted call returned, not that packets
  already handed to SDK vanished. Reject delayed copy completion,
  ack and subscriber event of revoked generation even if same SID. New
  selection creates a new cache; no replay from previous content. Already
  sent pixels may still arrive: mute/disable/unpublish/track tombstone
  remain publication lease responsibility.

## Cost tradeoff

An accurate cache cannot retain SCK's latest IOSurface indefinitely or
copy only every few frames and pretend it is current. Guaranteed latest
cache means copy every admitted Complete frame, or explicit independently
owned copy backed pipeline (both require profiling). NV12 payload at
1920×1080 is about 3.11 MB; 60 copies/s writes ~186.6 MB/s and reads
the same, plus allocation. 2560×1440 ×30 ~165.9 MB/s writes. Measure
copy duration, allocator/lock wait, retained surface count and CPU/energy.
For SCK depth 3 at 60 fps, Apple recommends surface release within ~33ms
(WWDC22 [surface lifetime](https://developer.apple.com/videos/play/wwdc2022/10155/)).
Consider bounded independent pool / GPU blit only after actual evidence.
The helper does not implement pool or GPU copy. Fresh direct native handoff
precedes copy, so cache work can overlap encoder work; copies can still delay
the next handoff. Inspect the separate `static_cache_copy` timing histogram. If newest copy fails or was dropped, cache
cannot safely replay until another valid Complete is copied; prefer silence
to stale content, log the condition. Physical static-drop recovery and
first picture after picker remain test gaps.

## Checks

Portable policy tests use synthetic scalar/Arc payloads: status, first
ack, new frame/copy race, retry rate limit, wrong generation/track,
revocation drops cache. Native hosted test (no capture) allocates two tiny
420v surfaces, copies pixels, changes/releases original, verifies owned
pixels and independent pointer, wraps replay through NativeBuffer and
checks cache still readable. Actual remote encoding/presentation not tested:

```sh
cargo test --locked -p call --features sck-proof --lib sck_refresh -- --nocapture
cargo check --locked -p call
```

Physical test only with explicit consent: still initial selection, wait
for Started/Complete/Idle event sequence, no blank first painted image,
publisher ack replay, second/third late subscriber, PLI/forced keyframe,
start/ack races, last Complete while busy, switch/lock/stop/reconnect
revocation, verify no post-revoke capture or replay. Compare decoded
remote unique frame vs replay count, actual optical age and CPU/energy.
