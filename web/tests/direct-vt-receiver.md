# Direct VideoToolbox synthetic browser receiver gate

This opt-in test exercises the real Aerogel guest UI and local LiveKit SFU with the
experimental native pre-encoded H.264 publisher and matched SDK-managed native baseline. It does not change production
guest behavior. It needs a physical Apple Silicon Mac with the integrated
`direct-vt-loopback` example, and valid loopback dev server configuration. It
never opens a screen picker or reads the real camera/mic. Use only a disposable
local test environment, never a real room or production credentials.

## Prepare the local environment

Build the integrated experiment revision. Use a pinned local LiveKit binary,
`dev/livekit.yaml`, devkey/secret, no production credentials, and binding only to
127.0.0.1. Follow the existing repo dev setup, but set `LIVEKIT_URL` to the exact
loopback URL and **run Vite in dev mode** (the existing receiver-QoE probe is
intentionally compiled out of production builds). For instance:

```sh
# In the repository (after integrating direct-vt publisher, fixture and vendor changes):
cargo build --locked --release -p call --features direct-vt --example direct-vt-loopback
pnpm -C web install --frozen-lockfile
# Terminal 1: only local test SFU; use the existing pinned LiveKit 1.14.1 dev binary.
livekit-server --dev --config dev/livekit.yaml --bind 127.0.0.1
# Terminal 2: no existing production .env, credentials or listeners.
LIVEKIT_URL=ws://127.0.0.1:7880 LIVEKIT_INTERNAL_URL=http://127.0.0.1:7880 \
LIVEKIT_API_KEY=devkey LIVEKIT_API_SECRET=secret \
pnpm -C web dev --host 127.0.0.1 --port 5173 --strictPort
# Terminal 3:
export NATIVE_SHARE_BIN="$PWD/target/release/examples/direct-vt-loopback"
for pattern in motion full_change; do
  for encoder in sdk-auto direct-vt; do
    (cd web && AEROGEL_ENCODER="$encoder" AEROGEL_PATTERN="$pattern" node tests/direct-vt-receiver.ts --direct-vt-loopback-browser)
  done
done
```

`AEROGEL_ENCODER=direct-vt|sdk-auto` defaults to direct-vt, and selects the exact native flag `--direct-vt-loopback-external` or `--sdk-loopback-external`. Every JSONL record includes the selected mode; a result claiming another mode fails. `CHROME` can specify an installed browser executable. `SAMPLE_SECONDS=3..10`
(default 5) controls each steady-state observation. The script refuses any other
flag-less run, nonlocal token URL, invalid dev token, unexpected participant,
unencrypted publication, unavailable marker probe, or missing native result.
It never starts servers, modifies the normal guest code, or writes results into
the checkout. The caller is responsible for starting *and stopping* the two local
servers; never expose the dev server or SFU to the public network. Run an isolated
host/network if you need a formal proof of network confinement (browser HTTP/WS
routes and test-only ICE configuration remove nonlocal targets, not a host firewall).

## Gates

- Each trial is a new random local room. There is exactly one browser guest and
  one publisher; the publisher verifies the guest identity before encoding.
- Correct key: GCM SCREEN_SHARE publication, actual 1920x1080 intrinsic video
  dimensions, H.264 RTP and a valid advancing CRC4 marker on the real tile.
  The shared fixture marker is 30 bars, centers `(16/1920, 944/1920, 32/1080)`.
  `firstCallbackMs` is relative to the local start command (approximate browser
  presentation), `firstTaggedSnapshotObservedMs` includes polling. Neither is
  physical optical latency. A qualified short 1080p60 sample requires >=55
  decoded, compositor and observed forward-marker fps in every sampled interval,
  >=80% marker coverage, an always-visible tab and matching dimensions. The
  unique marker rate is a lower bound, not guaranteed source or display FPS.
- Wrong key: separate matched trial with a different random key, zero decoded
  and zero presented video, and advancing encrypted H.264 inbound packet/byte
  counters from the same stream with GCM publication. This is intentionally
  stronger than testing that a page is black. If the receiver never subscribes,
  the counters are unsupported, the report switches/resets, or no traffic arrives,
  the negative experiment is inconclusive, never a pass. The negative case
  rejects *any* picture, so it does not need to sample pixels from unexpected video.
- Both runs require explicit stop, native clean exit + valid structured sender
  result with 1080p60 negotiated level, SFU unpublication and removal of the
  actual guest video and QoE handle. The runner closes its isolated context and
  reaps its own native child on failure. Output is allowlisted, numeric data,
  not raw RTC reports, room/track IDs, keys, tokens, screen content or debug logs.
- For A/B, run the integrated SDK-auto and direct-VT modes against the same
  fixture, pattern, Mac/Chrome/SFU versions, initial bitrate/fps and sample
  window. Allow normal SDK vs experimental direct adaptation behavior to differ
  and report it. SDK raw source frame count is not accepted direct AU count;
  compare receiver cadence, sender pacing and other shared metrics. SDK hardware
  state stays unknown, and direct mode requires verified hardware. The legacy timestamp-row `native-share-perf.ts` fixture is not a
  matched reference. This script alone does not make it one. Run multiple paired
  trials and report each, not only the best. The sender result, RTC counters and
  presented frame marker are distinct observations.

## Portable checks

```sh
(cd web && node tests/direct-vt-receiver.ts --probe)
(cd web && node --test src/lib/receiver-qoe.test.ts)
(cd web && CHROME=/path/to/chrome node tests/receiver-qoe.browser.ts --direct)
```

The first is a fixture check of the fail-closed negative gate; the second checks
CRC decode and counter math; the third exercises synthetic canvas, real
Chromium callbacks and marker coverage, with no native encoder or RTC media
transport. None qualifies as a working Direct VideoToolbox publication. Physical
Mac execution of this integrated prototype remains an explicit prerequisite.
