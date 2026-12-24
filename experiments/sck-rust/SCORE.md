# Offline real-device scorecard

A numeric evidence scorer for the native developer probe, not an experiment
runner. No app launch, connections, capture, media, room/track IDs, account
details or credentials. Only supplied observations are scored; Python cannot
independently verify the physical hardware, operator attestations or path.
Do not put room links, raw RTC dumps, private content or telemetry beyond
the allowlisted probe readouts in the evidence file.

```sh
cd experiments/sck-rust
python3 test_score.py --example > example.json  # explicitly illustrative, not a run
python3 score.py example.json
python3 -m unittest -v test_score.py
# Real test: create independently measured evidence in run.json, then:
python3 score.py run.json > result.json
```

Exit 0 = all five gates pass; 1 = a measured gate fails; 2 = insufficient
evidence (unknown). A known failure is not erased by an unknown in another
gate. Example data stay labeled illustrative even if all gates pass. A pass
does **not** establish physical display cadence, long-haul latency, hardware
encoding, Zoom superiority, battery life, or readiness to ship.

## Collect matching evidence

Use DEVELOPER.md and RECEIVER-QOE.md on a consenting physical test Mac and
the offline source fixture. Do not run the harness from this script. For the
motion comparison, use the same calibrated 1080p synthetic workload, normal
path, screen-only call, and fixed visible receiver. Warm up first, then take
approximately five-second source/sender/receiver readings for at least
60 seconds of common observation (13–25 adjacent intervals is practical).
Even if a test fails, retain its result. Do not cherry-pick peak frames.

The example generator is the exact JSON schema with synthetic numbers.
Replace those numbers using the following fields. Omit an unsupported
measurement rather than entering zero. Each `motion` row contains:

- `source`: actual intrinsic fixture `width`, `height`, `distinctFps` and
  `compositorFps` from the fixture's presentation calibration, `intervalMs`,
  `span` (common-clock start/end in ms), `motion`, `visibleThroughout`.
  This must be the same interval of motion, not a calibration from yesterday
  or a different spot in the trial. The source's current five-second
  readout uses genuine valid marker transitions and elapsed time; do not
  use merely the renderer's requested cadence or frame counter.
- `sender`: `span` and the exact previous/current `status generation=...`
  plus `timings generation=...` lines, as two strings `before` and `after`.
  The scorer reads only generation, active state, dimensions, complete,
  native, adapter-forwarded, replay attempt/forwarded and clock fields,
  and reuses the preceding status for the next interval. Do not substitute
  lifetime callback-span FPS for wall-interval counters. Counts from
  intermediate unready/idle callbacks are never treated as fresh delivered
  pictures. The sender rates are diagnostic; no claim about encode or
  network performance follows from synchronous handoff.
- `receiver`: `span`, `sameAttachment: true` only if the exact same remote
  tile and explicit marker calibration remained active, and `before` and
  `after` actual `aerogelReceiverQoe.sample()` return values. Use the previous
  ending sample again as the next starting sample. If a track/UI reset or
  reattachment occurs, do not pretend those are continuous rates.

All three `span` arrays must use the **same trial-relative clock**. The
sender's `clock_ms` and browser's presentation/RTC timestamp durations are
independent; comparing their raw absolute values does not align them.
On same-Mac tests a common locally measured clock can timestamp each
observation. Record its actual bound on alignment uncertainty as top-level
`clockUncertaintyMs` (at most 250ms), not a guessed offset. Check elapsed
time against each measurement's own duration; the score uses only their
common overlapping span and rejects gaps/overlap/reset. If no reliable
common clock is available, record unknown and don't manufacture matching
intervals. The existing fixture's `measures` array is numeric-only; its
five-second measurement can be read in its local developer console
following the fixture script:

```js
// Same trialEpochMs set once on the local common clock, not persisted/logged.
(() => {
const t = performance.now(), m = measures.filter(x => x.at >= t - 5000)
const elapsed = m.reduce((sum, x) => sum + x.elapsed, 0)
const rel = x => performance.timeOrigin + x - trialEpochMs
return m.length && elapsed > 0 ? {
  intervalMs: elapsed, width, height,
  span: [rel(m[0].at - m[0].elapsed), rel(m.at(-1).at)],
  distinctFps: 1000 * m.length / elapsed,
  compositorFps: 1000 * m.reduce((sum, x) => sum + x.frames, 0) / elapsed
} : null
})()
```

The user must separately confirm uninterrupted visibility and actual motion;
a single current visibility or play-state flag does not establish those
properties for a past interval. In the receiver console, the sample start
and completion timestamps bound the asynchronous stats read:

```js
(async () => {
const begin = Date.now() - trialEpochMs
const sample = await aerogelReceiverQoe.sample()
const end = Date.now() - trialEpochMs
// Keep only the numeric sample and observation bounds; no URL or room data.
return {sample, atMs: (begin + end) / 2, uncertaintyMs: (end - begin) / 2}
})()
```

Use consecutive measured sample times as receiver span endpoints. Timestamp
sender status reading request/completion similarly using the same common
clock; include collection latency and clock error in uncertainty. If manual
operation is too slow or the common-clock bounds are unknown, leave that
trial unqualified. The scorer does not orchestrate new hardware or network
tests. Five-second windows are appropriate to the current source fixture;
a 30-minute production claim would require a separate longer calibrated
trial and optical evidence.

## What the five gates mean

| Gate | Pass rule (lab proposal, not a production SLA) |
|---|---|
| Motion | ≥60s matched, contiguous source-qualified data; ≥95% CRC coverage each interval; no older markers/resets; actual 1920×1080 sender/receiver sample endpoint dimensions, and ≥55 decoded, compositor and distinct observed marker FPS in ≥95% of intervals. Endpoint geometry does not certify every intermediate frame was full-size. Poor source cadence, hidden viewer, missing counters, out-of-sync intervals or ambiguous observations are **unknown**, while qualified low receiver rate/geometry is **fail**. |
| Static | Initial A, exactly-one-change B, and a separate late-join B match the source's known stamps via current `videoSnapshotMarker`, with stable visible source and ≥5s observation. Explicit absent picture or a known wrong stamp fails; no valid marker means unknown. This checks decoded stills, not optical latency, proof of no transient stale replay, or color fidelity. |
| Safe stop | Two settled sender status/timing readings with inactive same generation, ≥2s apart and matching recorded duration, no new native/forwarded/replay counters after the acknowledged revoke barrier, plus explicit local revoke, room close, remote removal, no new unique remote marker after barrier and no teardown timeout. It is a bounded regression check, not a proof that an already-transmitted frame cannot arrive. |
| Loss | Only with independently verified real impaired path and positive measured network loss (not inferred from RTP count). Calibrated, matched source/receiver observations report ≥15 unique FPS and ≤20% reported freeze time during impairment, then the first observed full-rate 1080p recovery interval beginning ≤15s after independently observed restoration (any supplied subsequent recovery intervals must also pass). Unknown missing/reset RTC counts, missing alignment or no qualifying recovery observation; true recovery time may be earlier than the observation start. A modest smoke threshold, **not** a 60fps or high quality guarantee during loss. |
| Baseline | Candidate and independently measured baseline use identical non-sensitive rig/fixture/workload/route/encryption/profile labels, exact 1080p receiver dimensions, comparable source median within 2fps, ≥60s qualified samples and reported freeze duration. Candidate median distinct/decoded FPS at least 90% of baseline and at most +1 percentage point reported frozen fraction. This is a local nonregression gate, not a statistical significance/energy/quality/superiority claim. |

For static, supply `sourceChangedExactlyOnce`, and `a`, `b`, `late` each
with observed `sourceStamp`, `sourceStable`, `sourceVisible`, `waitedMs`,
`picturePresent`, and current receiver sample, never a cached callback
marker. For missing picture, explicitly record `picturePresent:false` after
the observation window rather than inventing a marker. The separate
wrong-key/rejected-final-B safety cases in DEVELOPER.md still need testing.

For `stop`, copy final settled status/timing readings into `before` and
`after` and record `observedMs` and each required boolean; observe the
receiver through the post-barrier window. `complete` callbacks may drain;
the safety check requires no new fresh/replay SDK submissions. Never count
packets that were already sent before the barrier as new capture. Record all
Boolean observations manually, do not infer remote removal from sender stop.

For `loss`, use separate aligned `during` and `recovery` arrays with the
same row format; record independently verified path, actual `measuredLossPct`
and `restoredAtMs` relative to that scenario's shared clock. The same-Mac
loopback-only harness cannot establish US/China or even a two-device WAN
result. If no consented, verified shaper/path exists leave loss unknown.
RTP `lostPackets` is a counter delta, not a measured network loss percentage.
Freeze duration is browser-reported and may include a boundary effect.

For `baseline`, add independently collected `motion` data and the same
non-sensitive `setup` labels as the current candidate. Missing baseline
is unknown. Neither this nor any other gate implies valid Zoom-comparison
data; use the separate paired benchmark protocol for that.
