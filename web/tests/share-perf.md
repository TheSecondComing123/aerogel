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

### Hosted trial 2 and targeted follow-up

At head `bc9e118`, the actual production-hosted namespace test reached all three peers. Steady warm-up-excluded normal scroll encoded about 15 fps at full resolution and used just 142–151 kbps on the two clean controls (95–99 kbps for the 720p sender layer). Under genuine 1200 kbps / 60 ms / 1% netem, the full layer averaged 655 kbps and the fast receiver 650 kbps, while the slow receiver averaged 462 kbps. The fast and slow receivers actually presented 406 full-size and 227 720p frames respectively (including startup), but the bitrate-separation threshold was not met. Slow first decoded frame arrived after about 6 seconds and later playback stalled for several intervals; the full-size stream had periodic 1–2.6 Mbps bursts. After removing the cap, both viewers delivered 1440p for 18 consecutive qualifying windows starting around six seconds into recovery. This is evidence of layer choice and recovery in one tested condition, **not** a pass of the combined constrained-media gate and not a guarantee of smooth playback.

The extreme `stress` and `mixed` workloads also failed without the cap: mixed encoded 31 full-resolution frames over 19 seconds after warm-up (1.62 fps, 2736 kbps) and 15 720p frames (0.79 fps, 714 kbps); a capped mixed viewer did not receive a first picture, and full-size same-call recovery did not meet the gate. The clean stress measurement encoded only eight additional full-size frames during the same duration. These are observed codec/publisher bottlenecks with highly synthetic frames, not representative normal text scroll and not proof that the issue is the SFU or hardware.

The targeted next run keeps the original text workload with a fixed 450 kbps cap, and adds a **coherent** synthetic visual: a procedurally generated, spatially structured fixed texture animated by smooth pan/rotation on the lower half of the text canvas. Unlike fresh high-entropy pixels at each update, this gives a temporal encoder a predictable moving image; it may still prove too easy or too expensive, so the same strict gate applies. The separate case sets 500 kbps and zero imposed loss to avoid producing excessive keyframe bursts merely to drive bitrate. These configurations are fixed before testing, and the original gates do not change.

```sh
cd web
LIVEKIT_BIN=/path/to/livekit-server CHROME_BIN=/usr/bin/google-chrome \
 OUT=/tmp/aerogel-share-third SHARE_CASES='scroll:450:60:1 coherent:500:60:0' \
 CONTROL_SECONDS=24 SHAPED_SECONDS=36 RECOVERY_SECONDS=24 bash tests/share-netns.sh
```

`SHARE_CASES` entries are workload:cap_kbps:delay_ms:loss_percent. Each runs its own matched control, shaped and recovery measurements, and names its files with the full case. Previous `SHARE_WORKLOADS` and common cap options still work. Do not replace earlier `stress`/`mixed` evidence. The test reports actual concurrent resolution results even when the independent overall rate gate fails, but still exits nonzero for either gate failure. Compare all outcomes, not only the successful cap.

## Experimental progressive ladder: matched same-runner comparison

Run this only on the experimental candidate PR against the exact two-layer benchmark baseline `dd490388138f84d37736a3e7b6decd13af88e333`. It does not change the product, deploy, or publish anything. The script checks out that baseline in a temporary worktree, copies **only** harness files, installs the baseline's own pinned dependencies, and runs the two production apps sequentially on the same runner with fresh media namespaces. Use a fresh output directory and retain both variants, including failed runs.

```sh
LIVEKIT_BIN=/path/to/verified/livekit-server OUT=/tmp/aerogel-progressive-results \
 SHARE_CASES='scroll:450:60:1 coherent:500:60:0' CONTROL_SECONDS=24 \
 SHAPED_SECONDS=36 RECOVERY_SECONDS=24 bash web/tests/share-match.sh
```

Prerequisites: real Chrome, Node 24, pinned pnpm, iproute2, iptables, socat and passwordless sudo on an isolated Linux runner. `SHARE_CASES` is fixed before running. The netem seed is 1729 by default and probed on the disposable veth. If the kernel/tool cannot set and report it, the runner logs the reason and uses unseeded shaping; the summary rejects a mismatch between variants. Even with a common seed, packet ordering/content differs between profiles, so this is matched configured delay/loss/rate, not identical packet-loss realizations. `baseline/`, `progressive/`, `status.txt`, `revisions.txt` and `comparison.json` retain raw outcomes. An expected baseline first-picture or bitrate failure is a valid contrast, whereas missing setup/encoding evidence makes the comparison inconclusive. Candidate gates still determine its result; no success if it fails.

`SHARE_PROFILE=baseline` expects two exact encodings (1440p at 3 Mbps, 720p at 750 kbps), and `SHARE_PROFILE=progressive` expects three (1440p at 3 Mbps, 720p at 750 kbps, 360p at 200 kbps). Clean/recovery require both viewers at 1440p; shaped runs require simultaneous fast 1440p and slow 720p for baseline or exact 360p for candidate. The existing three-window advancing decode-and-presentation requirement and independent bitrate-separation thresholds remain unchanged. First decoded and first presented frame are independently observed: the inbound track's decoded counter is polled roughly every 100 ms, and the first `requestVideoFrameCallback` is recorded at the browser's wall-clock mapping. Neither is a physical monitor latency timestamp. Decode-observation time is an upper bound and can follow a presentation callback due to polling. The same 15-second deadline applies to both. The initial picture may be on a low layer and later switch, so first-frame dimensions are reported separately from sustained full/slow-layer gate dimensions.

The synthetic source has fixed 64-, 40- and 24-pixel text lines in both variants when frame evidence is enabled: `amber 4297 violet`, `const speed = 17; return frame + 42;`, `function inspect(value) { return value === 73; }`. Raw PNG copies are taken from the video's first callback at each observed resolution, plus the first callback **at or after** 2 and 5 seconds. Each JSON index records the actual callback time, dimensions and filename. Black first frames or missing files remain evidence; don't infer a readable line from a decoded frame count or an arbitrary pixel proxy. A reviewer can anonymize PNG names and judge whether each fixed line is legible; we do not claim exact first-readable-line timing or physical display output. Only the synthetic canvas is captured, never a user's screen. These new fixed text overlays are identical in both experimental variants; old tests without the overlay are historical rather than exact matched controls.

For a separate motion lab, set `SHARE_FPS=60 SHARE_PROFILE=progressive EXPECT_SIMULCAST=1 EXPECT_MAX_BITRATES=16000000,1500000,200000 EXPECT_MAX_FRAMERATES=60,30,15` with an app explicitly selecting the experimental motion profile. Overrides are top/mid/low order. The fixture scales its nominal animation phase by 15/fps, preserving scene speed per requested second (actual scheduling can still drift; inspect generated/decoded counters rather than asserting requested FPS). The matched 15-fps experiment never selects motion merely because the fixture requests another rate. This override is diagnostic, not a user-facing mode or a claim that 60 fps was delivered.

### Matched-control environment fix
The matched runner exports a recovery duration for shaped tests. Set `RECOVERY_SECONDS=0` explicitly on unshaped controls (which must not try to recover from a nonexistent cap). Keep the actual shaped and recovery windows unchanged. Future capture evidence saves the fixed top text strip at actual decoded pixel dimensions, not resized screenshots; timing and full-frame decoded/presented dimensions remain independently recorded. The original full PNG artifacts are retained.

## Experimental recovery diagnosis: SFU estimation A/B only

The progressive 360p startup experiment does not justify a client-side quality override. In the first experimental trace, the slow coherent viewer requested 2814×1808 adaptive dimensions, all three encrypted H.264 layers remained available, and the SFU considered the next spatial layer repeatedly. After removing the 500 kbps cap its send probes were not classified as congesting, yet estimated channel capacity stayed at 383,596 bps while the measured 720p layer required roughly 579–724 kbps. The browser's reported estimate rose slowly to only 348,514 bps near the 24-second boundary. The 360p picture kept advancing; full-size recovery did not occur in that interval. Scroll, with much smaller actual high-layer bitrate, switched to full-size around 16 seconds. The later repeat again recovered scroll and held coherent at 360p through 24 seconds. These are real measured outcomes, but the earlier run had a stale baseline SFU listener and should be repeated with verified fresh server ownership.

A deliberately isolated A/B tests the **official** LiveKit v1.14.1 `rtc.congestion_control.use_send_side_bwe` option (`false` by default) versus `true`. See the pinned [sample config](https://raw.githubusercontent.com/livekit/livekit/v1.14.1/config-sample.yaml) and [transport construction](https://raw.githubusercontent.com/livekit/livekit/v1.14.1/pkg/rtc/transport.go). Both paths keep congestion control enabled, normal adaptive-stream constraints, the existing stream allocator, E2EE, one selected screen, the same three-layer progressive app, and upstream pacer defaults. Do not manually request higher quality, forcibly assign capacity, disable congestion control, or change the production server config. The underlying implementations naturally use their own default pacing paths; we do not add an experimental pacer override.

```sh
LIVEKIT_BIN=/path/to/verified/livekit-server OUT=/tmp/aerogel-bwe-evidence \
 BWE_REPEATS=2 bash web/tests/share-bwe.sh
```

Run only from the progressive candidate on an isolated Linux test host. Fixed cases are scroll at 450 kbps/60 ms/1% loss and coherent at 500 kbps/60 ms/0% imposed loss; both get the same clean and shaped sample durations and **45-second** uncapped recovery window. Repetition one runs remote then sender BWE; repetition two reverses the order. `BWE_REPEATS=1` provides a faster exploratory run, not replication. No product flag is added. Fixture rate is 15 fps and frame evidence is off by default to avoid PNG copy overhead; `STARTUP_EVIDENCE=1` enables identical fixed-text overlays in both modes. That choice affects comparability to historical overlay tests, not this matched A/B. Each variant creates and reaps its own SFU, verifies listener ownership, and retains actual generated `livekit-config.yaml`, `bwe-mode.txt`, raw logs, qdisc/cleanup receipts and original gate exit statuses. `allocator.jsonl` extracts probe estimates, observed transitions and other allocator evidence. Setup comparison requires confirmed estimator-specific log messages and matching netem seed handling.

`bwe-comparison.json` retains first decoded/presented timestamps and sizes, original concurrent resolution and bitrate gates, per-viewer sampled decode/freeze/loss/NACK/PLI changes, final pictures, and first **observed advancing full-resolution** sample after cap removal, or `null` if none. It does not count a preview-size image as full recovery or infer missing freeze counters as zero. Timing of first full-size recovery is bounded by the actual sample interval, not a physical capture/display latency measurement. A run that cannot recover or cannot meet a gate remains a failed/inconclusive run; the wrapper continues both modes and emits a nonzero final status. Compare startup, capped delivery, freeze time, full-size recovery, and probe traffic together before considering a broader change. Repeat on macOS/native clients and a realistic link before applying any server policy outside the lab.
