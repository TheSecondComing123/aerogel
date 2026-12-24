# Screen-share performance checks

Baseline (revision eb77394): the browser and native publisher each cap H.264 at 3 Mbps and 15 fps, with simulcast disabled. LiveKit adaptive stream is enabled in the web client, but it cannot choose a nonexistent quality layer. At low available throughput, the pinned JS SDK's default `maintain-resolution` protects text at the cost of frame rate, and a single-layer SFU cannot transcode encrypted media for a constrained viewer.

We already know from the prior Mac builder's tests that the scrolling case sometimes encoded, sent and received the same low number of frames; that points to publisher-side starvation rather than packet loss after encoding. It does **not** identify whether CPU, capture, or congestion control caused the varying encoder output. The H.264 profile ordering and E2EE are unchanged by the adaptive policy.

## Run (local development only)

Start the documented dev LiveKit and web servers. Run a real Chrome with the existing pinned SDK and codec patch:

```sh
cd web
node tests/share-perf.ts > /tmp/share-clean.jsonl
SLOW_KBPS=1500 SLOW_DELAY=60 SLOW_LOSS=1 node tests/share-perf.ts > /tmp/share-slow.jsonl
```

CI smoke test on Chromium: `SECONDS=5 EXPECT_SIMULCAST=1 node tests/share-perf.ts` asserts two H.264 encodings and both viewers continue decoding. No shaping needed for this smoke test.

Optional `SITE` (loopback URL), `CHROME` (executable path), and `SECONDS` (sample duration).
The benchmark never captures your actual screen: it generates a 2560x1440 canvas scrolling 6 pixels per 15 fps frame. All three peers join the same fresh disposable dev room with camera and mic off. Only the slow viewer's separate browser target is throttled, **before** navigation or peer creation. The script first calibrates an actual HTTP transfer in both viewer targets and rejects the test if the control is not faster, the capped transfer exceeds its requested limit, or either transfer is incomplete. This establishes HTTP shaping, not an independently verified UDP cap. It then rejects a media run as inconclusive unless the highest sender layer and fast viewer both exceed the cap and the slow viewer receives less. CDP can still fail to shape RTP correctly: use an external per-viewer network shaper for definitive bandwidth claims. The test deliberately does not report performance improvements when those gates are not met.

The JSONL includes first-picture observation, source frames requested, RTP sender/receiver counters, frame sizes, encoder/decoder and selected codec profile when reported, target bitrate/BWE, loss, freeze counters, and cumulative encoding/decoding times. A stats row can reset when an SSRC changes. Compare deltas by `id`/direction and actual `timestamp`, and never subtract across resets. Derive fps from frame deltas over seconds, Mbps from bytes * 8 / seconds / 1,000,000, mean encode milliseconds/frame from totalEncodeTime and framesEncoded deltas, and freeze seconds from totalFreezesDuration deltas. Observe first-picture time separately from steady state. Re-run at least five times per variant.

Diagnostic interpretation:

- Generated vs media-source frames: capture starvation or synthetic timer/renderer scheduling.
- Media-source vs encoded frames: encoder adaptation, CPU or congestion. Inspect qualityLimitationReason, targetBitrate, BWE and mean encode time; a reported bandwidth reason reflects the transport estimator, not proof that physical bandwidth was exhausted.
- Encoded/sent vs decoded, receiver freeze duration and packet loss: downstream delivery/decoding issue; the publisher's outgoing BWE is not the slow viewer's capacity.
- If bitrate oscillates while loss is low, test the same content/codec across controlled traffic patterns and compare receiver capacity estimates before choosing a policy.

## Adaptive policy and verification

The browser now enables `simulcast: true` for screen share only, keeps H.264 text capture at 3 Mbps/15 fps, explicitly preserves resolution, and disables backup codecs for this track. Old SDK browser-compatibility restrictions still choose one layer when necessary; the encryption configuration and profile pin remain unchanged. The pinned SDK patch also requests actual display pixel density for the screen track only, allowing full-resolution detail on a 2× Mac when the viewport warrants it (and potentially higher receive bandwidth). The viewer subscribes to only one encrypted, unmuted remote screen and keeps its choice steady as speakers reorder; encrypted camera and audio subscriptions are unchanged.

Compare the one-layer baseline by checking out revision eb77394 in a separate dev tree and copying this harness, against the candidate with the same test server, browser, dimensions and workload. The pinned `livekit-client` computes a second half-width/height layer at 0.75 Mbps and the same frame rate for this baseline, i.e. up to 3.75 Mbps total when both layers are active. `dynacast` can turn off unneeded layers. The SDK's `room/video/publisher.ts` checks E2EE compatibility before enabling simulcast (old WebKit <17.2 falls back) and disables screen simulcast on Firefox. It advertises the computed RID layers for the primary codec, and suppresses a different backup codec on encrypted tracks. Validate the encrypted path on the actual target browser nevertheless. Watch the publisher's additional CPU and uplink, per-viewer freeze time, and the actual readability of small text on both layers.

Two layers should be accepted only if the slow viewer's freeze time improves without materially hurting the fast viewer, publisher CPU/thermal behavior, join time, E2EE, or normal 1:1 sharing. If multiple concurrent hardware encodes or profiles perform poorly on the Mac, leave single-layer defaults and experimentally compare lower frame rate / explicit lower-resolution sharing or supervised quality mode instead.

For native sharing, mirror the two-layer hypothesis only after capture performance and Rust SDK encoding behavior are verified on a real Mac; the current code uses software pixel conversion and `share::FPS = 15`, and a new layer increases encode work. Do not silently enable VP9/AV1: current interoperability and native VideoToolbox rendering rely on H.264.

## What was tested in the cloud

`--probe`, with a Chrome headless shell, uses actual canvas capture at 2560×1440 and deliberately synthetic RTCStatsReport fixture values. It checks frame progress, exact capture size, track-specific report selection, field allowlist, and codec pairing. It is not an E2E call or encoder benchmark. The actual LiveKit 1.14.1 binary cannot start here (netlink permissions); an attempted direct browser peer connection also could not produce a decoded picture. No throughput, freeze-time, or native encode improvements are claimed until the real benchmark can run. The policy invariants are covered by web unit tests; the probe checks the gate on well-separated, underutilized, unshaped, and missing counter fixtures.

## Verification of actual concurrent layer delivery

Negotiating two encodings, receiving bytes, or seeing the image size at one instant is **not** a successful adaptation test. The strengthened gate records browser `requestVideoFrameCallback` counts grouped by the real frame's media-pixel dimensions, plus the inbound H.264 `framesDecoded` counter and last decoded dimensions. It requires three consecutive paired intervals, each with at least 750 ms of real-time overlap, at least three newly decoded **and** visibly presented frames per viewer, matching dimensions at both endpoints, no mixed-resolution presentation callbacks, no receiver statistics/element generation change and no counter reset. For shaping, the expected dimensions are 2560×1440 (fast) and 1280×720 (slow), and the original bitrate separation gate must pass both over the steady-state sample and during at least one qualifying concurrent run. For clean control and recovery, both viewers must meet the 2560×1440 gate. This is a minimum delivery criterion, not a claim of smooth 15 fps or of perfect text readability. Compare distributions and freeze/encode metrics across repeated runs.

A text-only scroll can compress to a few hundred kbps, so the cap may never bind. `SHARE_WORKLOAD=stress` adds deterministic synthetic moving texture to half the original text canvas. Use the same workload, browser, and time windows for both control and shaped runs; stress is intentionally artificial. Report it separately from normal scrolling. The clean control `EXPECT_FULL_CONTROL=1` and the three-second short fixture probe are distinct from the original five-second CI smoke run (which remains unchanged).

### CDP-only trial (local, ordinary dev servers)

```sh
cd web
node --test tests/share-gate.test.ts
# Control with actual delivered resolution checked on both viewers:
SHARE_WORKLOAD=stress EXPECT_SIMULCAST=1 EXPECT_FULL_CONTROL=1 SECONDS=24 node tests/share-perf.ts > /tmp/share-control.jsonl
# Cap trial, then remove the cap and observe recovery without leaving/rejoining:
SHARE_WORKLOAD=stress EXPECT_SIMULCAST=1 SLOW_KBPS=1200 SLOW_DELAY=60 SLOW_LOSS=1 SECONDS=30 RECOVERY_SECONDS=24 node tests/share-perf.ts > /tmp/share-shaped.jsonl
# Rootless HTTP calibration ONLY (not a WebRTC result):
SLOW_KBPS=900 SLOW_DELAY=60 SLOW_LOSS=1 SECONDS=6 node tests/share-perf.ts --network-probe
```

CDP-only shaping may affect HTTP transfers but not actual media. If the actual bitrate and overlapping rendered-layer gates fail, the run is **inconclusive**, not an adaptation pass. Recovery is observed even when the shaped-phase gate is inconclusive; the process still exits nonzero for that run.

### Real media shaping on a disposable Linux runner

Install `iproute2`, `iptables`, `socat`, real Chrome and pnpm; use Linux with passwordless `sudo` and network namespace privileges. Have the checksum-verified official LiveKit 1.14.1 binary ready. The script starts a fresh isolated SFU and Vite instance, so don't run two copies on one machine. On a throwaway runner:

```sh
cd web
LIVEKIT_BIN=/path/to/livekit-server CHROME_BIN=/usr/bin/google-chrome \
  OUT=/tmp/aerogel-share-evidence CAP_KBPS=1200 DELAY_MS=60 LOSS_PERCENT=1 \
  CONTROL_SECONDS=24 SHAPED_SECONDS=30 RECOVERY_SECONDS=24 bash tests/share-netns.sh
```

This creates two veth pairs in a temporary namespace: `198.18.0.0/30` for app/signaling/media, and `198.18.1.0/30` for Playwright CDP control. The latter admits only debugger TCP traffic in the slow namespace, so ICE cannot escape through an unshaped control path. There is no default external route in the namespace. Host-to-slow media, including UDP, is constrained by an actual Linux netem egress qdisc; the fast viewer remains on the host. The benchmark additionally rejects a shaped run unless the selected slow receiver path is UDP to the reserved media host. No candidate addresses or real screen content are dumped. The test opens the reserved benchmark app origin as a local trustworthy test origin in Chrome because synthetic getUserMedia needs a secure context; it does not weaken normal app settings. The recovery script removes only the temporary media qdisc and records its counters. Cleanup removes the temporary network namespace, proxies, Chrome and servers. Browser CDP access is limited to the separate test namespace link and no real user profile is used. Raw JSONL, stderr and kernel qdisc/network isolation evidence are saved in `OUT`.

Check `control.jsonl`, `shaped.jsonl`, `tc-before.log`, `tc-after.log`, `network-isolation.log`; a nonzero status means no successful benchmark. Do not publish logs from real calls. For a positive result repeat the same case at 900, 1200, and 1500 kbps (five repetitions each), then compare baseline and candidate. At 900 kbps the low layer's nominal 750 kbps leaves little transport overhead; failures are valid results.

### This revision's local evidence

Chromium 158 actual canvas/presentation probes: scroll and stress each requested 49 frames and observed 45 full-size presentation callbacks in a three-second sample. Receiver RTC counters in `--probe` are fixtures, **not** real decoded video or encoded throughput. A 900 kbps CDP HTTP trial transferred 337,500 bytes fully per target: untouched control 95,406 kbps, limited 871.78 kbps; after clearing the cap, the limited target measured 118,943 kbps. These are HTTP data, not WebRTC media throughput. The same server's official binary, even with explicit 127.0.0.1 node IP and loopback ports 7890–7892, failed before binding: `failed to get create network: route ip+net: netlinkrib: operation not permitted`. Linux namespace/qdisc privileges are not available in this cloud environment. Consequently the namespace script is syntax checked but has not been exercised here. No actual weak-network E2EE or recovery result is claimed yet.

### Hosted trial 1 and follow-up (head 070c926)

The first hosted namespace transfer measured 1,104 kbps at the requested 1,200 kbps cap; 450,000 HTTP bytes were transferred completely. The slow guest subsequently timed out before its mute button appeared. Its GET for the call page was present, but only two of the three guests reached `/api/token`, and its netem path transferred 4,891,410 bytes with 43 drops and a 50,636-byte backlog. The web process was still the unbundled Vite development server; the same benchmark origin had previously worked with all three peers in the clean run. This is consistent with a slow dependency transfer/hydration problem, not proof of its cause. The namespace script now builds and serves the production adapter with the isolated SFU URL, grants a bounded 90-second timeout for each shaped-join step, and records role, failing step, button/permission/readiness state, safe network resource counters and browser errors. An uncapped retry following a failed slow join is labelled **uncapped-join-diagnostic**, not same-call media recovery. If the peers joined but a first picture did not arrive, the benchmark attempts same-call recovery after clearing the cap; original failure still exits nonzero.

The high-entropy `stress` generator is not a realistic desktop screen: the hosted unshaped run requested 389 frames, encoded 11 full-size frames total and presented 8/9 full-size frames in the two viewers over the 24-second sample. This is an actual publisher-side failure and not a network or UI fixture failure. Preserve the stress result. Run `scroll` (pure text scroll) and `mixed` (the same scroll with a quarter-screen 320×180 synthetic texture refreshed at 5 fps) separately rather than replacing stress or lowering the concurrent-window threshold. The namespace runner defaults to all three workload names (`SHARE_WORKLOADS="scroll mixed stress"`), each with matched control, shaped and recovery measurements. A failed workload cannot be hidden by a successful one; the runner continues and returns nonzero. At 1200 kbps the scroll workload may not use enough bandwidth to prove separation, an explicitly inconclusive shaping result even if the clean scroll and recovery are smooth. Keep data files named per workload and distinguish actual adaptation from lack of encoder throughput.
