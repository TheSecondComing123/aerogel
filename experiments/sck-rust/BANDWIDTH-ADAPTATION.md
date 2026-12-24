# Long-haul screen share: slow supervisory adaptation, not a second congestion controller

Status: **shadow experiment only**, based on combined prototype 6a2bde8.
No native/GPUI invocation, SDK parameter write, device capture, network
shaping, or deployment is in this change.

## Evidence and strongest constraint

Earlier sender/remote BWE A/B (298179f archived run 51643918547) was
inconclusive for full recovery: one send-side run recovered motion in ~19 s but
the other froze; the remote estimator cases also failed the full recovery
criterion. Keep its default until a measured reproducible winner exists.

The same archive reveals why a sender-only controller is insufficient. For
eight receiver-shaped 450–500 kbps trials (37 shaped samples each), **median
publisher available-outgoing estimates were 5.48–6.06 Mbps**, while 293/296
qualifying samples had the fast guest at >=720p and slow guest at <=360p.
This is historical multi-layer **browser** media, not proof of present native
performance. The publisher->SFU link cannot observe the SFU->guest downlink
through publisher BWE alone. Do not lower everyone to the slowest receiver
by reacting globally to that guest's RTT. With encrypted media the SFU
cannot transcode one publication into a cheaper representation. Native
progressive layering/receiver selection remains a separate experiment,
with encoder cost and readability gates; earlier browser simulcast's CPU
performance was not 1080p60.

The pinned SDK already has sender congestion estimation and receiver/SFU
allocation. Its rtp_parameters.rs has a sender degradation preference and
max encoding caps, but priority maps to network_priority; native/rtp_parameters.rs
hardcodes DEFAULT_BITRATE_PRIORITY and leaves minimum bitrate unset. Merely
setting that field does **not** establish audio allocator priority. Moreover
LocalVideoTrack::apply_publishing_layers reads/modifies/writes sender
parameters for dynacast (including after renegotiation). A second competing
writer risks stale parameters, lost active flags or sender settings.
Do not continuously call set_parameters, force a bitrate floor, disable FEC,
change the selected source, or override SDK probing.

## Shadow policy proposed for measurement, not deployment

One slow observer on the publisher side, every ~2 s, bound to the same room,
lease, primary stream and selected publisher candidate pair. The outer policy
does **not** predict a reliable bitrate or tell GCC its target; it emits
suggestions for reversible screen quality/cadence experiments.

| Tier | Motion intent | Explicit text intent |
|---|---|---|
| Fast | 60 fps ceiling, existing MaintainFramerate | unavailable |
| Middle | 30 fps ceiling, Balanced | 30 fps ceiling, MaintainResolution |
| Survive | 15 fps ceiling, Balanced | 15 fps ceiling, MaintainResolution |

No resolution increase, bitrate ceiling/minimum adjustment, new source
or frame scheduler. Under severe impairment text mode may be slower, but
should not deliberately substitute low-resolution content for explicit clarity.
Existing static replay remains independent: absence of callbacks is not
evidence of static text.

Candidate budget (heuristic, not an allocation):
max(0, .85 * available_outgoing_kbps - observed_other_same_transport_kbps - 256).
Reserve 256 kbps for audio/control/retransmission variance **on top of
observed other RTP payload**; illustrative, neither an audio assignment nor
a QoE guarantee. Unknown competing load or BWE is unknown, not zero. Budget
below 4200 kbps suggests stepping down from Fast, below 1300 from Middle.
Two fresh observations to lower; three fresh qualified observations above
2100/6000 for one-step recovery. RTT growth > max(60 ms, 30% of observed path
minimum), together with >=2% loss, can strengthen marginal downward evidence.
A stable 100–250 ms baseline is not congestion; packet loss by itself is
not proof of egress congestion. Missing or stale evidence cannot trigger
upgrades. Path change/gap resets evidence; controller retains last suggestion.
Recovery is 6 s per tier of qualified measurements, not a promise that
estimator/receiver recovers. Near a threshold it prefers less oscillation.
An application-limited GCC estimate can still prevent recovery; investigate
that on hardware before implementing even fps/degradation changes. Do not
supply known shaper capacity as a runtime measurement or force active probes
when audio is at risk.

The typed SDK stats dictionaries default-fill omitted fields. Before hooking
even shadow calculations to the native probe:

- Correlate primary local outbound RTP stream.transport_id to the transport's
  selected_candidate_pair_id, and only to that CandidatePair. Require
  succeeded/valid selected pair and positive finite available outgoing.
- Match fresh remote-inbound local_id to the primary outbound ID; derive
  loss from valid interval counters or a newly reported fraction (never
  interpret default-filled zero as proof of no loss). Use matching RTT
  measurements or the selected pair current_round_trip_time; no wrong-hop mixing.
- Count other outbound payload rates on that same transport once, subtract
  monotonic counter deltas by matching stream identity/timestamp; reject
  stale/reset/ambiguous rows and accounting gaps. Do not double count RTX
  stats with retransmissions included in primary counters.
- Source/encoder pressure is separate (CPU quality reason, encode time,
  frames handed off vs encoded); don't mislabel CPU as bandwidth limitation.
  Keep selected pair/stream identity private continuity state, not logs.
- The no-mic/no-camera encrypted loopback harness cannot measure production
  competing traffic or audio interference; candidate pair/RTCP stats might
  be unavailable in per-track reports. If needed add isolated read-only
  aggregate telemetry, never expose raw transport/participant data.

## Reproducible experiment

Run python3 experiments/sck-rust/bandwidth_shadow.py, optionally adding
--evidence /path/to/aerogel-bwe-evidence to summarize prior browser JSONL.

10 portable unit tests pass. Twelve **advisory trace** comparisons use
100/175/250 ms base RTT, 2-second observations with 2-second report lag,
seeded noise and four capacity/load patterns. Traces independent of
suggestions: no TCP/GCC, encoder, frame delivery, SFU or audio is simulated.
The measured effect is suggestion timing and oscillation, not video quality,
bandwidth, freezes, or network performance.

| Scenario (all three RTT baselines) | Immediate tier switches | Hysteretic switches |
|---|---:|---:|
| Sustained 9 Mbps -> 700 kbps -> 3.2 -> 9 Mbps (capacity trace) | 3 | 3 |
| Jitter near Fast/Middle cutoff | 30 | 1 |
| Short dips + missing samples | 6 | 3 |
| Simulated 1.9 Mbps competing sender payload | 14 | 1 |

Sustained drop triggers Survive 4 s after scripted capacity drop (including
report lag); full Fast recommendation returns 6 s after scripted high capacity
resumes (already recovered to Middle previously). One bad interval does not
lower the tier. The controller leaves in-between budget scenarios at Middle;
this is deliberately conservative, not evidence of a quality win.

## Experiment after actual native capture proof

1. Native 1080p60 Motion and explicit text workloads with default WebRTC
   policy, fresh rooms, calibrated source, separate encrypted sender and
   receiver, same host/codec/priorities. Compare publisher-shaped uplink
   separately from SFU->receiver bottleneck. For 100/175/250 ms actual RTT,
   set one-way delays appropriately and measure realized rates/RTT/loss;
   use a separately consented private test-network/shaper setup.
2. Three or more repeats of baseline with (a) stable 8 Mbps, (b) stepped
   8->1.5->0.5->4->8 Mbps, (c) 1–3% random loss plus sustained/bursty failures,
   (d) competing synthetic audio/camera in a separate consented fixture.
   Record actual codec, unique presented frames, glass latency/first-frame,
   blank/freeze duration, text readability, audio non-silent concealment,
   playout gaps and recovery. Separate app-limited estimate from actual
   available link bandwidth.
3. Run policy read-only first against those samples. Only then trial a
   separately gated, serialized ownership path for SDK max_framerate and
   degradation updates, preserving SDK layer/active flags, parameter
   version, caps and recovery. Abort/revert on failed transition, repeated
   parameter changes, worse p95 latency/freezes or audio. Never claim
   speedup merely because an advisory tier changed. If trials fail, retain
   normal WebRTC GCC.

The library and normal app paths are unchanged by this commit.
