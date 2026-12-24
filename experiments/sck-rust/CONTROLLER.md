# Controller prototype (feature-gated, not wired into the app)

This extends the typed ingress proof with a main-thread owner that can
**prepare/start/stop a selected SCStream**, using explicit generation tokens.
It remains private and uncalled by GPUI/call; defining the feature does not
register the system picker, create a real capture or publish a room track.
No real selection was made. The actual application still uses DesktopCapturer.

## Contract

- An explicit app Share action calls `Prototype::request`, then the host
  presents Apple's system picker on the main thread. Only the matching
  authorized picker result may call `selected(id, filter)`. This prepares
  SCStream but does not start it. Another explicit owner step calls `start`.
  Cancellation between these steps discards the prepared stream. App Stop
  while the system picker is still outstanding drains its actual terminal
  callback before another picker can open (the singleton has no request ID).
- Main owner must serialize every callback and asynchronous publication event
  by generation and keep the selected session alive until callbacks settle.
  A first valid source notification may arrive before start completion; the
  host must hold it until successful Started and gate approval via source_ready.
  Starting is asynchronous: Stop revokes frame admission immediately, waits
  for the pending start completion, then stops that same SCStream. No restart.
- Stop invalidates the gate atomically without blocking the sample/UI queue
  on a slow native handoff. Host must immediately mute/disable the matching
  local track, unpublish and await acknowledgement, drain handoff/stop completion
  and keep the stream/output/queue alive. The pure controller rejects another
  request until both capture stop and actual unpublish settle. A late successful
  publish after revocation still requires unpublish, not a cancelled Future.
  Failed stop/unpublish acknowledgement leaves owner fail-closed. Unexpected
  owner destruction is best-effort only; direct production integration must
  guarantee owner lifetime through start/stop and asynchronous room operations.
- Prototype modes fit actual selected logical bounds × point pixel scale,
  preserve aspect/even dimensions. Motion 1920×1080 at 60 fps / 8 Mbps upper
  cap, `MaintainFramerate`; Clarity 2560×1440 at 30 fps / 5 Mbps cap,
  `MaintainResolution`. These are initial candidates, not measured
  optimum or guaranteed throughput. For 16:10 content these become
  1728×1080 / 2304×1440. The prepared stream and typed publish options
  share the same profile. Source/mode replacement deliberately waits for
  old stop and unpublish, then requires a fresh explicit selection. No silent
  fallback or auto restart.

## Why the real app is not connected yet

- The current lib.rs call-loop branch ignores subsequent Some(source) if a
  track was already published; it assumes a reused source. Direct SCK
  source/profile changes can require a new source and track. Its Leave /
  sleep / reconnect-giveup paths await room.close before dropping share.
  Gate must revoke synchronously before room operations. Do not hand-wave
  these existing lifecycle assumptions away.
- GPUI main.rs uses call.share()/share_other() to send commands to a worker.
  Add one explicit system picker owner on main, never alongside the existing
  WebRTC picker. The existing place::watch observer has process-long lifetime,
  updates area from unrelated/pending callbacks, and no clear; only commit
  annotation geometry with accepted generation and clear on stop.
- Host must bind publication lease to stable local RTC track identity
  (`rtc_track().id()`), not just `share.is_some()` or initial SID. Pinned SDK's
  LocalTrackRepublished can create a new SID for revoked track during
  reconnect; tombstone old identity until settle/room closes, immediately mute/
  disable/unpublish any stale republish. Don't cancel publish_track future
  after SDK add_track; server publication may already exist. Mute initially,
  then unmute only after current generation is authorized and successful
  publish confirmed. These actual SDK calls are not wired/tested here.
- Static first-picture problem still open: SDK raw keepalive stops after
  capture_frame even if no subscriber/track was attached and adapter returned
  false. ScreenCaptureKit can emit one Complete then Idle. Pointer-identity
  ingress test doesn't prove first remote decoded picture on static content.
  Need explicit publication-ack first frame replay and rare static refresh
  with an owned independent copy if necessary (never retain SCK pool surfaces
  indefinitely). Check late subscriber/keyframe behavior without keeping
  stale content after revocation.
- Callback metrics now separate complete, idle, terminal, invalid layout,
  latest replacement, busy contention, rejected-after-revocation and native/
  adapter-forwarded. They do not measure encoder retention duration or actual
  RTP. Native SCK callbacks never synchronously wait on mailbox or invoke UI.
  Owner must handle terminal event, release/wake worker; joins need a dedicated
  control worker, not a long blocking GPUI main-thread teardown.

## Verification

Portable lifecycle/status tests (reuse share_policy tests and mailbox tests).
On hosted macOS only:

```sh
cargo test --locked -p call --features sck-proof --lib sck_ingress -- --nocapture
cargo check --locked -p call
```

This typechecks all feature on functions and runs profile policy, generation,
and synthetic IOSurface ownership tests. Do not call the private prototype
on real sources in CI; no physical capture authorization. Exact SDK lock /
framework compile needs hosted run. The ordinary app remains unchanged.

Physical A/B checks when user authorizes actual Mac capture:

1. Use same authorized static test window, then deterministic scrolling/
   motion, same SFU, same receiver and output dimensions/profile. Baseline
   DesktopCapturer vs SCK; actual 3×60–120s for both modes on a physical Mac.
   Run static first join and late subscriber, first tagged presented picture
   and no false first black frame; do not count keepalive as fresh picture.
2. Verify consent UI, picker cancel, stale selection, cancellation before
   start, delayed start/stop, first frame-before-start, switch, source resize,
   background/lock/blank/system Stop/app Stop/leave/reconnect/republish.
   No new unique capture after gate revokes (already-sent packets may arrive).
   Track/tile gone and superseded SID muted/removed before replacement;
   stale output and annotation area never authorize a new source.
3. Log SCK complete/idle/terminal and actual PTS→callback age, mailbox
   busy/replaced/invalid/rejected drop counts, handoff and adapter rate,
   SCK surface lifetime/callback→last retained release. At depth3 and 60 fps,
   hardware encoder may retain capture surfaces longer than ~33ms and stall
   SCK; monitor actual retained pool use, not just pointer identity or
   synchronous submit time. If needed bounded independent CVPixelBufferPool
   copy fallback or careful queue tuning based on evidence.
4. Independently measure actual encoder frames/encode duration/implementation,
   H.264 RTP bitrate/fps and browser decoded/presented counters, dimensions,
   optical latency, loss/freeze, CPU/GPU/energy/thermal. Target under continuous motion (55+/27+ presented FPS), static idle
   intentional. Sweep candidate caps and measure weak-network adaptation.
   Physical capture, encoder-internal zero-copy, and targets remain unproven.
