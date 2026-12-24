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
