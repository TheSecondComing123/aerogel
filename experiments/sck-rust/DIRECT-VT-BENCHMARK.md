# Direct VideoToolbox encoder evidence

This is an opt-in stack experiment on top of `986566f73aa4883dc726d61c9e8469c49bb113c4` (#10 native-share research branch). It does not wire an encoder into the app and does not capture the desktop or use a camera/microphone.

## What it measures

- Native synthetic IOSurface-backed NV12, 1920×1080, 60 frames/s, 600 distinct PTSs, 8 Mbps requested, explicit IDR every 120 frames.
- Two deterministic scenes: coherent tiled motion and an adversarial scene whose every active NV12 sample changes each frame, including the calibrated frame stamp.
- The first 30 32-pixel-wide bars carry the browser receiver's CRC4-protected 20-bit source stamp. Use normalized centers `16/1920, 944/1920, 32/1080`. Verify decoded/presented marker transitions separately; unique encoded timestamps do not prove unique visible frames.
- Absolute source deadlines; late/catch-up submissions are independently measured.
- Actual VideoToolbox hardware property, queried **after encoding**.
- Encoder callback entry minus submission. Counts/bytes/latencies include the first frame and all forced IDRs. No per-frame logging within the timed loop.
- H.264 Annex B coded picture presence, IDR with SPS/PPS, stable constrained-baseline profile and level suitable for 1080p60.
- This does not measure SCK capture time, display latency, visual quality, energy, real bitrate allocation under loss, or trans-Pacific transport.

## Run locally on a supported Mac

From the repository root (no application, network, permissions or capture):

```sh
cargo build --locked -p call --features direct-vt --release --example direct-vt-benchmark
target/release/examples/direct-vt-benchmark motion > motion.jsonl
python3 experiments/sck-rust/direct_vt_score.py motion.jsonl
target/release/examples/direct-vt-benchmark full_change > full-change.jsonl
python3 experiments/sck-rust/direct_vt_score.py full-change.jsonl
```

Exit 77 denotes explicitly unavailable hardware. Other failures are errors. A supported host must show the correct hardware property, all 600 unique output timestamps, valid stream configuration, successful drain and sustained source pace. An unsupported host **does not** pass the hardware gate.

The isolated workflow runs only for the same-repository `codex-direct-vt-experiment` PR branch on a pinned macOS runner label and uploads raw JSONL and summaries. A successful local parser unit test is not a hardware test.

## Paired baseline protocol

The direct encoder-stage callback interval has no equivalent SDK-managed per-frame callback exposed by the existing baseline API. Do not compare it against SDK `total_encode_time / frames_encoded` as if identical or compare it to the old source submission timing. The local stage benchmark decides only whether direct hardware encode is within budget.

To compare #10's SDK-managed native NV12 source and the direct pre-encoded path, use the same fixture and application-owned LiveKit encrypted room envelope on the same Mac, with single-layer H.264, identical requested frame rate/bitrate, receiver and network. Record actual baseline encoder implementation/codec, source deadline cadence, SDK-reported dimensions/frame counts/encoded mean time, total outbound transport bytes, direct encoder callback timing separately, and actual receiver CRC marker advancement.

Run at least three paired trials per workload, alternating A/B ordering and recording revisions, OS, power conditions, actual bitrate and receiver observations. No other calls or physical sharing. Reject comparisons if hardware/codec unknown or different, decoded dimensions differ, source pacing or receiver marker validation is absent, counters reset, encryption/peer authorization is not proven, or either path reconnects during measurement. Report unavailable rather than fabricate percentile data. A pass-through backend's SDK encode time is not the external VideoToolbox latency.

A successful run is not enough to claim quality parity. Obtain matched decoded-pixel quality metrics (e.g. PSNR/SSIM over source IDs), actual display/receiver timing, packet feedback/keyframe recovery, and controlled latency/loss tests before selecting a replacement production path. Neither this benchmark nor a local SFU loopback proves US–China performance.

### Native SDK-managed comparison and local receiver reproduction

The integrated publisher example supports `--sdk-loopback` and `--direct-vt-loopback`, with identical local-only synthetic fixture inputs. Starting the SFU is a **separate manual, isolated test**. The official [LiveKit v1.14.1 release](https://github.com/livekit/livekit/releases/tag/v1.14.1) has Linux and Windows assets but no Darwin binary. Do not download an unverified Mac executable or silently substitute latest Homebrew. On a dedicated Mac runner, build that exact release source (including its replacement dependencies) or provision a verified local binary of that release, then follow `web/tests/direct-vt-receiver.md`. A Docker/Linux SFU on a separate machine would no longer meet this experiment's loopback-only constraint.

Once the version-matched, isolated SFU is running on loopback, invoke:

```sh
cargo build --locked -p call --features direct-vt --release --example direct-vt-loopback
for pattern in motion full_change; do
  AEROGEL_PATTERN="$pattern" target/release/examples/direct-vt-loopback --sdk-loopback
  AEROGEL_PATTERN="$pattern" target/release/examples/direct-vt-loopback --direct-vt-loopback
done
```

For browser correctness and wrong-key negative testing, follow the exact commands in `web/tests/direct-vt-receiver.md`. Use its local disposable dev room only. Compare the two native modes' measured source and receiver cadence instead of direct callback p95 against SDK mean. Browser direct-mode evidence is separate; a baseline browser comparison requires the same receiver contract and matched SDK arm. The hosted workflow builds/links both native examples before any hardware invocation, and independently runs the portable browser probe on Linux. Neither portable probe nor compile/link is a live SFU/E2EE success.
