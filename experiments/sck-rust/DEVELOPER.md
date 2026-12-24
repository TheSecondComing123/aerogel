# Explicit real-device developer probe (experimental, no automatic capture)

Standalone opt-in test candidate, **not** the normal Aerogel app, install,
remote deployment, or default backend. GPUI Share remains DesktopCapturer.
The probe uses the same call crate, typed SCK output/generation controller,
native buffer handoff and real encrypted LiveKit publication lease. It
supports one selection per process, Motion profile only, no hidden capture
backend fallback, capture at launch or background restore. The SDK may
choose a compatible encoder instead of a requested preference; measure it.

A Mac user runs the probe, chooses a source in Apple's normal system
consent UI, then explicitly types Start. The picker only offers a
single display or window. It must be exclusive to this probe; quit any
other running Aerogel app. No source enumeration, permission automation,
automatic join or recording. Unexpected/off-main picker callbacks fail
closed; callback thread behavior remains physically unverified.

## Hosted build/test (safe without opening picker)

```sh
cargo check --locked -p call --features sck-proof --example sck-developer
cargo build --locked --release -p call --features sck-proof --example sck-developer
cargo test --locked -p call --features sck-proof --lib sck_ -- --nocapture
cargo check --locked -p call
```

Compile/link and synthetic tests only. **Do not launch the example in CI.**
Actual permission/picker, capture, E2EE decode and physical throughput remain
unverified until a consenting Mac user runs a bounded manual test.

## Physical test: same Mac, isolated local SFU and browser

Use a disposable workspace and no real/live calls. Select a deliberately
non-sensitive test window (an offline page with moving shapes/text), never
a desktop containing email, credentials, or private data. No recording.

Worker permits only explicit ws://127.0.0.1:<port> or
ws://localhost:<port> development endpoint with ephemeral GCM room key.
Use local dev LiveKit 1.14.1 and dev/livekit.yaml (devkey/secret,
H.264 only). For example, pinned local Docker image with **host port
mapping bound only to loopback**:

```sh
docker run --rm -p 127.0.0.1:7880:7880 -p 127.0.0.1:7881:7881 \
  -p 127.0.0.1:7882:7882/udp -v "$PWD/dev/livekit.yaml:/livekit.yaml:ro" \
  livekit/livekit-server:v1.14.1 --dev --config /livekit.yaml --bind 0.0.0.0
```

Alternatively use an already-prepared official pinned LiveKit server binary
on Mac explicitly listening on loopback. No public tunnel, DNS, port
forwarding or production credentials. Dev config advertises loopback.
A second **physical** device cannot receive from this loopback-only
experiment. Do not relax address guard or expose dev credentials to make
that work. Use a second participant in Chrome on the same Mac. A later
separately approved LAN/remote encrypted SFU with authenticated URL/ICE
config is required for true two-device network/CPU measurements.

In another terminal run the local web guest page:

```sh
cd web
cp .env.example .env     # isolated dev copy only
pnpm install --frozen-lockfile
pnpm dev --host 127.0.0.1
```

In a third terminal, repository root, use disposable random lab room and
ephemeral key. No secrets in command-line arguments, logs, screenshots,
chat or shell history. Disable shell tracing, don't print variables;
token is captured from the local dev tool. Local temporary process
environment, clear after run.

```sh
set +x
LAB_ROOM="scklab$(openssl rand -hex 6)" # guest room names must be lowercase letters/digits
export AEROGEL_URL=ws://127.0.0.1:7880
export AEROGEL_TOKEN="$(cargo run --quiet --locked -p call --example token -- native-probe "$LAB_ROOM")"
export AEROGEL_KEY="$(openssl rand -hex 20)"
# Disposable viewer URL in clipboard, not printed. Paste manually into
# a fresh local private Chrome window; keep the tab local.
printf 'http://127.0.0.1:5173/r/%s#%s' "$LAB_ROOM" "$AEROGEL_KEY" | pbcopy
cargo run --locked --release -p call --features sck-proof --example sck-developer -- --dev-sck
```

The invocation above remains Auto encoder and Disabled sender FEC.
The explicitly optional `--encoder=...` and `--fec=...` flags are
described in [ENCODER-TELEMETRY.md](ENCODER-TELEMETRY.md) and
[REPAIR-EXPERIMENT.md](REPAIR-EXPERIMENT.md). Change one preference per
fresh matched lab trial; neither is a global SDK or normal app setting.
Do not use an FEC-enabled server configuration for the encoder-only
comparison. The physical test and privacy gates remain identical.

Viewer uses key fragment locally, not sent to the web server. Use private
browser window and clear ephemeral clipboard after pasting. Turn mic/camera
**off** in web lobby, enter lab display name and Join. No production.

Terminal commands:
1. **join** explicitly connects encrypted loopback room; wait Joined.
   No capture.
2. **pick** opens Apple system picker. Select non-sensitive test window or
   Cancel. Terminal must say prepared/no capture.
3. **start** starts only previously selected generation. Publication begins
   muted and grants only after current authorized native start, first
   frame and encrypted publish success. Wait Live. If no Complete or
   first decoded picture arrives, record failure, Stop and Quit.
4. **status** repeatedly during 60–120s continuous motion from selected
   test window. Count deltas complete/native/forwarded; verify actual
   viewer decoded/presented H.264 frames, resolution, codec, freeze/drop
   and bitrate in Chrome WebRTC stats for exact screen track. Also
   first-picture delay, physical CPU/energy/thermal. Repeat three times
   with new explicit process. 16:9 target 1920×1080 @60fps, aspect-fit
   otherwise; practical pass ≥55 decoded/presented FPS sustained motion,
   not source counters or brief peak.
5. **stop** revokes gate, mutes/unpublishes track, stops SCStream; no
   second selection in process. Verify remote tile/track removed, no
   newly admitted capture after revoke. One SDK call already admitted at
   its final gate check may still enter or return after asynchronous revoke;
   previously submitted packets may arrive. Synchronous drain confirms
   return, not removal of packets already in transit.
6. **quit** revokes before room close, waits native stop and worker terminal
   close. A 15s timeout in the responsive event loop is **test failure**, never
   success. It is not a hard kill: a wedged synchronous SDK handoff or
   worker join can block the loop. Use normal stop/
   quit, not suspended/background process. If teardown uncertain, quit
   process and check OS sharing indicator before continuing.

Afterward close private browser, stop local servers, clear credentials:

```sh
unset AEROGEL_TOKEN AEROGEL_KEY AEROGEL_URL LAB_ROOM
printf '' | pbcopy
```

## Sender-side measurement output

Each `status` has cumulative, generation-scoped counts and host-monotonic
milliseconds since preparation. Counters survive Stop and print again after
orderly Quit; no frame payload, pixel checksum, room or track identity is
saved. Compute rates between two status readings during a controlled motion
interval using their `clock_ms` difference. The terminal summary is not a
sustained motion-rate measurement if it also includes static content.

- `complete`: all valid-sample Complete callbacks, including unready
  samples; `started` and `idle` are excluded from fresh cadence. `first_complete_ms`/`last_complete_ms` and
  `complete_callback_span_fps` cover the entire first-to-last Complete span,
  not the wall-clock interval after the last callback. This is callback
  arrival time, not content PTS or proof of unique content.
- `handoff_accepted` counts accepted offers, including replacements;
  `worker_taken` counts offers actually taken by the worker. A complete
  frame may be invalid, have no image or be dropped by mailbox pressure.
  `native` counts validated native SDK submissions, and
  `adapter_forwarded` means only that the local SDK forwarding API returned
  true. None of these establish encode, network delivery or viewer FPS.
- `complete_interval`, `callback_to_worker`, `callback_to_sdk` and
  `sdk_sync_call` and `static_cache_copy` give sample count, bounded p50/p95 upper estimates and
  max in microseconds (rounded up). The SDK timing measures synchronous
  fresh API handoff only, not asynchronous encoding. The cache-copy timing
  measures the separate owned static-copy cost after fresh submission;
  no replay is counted in the fresh timing histograms. No per-frame logging or heap growth.
  Live relaxed-counter reads may be momentarily inconsistent; rely on
  settled counts after teardown for accounting and on viewer measurements
  for actual decoded/presented frames.

## Separate static/E2EE cases (not a motion pass)

### Native-wrapper lifetime regression
Pinned `webrtc-sys` 0.4.1 has an upstream-confirmed autorelease defect:
[LiveKit PR 1763](https://github.com/livekit/rust-sdks/pull/1763) fixes the
temporary `RTCCVPixelBuffer` returned by `get_cv_pixel_buffer` retaining its
image until the Rust worker exits. Source archive SHA256
`4e73ad7421bc6a3da3173936701d51a14aebad1b2ebd54d52e226a5b67744400`
matches Cargo.lock; `src/objc_video_frame_buffer.mm` creates no pool around
the getter. The bridge consumes one caller CV reference into a native
frame wrapper whose own reference survives a temporary autorelease pool.
The harness drains a pool per worker handoff (both fresh and replay),
not at thread shutdown. A synthetic test counts actual CoreVideo destruction
across 64 sequential native owners on a separate Rust thread, checks native
dimensions after pool drain, then checks destruction after final owner drop.
No capture permissions or network required. Actual memory/energy improvement
still requires physical measurement; no dependency upgrades.

The opt-in harness now connects the static refresh policy to the native
publisher worker. Fresh frames retain the native path. After fresh handoff,
the worker attempts a separate immutable 420v buffer copy only while that
frame is current; never copy on the SCK callback. A newer Complete (including
one rejected at mailbox admission or with invalid payload) invalidates old
cache at the next worker observation, so a late subscriber or Idle cannot
cause replay of the prior sequence. The one-slot mailbox is independent of
the SDK handoff barrier to retain the latest Complete while SDK submission
is busy. Invalid/unready or unknown samples also advance a separate
uncertainty floor so earlier queued originals cannot be newly admitted;
`uncertainty_drop` counts such dropped worker frames. Valid newer Complete
does not set this floor, and a newer valid sample can resume motion.
Stop, terminal callbacks, and track revocation close that barrier;
already-submitted frames may still arrive remotely. The worker releases its
copy on exit and synchronous drop drains it.

After exact authorized stable-track grant, idle ticks may resubmit current
owned pixels (first picture, matching subscriber, or Idle). Maximum one
attempt per second; adapter rejection retries, not proof of browser decode.
No source-frame count includes replays. Status separately exposes
`cached_copies`, `copy_failed`, `replay_attempt`, `replay_forwarded`.
Actual native capture is not blocked solely by a failed/static copy, but
if the newest copy was lost there is intentionally no replay fallback.
The fresh path clones one CF reference before handoff; copy bandwidth and
allocation overhead must be measured, not called free. The copy does not
yet replicate vetted color attachments; evaluate static-vs-fresh color
and range on physical hardware before any production use.

Run separate static first selection, late subscriber, and A→B final Complete
then Idle cases with a distinct non-sensitive marker. Deliberately reject B
and verify no A cache replay (receiver may retain its last decoded A until
a fresh update; record this as a static delivery failure, not success).
Check remote decoded B eventually on a valid final Complete, matching stable
track, no subsequent new unique frame after Stop. Do not count Idle/black
keepalive/cached marker as fresh acquisition. Record Started/Complete/Idle,
native vs replay counters, remote first picture and picture age. If no
Complete follows Started, report missing source; never reinterpret
Started as pixel-valid just to pass. See STATIC-REFRESH.md for policy
background. Motion evidence does not establish static reliability.

Worker verifies requested GCM, enabled manager, actual encrypted publication
metadata. This is not direct proof of decoded picture. Correct-key local
viewer should decode and wrong-key local viewer (same disposable room,
different temporary key fragment) must not show selected pixels. Don't
save sensitive WebRTC dumps. Test picker Cancel, Start after cancel must
do nothing, Stop while starting/publishing, system Stop, lock/blank,
reconnect and old track. Each in fresh explicit runs. No auto restart/
fallback. Physical user approval and evidence required before normal app UI.
