# Receiver QoE (optional lab diagnostics)

The native developer harness currently requires a local guest web app. This
probe measures **the actual attached remote screen-share video tile**, not
a camera, the sender's source, or the local preview. It is disabled in a normal
call and compiled behind the web development-mode check. Even development mode
requires a loopback hostname and an explicit query switch. Do not use it with
a real call, sensitive content, or a remotely accessible dev server.

## Run

Follow DEVELOPER.md for the isolated same-Mac room and the offline synthetic
fixture; no production credentials, remote device or account. Keep the viewer
tab visible throughout the test. The usual lab viewer link has a room and key
fragment; add `?receiver-qoe=1` **before** the `#` key fragment, in the local
private browser only. For example the template (not actual credentials) is
`http://127.0.0.1:5173/r/ROOM?receiver-qoe=1#KEY`. Do not print or copy the
actual link into a report.

Once the remote share tile exists, open that browser's developer console.
`window.aerogelReceiverQoe` exists only while the tile is attached.
No pixels are sampled until separately enabling the marker sampler.

```js
await aerogelReceiverQoe.sample() // baseline (no rates yet)
```

Wait 60–120 seconds of visible motion; run the same command again. Each
`sample()` compares against the preceding sample of that exact video attachment.
The returned object is the only output and is not saved or transmitted. If
requestVideoFrameCallback is unavailable, presentation rates are unknown.
A stale or ambiguous inbound RTP report or reset is unknown, not zero.

- **rtp.decodedFps**: decoded video frame deltas / RTC report elapsed time.
  `receivedFps`, dropped, lost packets, freeze count/duration, bitrate, codec,
  dimensions, jitter, and decode/jitter buffer average per frame are separate
  fields, when available. This does not prove the display updated.
- **presentation.compositorFps**: browser-reported cumulative presented frames
  over elapsed receiver wall-clock time. `callbackFps` counts actual callbacks;
  more compositor frames than callbacks means observations were missed.
- **observedMarkerFps** requires the existing 30-bar CRC fixture. Only valid,
  forward modular timestamp transitions count; repeats, old/reordered markers,
  CRC failures and skipped observations do not. This is a lower-bound observation
  of distinct source changes, not sender throughput or physical display FPS.
- Only claim a qualified 1080p60 run with calibrated sender **and** receiver,
  1920×1080 actual frame size, sustained ≥55 decoded/compositor/observed-marker
  fps and high marker coverage; insufficient source cadence or hidden viewer is
  not a transport failure. A physical optical comparison still matters for
  actual display cadence and latency. Jitter/decoding data are not glass-to-glass latency.

## Explicit synthetic marker calibration

Use only the synthetic fixture, **never** calibrate on a sensitive screen.
Choose the centers of the first and last bar and their shared vertical midpoint.
Coordinates are normalized to the intrinsic decoded video rectangle (not CSS
box or its letterbox). For a perfectly aligned, full-frame 1920×1080 fixture
with zero borders, the bars have width 36, first x center 34, last x center
1078, and y center 45:

```js
aerogelReceiverQoe.setMarker(34/1920, 1078/1920, 45/1080)
await aerogelReceiverQoe.sample() // new baseline
```

For a full-frame 2560×1440 fixture use divisors 2560 and 1440. For a window,
retina/letterbox/OS chrome or non-aligned capture, choose the actual bar
coordinates in the intrinsic video image instead. If coverage is poor or
the CRC fails, adjust manually; do not scan the image. Marker-enabled callback
sampling reads only the calibrated strip as 30 grayscale-ish red-channel
levels, immediately clears its 30×1 scratch canvas, and retains only numeric
timestamp/counter state. It cannot certify that the selected content really
is the fixture; the lab user must ensure that explicitly. Stop this mode before
changing the shared source:

```js
aerogelReceiverQoe.clearMarker()
```

Calibration resets upon new video media-track identity or detached screen tile.
Never rely on that as a substitute for deliberately keeping the test fixture
selected. `reset()` resets counters without changing calibration. The report
indicates if the tab was hidden at any point during the interval.

## Static A/B and late-join

Record source fixture's displayed stamp A (not a screen recording), then run
`sample()` after manual calibration. Its `videoSnapshotMarker` is the CRC
from a single **current decoded-video snapshot**, independent of callback
cadence. It should match source A. Change A→B once, wait several seconds,
then sample; expected current marker is B with no further changed source
frames. Compare to the fixture's actual last presented source stamp. A
snapshot is not proof of when a physical display changed. A missing/invalid
marker is unknown; never infer success from a stale `lastCallbackMarker`.
For late join, open a new isolated guest tab with the same lab opt-in, join
and calibrate while source B remains unchanged. Compare the current decoded
marker to B. Record no picture or A as a separate static failure, not failed
motion FPS. Stop and quit harness normally.

## Verification without physical capture

```sh
cd web
node --test src/lib/receiver-qoe.test.ts
CHROME=/path/to/chromium node tests/receiver-qoe.browser.ts
# If the local peer socket cannot run in a sandbox, rendering-only diagnostic:
CHROME=/path/to/chromium node tests/receiver-qoe.browser.ts --direct
```

The browser test uses synthetic canvas pixels. Peer mode attempts two in-page
peer connections with no ICE servers; direct mode tests actual browser
video presentation and marker recognition without RTC. Neither runs Apple
ScreenCaptureKit, LiveKit publication nor a real Mac call.


## Packet repair fields

The optional inbound sample now includes deltas for received packets,
NACK/PLI/FIR feedback, keyframes, retransmitted packets/bytes, FEC
packets/bytes received and FEC packets discarded; jitter-buffer target
milliseconds per emitted frame are also reported if available. These
fields are scoped to the exact inbound media report. A missing or reset
field is unknown, not zero. Positive FEC traffic is not proof a missing
packet was recovered or the frame presented. The current browser need not
negotiate FEC. See REPAIR-EXPERIMENT.md for the separate publisher/SFU
experiment and capacity/RTT confounds. For a video frozen until the test
ends, freeze counters may never record the complete freeze; calibrated
marker advancement and observation intervals must capture that case.
