# Native synthetic-screen delivery benchmark

This exercise covers the current native Rust capture/convert/publish path, not the native UI.
The existing `AEROGEL_FAKE_SHARE=scroll` generator paints a deterministic 2880×1800 moving page with a 24-bit timestamp.
Its frames go through the real call crate's capture pacing, BGRA-to-I420 and resizing, H.264/E2EE publisher, local LiveKit SFU, Chrome's screen-track decoder and its video compositor. No screen, camera, microphone, or user call is opened.
The fixture refuses real capture and non-loopback SFU addresses.

The dedicated Actions workflow runs only on same-repository PRs with head branch `codex-benchmark`. It restores the existing app Cargo cache, builds **release** call example only, does not save a new target cache, and has a 35-minute limit. A cold release build will take longer than a normal cached debug test. LiveKit v1.14.1 published no Darwin archive, so on the macOS runner the workflow builds the official source instead of installing an unpinned Homebrew package. The official tag resolves to `8a74bad9688b94282ffb8f511a1f6645738886d1`, its Go module requires 1.26.9 and has pinned replace directives (so `go install module@version` is not equivalent). The source is checked out at the exact commit and compiled with its locked module graph (`-mod=readonly`).

Sources:
- [Official LiveKit v1.14.1 release and assets](https://github.com/livekit/livekit/releases/tag/v1.14.1)
- [Pinned upstream go.mod](https://github.com/livekit/livekit/blob/8a74bad9688b94282ffb8f511a1f6645738886d1/go.mod)
- [Hosted macOS image includes Chrome](https://github.com/actions/runner-images/blob/main/images/macos/macos-15-Readme.md)

## Local command on a disposable macOS machine

With Rust 1.100.0 (repository toolchain), Node 24, pnpm 12.30.1, Go 1.26.9 and Chrome installed (no Alan Mac needed):

```sh
git clone https://github.com/livekit/livekit.git /tmp/livekit-v1.14.1
git -C /tmp/livekit-v1.14.1 checkout --detach 8a74bad9688b94282ffb8f511a1f6645738886d1
(cd /tmp/livekit-v1.14.1 && GOTOOLCHAIN=local CGO_ENABLED=1 go build -mod=readonly -o /tmp/livekit-server ./cmd/server)
cargo build --locked --release -p call --example native-share-bench --features fake-camera
pnpm -C web install --frozen-lockfile
cp web/.env.example web/.env
sed -i '' 's|ws://localhost:7880|ws://127.0.0.1:7880|' web/.env
pnpm -C web build
/tmp/livekit-server --dev --config dev/livekit.yaml --bind 127.0.0.1 > /tmp/aerogel-native-livekit.log 2>&1 &
livekit=$!
(cd web && set -a && . ./.env && set +a && HOST=127.0.0.1 PORT=5173 ORIGIN=http://127.0.0.1:5173 node build/index.js) > /tmp/aerogel-native-web.log 2>&1 &
web=$!
trap 'kill "$livekit" "$web" 2>/dev/null || true' EXIT
export NATIVE_SHARE_BIN="$PWD/target/release/examples/native-share-bench"
# Wait until http://127.0.0.1:7880 and http://127.0.0.1:5173 respond.
(cd web && COUNT=3 SAMPLE_SECONDS=10 node tests/native-share-perf.ts)
```

## Measurements and gates

- For each start, wait for an encrypted SCREEN_SHARE publication, a decoded H.264 inbound RTP stream on the actual screen tile, and the fake content's valid white/black timestamp row in a presented video frame. Black/keepalive frames alone cannot pass. Report observed first picture and first tagged picture relative to the command write (includes local IPC/observation).
- After a 2 s warmup, record raw receiver stats and presentation callbacks per second for 10 s: decoded FPS, received bitrate, frame size, dropped/lost/freeze counters where available, decoder implementation and efficient-decoder flag where available. Calculate rates from elapsed RTCStats timestamps, not the nominal interval. Refuse a counter-source switch or a run with no advancing decoded, received and presented content.
- The sampled timestamp row supplies approximate fake-generator-to-browser-presentation age on the same host. It is intentionally sampled sparsely to reduce readback cost, and does not measure physical screen response or an actual capture API. The synthetic pattern is the same after switching; switching verifies announcement, unchanged publication SID and ongoing presentation, not source identity or privacy of native picker.
- Stop must remove the publication and detach its video; each restart must create a new screen publication. Leave must terminate the native call cleanly.

Treat any missing SDK/platform capability or decode failure as a diagnostic failure, never as zero latency or a measured speedup. Hosted VM CPU/GPU, local SFU and one Chrome receiver are separate from Alan's M5, a real ScreenCaptureKit source, constrained networks, and multiple viewers. No absolute performance target or hardware-encode claim. To compare revisions, hold runner image/architecture and codec/device behavior constant, use release builds and retain all raw results. A later Mac/actual capture run is still required.

Hosted Darwin note: cgo must be enabled because the pinned go-osstat Darwin implementation exposes CPU Stats/Get only with cgo; the hosted Xcode clang is used without any upstream patch.


## Optional synthetic NV12 experiment (local branch only)

Build the same release example and start the same local encrypted SFU and web fixture
as above. Keep the same host, 15 fps cap, 3 Mbit H.264 encoding parameters, count
and sample window. Run both variants using separate output files:

```sh
for path in bgra nv12 nv12 bgra; do
  (cd web && AEROGEL_SHARE_PATH="$path" node tests/native-share-perf.ts) \
    > "native-$path-$(date +%s).jsonl"
done
```

The existing BGRA fixture uses 2880×1800, changes the entire image every tick,
copies/diffs, converts to I420 and scales to 2560×1600. The NV12 fixture
preconverts and scales that same reference page once, scrolls the resulting
Y/UV planes at output size (rounding scroll to two rows for chroma alignment),
and reinforces the same timestamp marker. It allocates a fresh IOSurface-backed
CVPixelBuffer each frame (not unsafe reuse) and transfers its sole owned
reference to the SDK NativeBuffer, mirroring the camera's ownership model.
The complete original share lifecycle and browser E2EE / H.264 tests run
in both modes, on one common native pipeline and encoding policy.

Compare real decoded counters and presentation, sender encoded/sent counts,
capture-stage intervals, allocation/plane-fill cost, and optical age. The scene,
output size, configured send rate, codec, bitrate, and lifecycle are matched;
frames are not bit-identical because scrolling before vs. after scaling differs.
This measures the **native-buffer handoff**, not real ScreenCaptureKit
acquisition or verified end-to-end zero-copy. The synthetic NV12 route still
writes every pixel on CPU. Browser decoding and sending can use different
drivers in virtualization; report encoder implementation/power and the adapter
result. The result must not be reported as M5 performance or 1440p60 support.


### 60 fps stress point

Setting `AEROGEL_SHARE_FPS=60` opts into the **synthetic only** 60 fps capture
deadline and matching 16 Mbps H.264 cap. Otherwise the 15 fps / 3 Mbps baseline
is unchanged. The 60-fps experiment still emits 2560×1600, not exactly
2560×1440. It does not change any default application publishing mode.

The opt-in `native-nv12-benchmark.yml` workflow runs only on same-repository
`codex-native-nv12-experiment` pull requests. It runs ABBA for each cap (reversed
for the 60-fps cap), `COUNT=2` and a 10-second steady interval, collecting per-run
JSONL/stdout, stderr and an exit code even when any condition fails. Compare
BGRA vs NV12 within each configured rate/bitrate; across-cap comparison changes
both bitrate and frame rate. The experiment does not claim physical Mac
capture/encoding throughput.
