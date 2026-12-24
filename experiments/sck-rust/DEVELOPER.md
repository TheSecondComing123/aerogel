# Explicit real-device developer probe (experimental, no automatic capture)

Standalone opt-in test candidate, **not** the normal Aerogel app, install,
remote deployment, or default backend. GPUI Share remains DesktopCapturer.
The probe uses the same call crate, typed SCK output/generation controller,
native buffer handoff and real encrypted LiveKit publication lease. It
supports one selection per process, Motion profile only, no silent
fallback, capture at launch or background restore.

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
LAB_ROOM="sck-lab-$(openssl rand -hex 6)"
export AEROGEL_URL=ws://127.0.0.1:7880
export AEROGEL_TOKEN="$(cargo run --quiet --locked -p call --example token -- native-probe "$LAB_ROOM")"
export AEROGEL_KEY="$(openssl rand -hex 20)"
# Disposable viewer URL in clipboard, not printed. Paste manually into
# a fresh local private Chrome window; keep the tab local.
printf 'http://127.0.0.1:5173/r/%s#%s' "$LAB_ROOM" "$AEROGEL_KEY" | pbcopy
cargo run --locked --release -p call --features sck-proof --example sck-developer -- --dev-sck
```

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
   second selection in process. Verify remote tile/track removed, no new
   unique capture after revoke (already-transmitted packets may arrive).
6. **quit** revokes before room close, waits native stop and worker terminal
   close. 15s timeout is **test failure**, never success. Use normal stop/
   quit, not suspended/background process. If teardown uncertain, quit
   process and check OS sharing indicator before continuing.

Afterward close private browser, stop local servers, clear credentials:

```sh
unset AEROGEL_TOKEN AEROGEL_KEY AEROGEL_URL LAB_ROOM
printf '' | pbcopy
```

## Separate static/E2EE cases (not a motion pass)

Static replay/cache proof is **not wired into this harness**. Initial
static window may not yield a first remote picture, or late subscriber may
wait for content changes. Do not count idle/black keepalive/cached tag
as fresh capture. Run static first selection and late join as distinct
diagnostics; document Started/Complete/Idle status, picture age, remote
decoded picture. See STATIC-REFRESH.md for bounded-copy integration.
Motion evidence does not establish static reliability.

Worker verifies requested GCM, enabled manager, actual encrypted publication
metadata. This is not direct proof of decoded picture. Correct-key local
viewer should decode and wrong-key local viewer (same disposable room,
different temporary key fragment) must not show selected pixels. Don't
save sensitive WebRTC dumps. Test picker Cancel, Start after cancel must
do nothing, Stop while starting/publishing, system Stop, lock/blank,
reconnect and old track. Each in fresh explicit runs. No auto restart/
fallback. Physical user approval and evidence required before normal app UI.
