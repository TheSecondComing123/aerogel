# RTT-aware packet repair: next falsifiable screen-share experiment

This is a local research proposal and offline sensitivity model, not a
measured native, encrypted, or cross-Pacific performance gain. Do not
change production defaults, disable GCM, enable repair on shared servers,
or configure a shaper on someone's active machine.

## Which bottleneck is actually evidenced?

The earlier JSONL files are raw hosted benchmark artifacts, not comparable
to a physical M5 source. I took first/last samples within the same phase and
same receiver RTP report, using its actual timestamp delta. These are
descriptive observations, not paired statistical estimates.

- PR #7 (run 51649216637, artifact 17792898817, two unconstrained 1080
  full-motion runs): generated source rate about 62.5/s; primary 1080
  encoder produced 11.9 and 14.4 fps, receiver decoded 12.0 and 14.3 fps.
  Receiver loss, NACK and PLI deltas were all zero in these intervals.
  Encoder was the three-instance OpenH264 simulcast adapter; quality
  limitation fields did not consistently flag CPU. The sender encoding
  ceiling, not observed packet losses, explains the low delivered cadence.
  This does not identify which software or hardware stage dominates on Mac.
- PR #3 progressive layer experiment (run 51643918241): first picture on
  the 450/500 kbps weak path improved from 15 s timeout to roughly 1 s
  in these observed trials; this is startup at a low representation, not
  sustained full-quality recovery. Its capacity cap was too low for the
  target media regardless of repair.
- Send-side BWE A/B (run 51643918547, artifact 17792642156):
  same 500 kbps, 60 ms configured delay, zero configured random loss
  coherent workload. In send-side repeat 2, source kept producing 15.1/s,
  but slow viewer decoded +1 in 36.28 s, lost +2451 packets, NACK +1640,
  PLI +12. The shaped interface reported 8186 dropped packets and
  2598 sent, with 40 queued at the final qdisc sample. A control mode
  decoded 6.55/s with +488 lost in repeat 2. No stable full-resolution
  recovery was established. The send-side repeat 2 viewer reported
  framesDropped +0, freezeCount +0 and totalFreezesDuration +0 despite
  presenting only one additional frame. Completed freeze counters alone
  miss an ongoing stall; they do not establish smoothness. Loss here
  includes queue overflow/congestion even though random loss was disabled.

Thus more parity at the 500 kbps bottleneck would be the wrong intervention.
A useful separate hypothesis is **random or short-correlated erasures with
adequate capacity but RTT longer than repair deadline**. This is not a
replacement for adaptive rate control or the hardware encode work.

## What the pinned code supports

The exact repo has vendored native LiveKit and libwebrtc. Relevant files:

- `vendor/livekit/src/room/options.rs`: native publish options include
  `FecProtection::DISABLED` (default), `adaptive()`, `fixed(level)` and
  `minimum(level)`. Low/Medium/High request 15/25/35% parity relative to
  media packets; actual overhead can increase due to whole repair packets
  per frame. FlexFEC is not emitted for simulcast senders, so compare only
  the single-layer, same 1080p60 H.264 motion profile. This is a protection
  request, not a successful negotiated packet.
- `vendor/livekit/src/room/participant/local_participant.rs::configure_sender`
  applies the explicit FEC mode before media flow. It warns and ignores
  FEC for multiple encodings; parameter failure is logged.
  `vendor/livekit/src/rtc_engine/rtc_session.rs` retains RTX and
  FlexFEC-03 capabilities in single-layer codec preferences. In the
  general simulcast case FlexFEC is deliberately excluded to avoid a
  documented upstream crash on some libwebrtc builds.
- The SFU is a separate transport hop. Pinned [LiveKit v1.14.1 config
  types](https://github.com/livekit/livekit/blob/v1.14.1/pkg/config/config.go)
  and [sample config](https://github.com/livekit/livekit/blob/v1.14.1/config-sample.yaml)
  independently gate upstream reception of FlexFEC and downstream
  transmission of FlexFEC, disabled by default. The latter also supports
  per-track adaptive/fixed/minimum policy, per-quality PLI throttles and an
  optional RTX retransmission budget. Do not tune these together.
- Native `RemoteTrackPublication::set_fec_protection` sends a track
  settings request, retained across resubscriptions, only after actual
  subscription. It's a no-op when the server's downstream support is off
  or FEC was not negotiated, per its implementation. Pinned browser
  `livekit-client` 2.26.3 contains protocol fields but no public
  `setFecProtection` API in its source. #7 Chromium capabilities
  advertised receive FlexFEC-03 but did not advertise it in send
  capabilities; capability is not negotiation or receive repair evidence.
  A native receiver can test downstream separately. Do not silently
  patch signaling or assume upstream FEC protects the subscriber hop.
- Native sender stats provide NACK/PLI/FIR, retransmission and keyframe
  counts, but no primary-outbound FEC packet count. A distinct actual
  FlexFEC-03 outbound row with nonzero packets/bytes, if observable, is
  evidence of repair traffic leaving this sender. Missing row is
  unknown, not proof of no FEC. Vendor numeric stats default-fill
  unsupported/absent fields, so a reported zero alone is not proof.
  The opt-in receiver probe now allows observed repair and feedback
  counts, keyframes and jitter target. Receiving parity is not evidence
  recovered media was decoded or presented.
- No public native keyframe request/forced-GOP API was found in the
  pinned libwebrtc sender/receiver or LiveKit track APIs. Existing
  NACK/RTX/PLI/FIR are negotiated RTCP behavior. Do not manufacture
  keyframes by republishing or restarting the picker/session. A separate
  opt-in SFU PLI-throttle experiment is possible if metrics show requests
  suppressed or long dependency recovery after RTT/queue confounds.

Protocol basis: [RFC 4588](https://www.rfc-editor.org/rfc/rfc4588.html)
describes timely retransmission and the loss detection/RTT constraints;
[RFC 8627](https://www.rfc-editor.org/rfc/rfc8627.html) specifies FlexFEC
with parity masks and the limits of repairing multiple erasures;
[RFC 8854](https://www.rfc-editor.org/rfc/rfc8854.html) discusses WebRTC
FEC tradeoffs, congestion overhead and use when conditions warrant it.
FEC applies to RTP packet data, but encryption correctness must be
validated in the actual negotiated GCM path; do not infer it from specs.

## Offline sensitivity model (not a WebRTC implementation)

Run with standard Python and no network access:

```sh
cd experiments/sck-rust
python -m unittest -v repair_model_test.py
python repair_model.py --seeds 3
```

The test assumes 60 fps and 8 Mbps encoded payload, 1200-byte RTP-like
payload, modeled header overhead, one keyframe per 120 frames at six times
the delta-frame size, single-hop FIFO capacity and 100 ms queue limit.
An independent XOR parity packet protects each interleaved group in a
frame; one erasure per group can be recovered. The real codec/FEC masks
and scheduler are not simulated. Loss is deterministic per logical packet
and blackout times use the same wall-clock trace across policies.
One idealized RTX attempt is permitted only if it could meet a 120 ms
receive slack deadline without extra queue. Reverse feedback cannot be
lost in this model. It deliberately omits congestion control, codec
quality, churn, jitter and SFU/decoder behavior. The strict-chain metric
is a separate pessimistic dependency model, not observed decoded FPS or
a forecast; only complete packet availability is directly simulated.

Illustrative medians over seeds 1729–1731 (10 s nominal sources):

| Condition | FEC ratio | Payload Mb/s | Offered Mb/s | Complete fps model | Queue drops model |
|---|---:|---:|---:|---:|---:|
| 14 Mb/s, 1% iid, RTT 220 ms | off | 8.00 | 8.28 | 53.0 | 0 |
| same, equal media | 15% | 8.00 | 10.14 | 59.9 | 0 |
| same, equal offered wire budget | 15% | 6.785 | 8.28 | 59.8 | 0 |
| 14 Mb/s, 1% iid, RTT 40 ms | off | 8.00 | 8.28 | 60.0 | 0 |
| same, equal media | 15% | 8.00 | 10.14 | 60.0 | 0 |
| 8.8 Mb/s, no random loss, RTT 220 ms | off | 8.00 | 8.28 | 60.0 | 0 |
| same, equal media | 15% | 8.00 | 10.14 | 59.6 | 1259 |
| 14 Mb/s, 1% iid + 3 blackouts of 50 ms | off | 8.00 | 8.28 | 52.6 | 0 |
| same, equal media | 15% | 8.00 | 10.14 | 59.4 | 0 |

The last blackout cases retain a modeled 50 ms max complete-frame gap even
with parity. Whole-frame rounded parity and headers make the modeled 15%
request increase offered wire bitrate by ~22.5%; 25/35% increase it to
~10.78/11.42 Mb/s, respectively. The equal-wire model reduces media
payload, which may reduce perceptual quality; it is not a claim that
quality holds at the lower bitrate. The reported wire metric counts
accepted bytes including any tail after the final capture, divided by
capture-window duration, and is not a physical throughput reading.

The model is useful for selecting a trial, not a predicted 59.9fps system.
Prioritize low/adaptive protection on high-RTT links with headroom; avoid
raising protection on congestion-only paths and do not lower default
bitrate until quality is measured.

## Opt-in real sender A/B, next engineering run

Use the immutable `--fec=disabled|adaptive|fixed-low|fixed-medium|fixed-high|minimum-low`
selector with the explicit harness, one separate process per trial. Default
remains disabled. Encoder preference, resolution, source and nominal
8 Mbps media cap must be held equal within each arm. The CLI selection is
not a total wire cap; measure actual packet overhead.

In an isolated copy of stock local `dev/livekit.yaml`, add these keys
under the existing `rtc:` block, leaving loopback bindings and credentials
as in DEVELOPER.md:

```yaml
rtc:
  # Keep the existing rtc fields, adding this nested block.
  flexfec:
    upstream_enabled: true
    downstream_enabled: false
```

Run both disabled and enabled arms with this identical isolated server
config, on fresh local-only lab rooms; do not alter stock/default config.
No production credentials, ports or external network. Publisher-only
FEC with an unmodified encrypted browser subscriber is the initial
experiment. Later use an independently authorized native receiver with
server downstream enabled and its explicit subscription protection request
for the opposite leg, distinctly from this experiment.

Before comparing:
1. Validate source fixture actually advances >=55 unique markers/s;
   1080p target, 60 fps Motion, identical explicitly selected nonsensitive
   synthetic source. Prove actual sender codec and encoder implementation
   and enough captured/encoded/presented cadence in a clean control.
   GCM publication metadata, actual correct-key decode, and wrong-key
   no selected pixels are mandatory. Fail closed on picker/revocation.
2. Pin identical SFU build, actual profile, bitrate cap, ICE path and
   device power/display settings. Record source/adapter/encoder counters,
   SDK accepted frames, real receipt/presentation and signal timings.
   Ensure FEC stream or equivalent independently verifiable SFU repairs
   on this hop; absent evidence is an inconclusive capability result,
   even if request was accepted. Don't count FEC/RTX rows as media FPS.
3. Shape **only one leg** in an isolated explicitly authorized host/VM:
   publisher to SFU, measured 14 Mb/s bottleneck including media/repair,
   RTT 220 ms actual feedback path, deterministic 1% isolated erasures;
   same 50 ms outages at matched times. Use clean no-loss and short RTT
   40 ms controls. Run disabled, adaptive, fixed-low; consider fixed-
   medium only if measured repairs exist and low is insufficient. Then
   repeat with 8.8–9 Mb/s as capacity-congestion negative control.
   Compare three matched seeds per mode; never enable shaping on a
   user's ordinary network connection.
4. Keep receiver-to-SFU clean for publisher-only experiment. Use a
   receiver-only shaper case as negative control: upstream FEC cannot
   directly repair a packet erased after the SFU. SFU controls may
   affect it indirectly; don't attribute improvement without isolating.
5. Receiver measurements: complete interval of fresh calibrated optical
   source marker advancements, decoded/presented frames and report
   epochs, time to renewed source advancement after each impairment
   ends, max observed gap (including ongoing final stall), repair/RTX
   packets and bytes, packet loss, NACK/PLI/FIR, keyframes, jitter buffer
   actual and target. Record actual bitrate including auxiliary traffic,
   energy and static replay correctness. Never treat freezeCount or
   framesDropped alone as sufficient. No sensitive raw stats.
6. Acceptance candidate: demonstrate materially smaller median and
   worst-case optical gap/recovery in high-RTT lossy condition at
   comparable fresh source/encoder/quality, without harming clean-link
   cadence, energy, congestion negative control or encryption/teardown.
   Report all arms and mixed outcomes; if no actual negotiated repair,
   call inconclusive, not failed FEC algorithm. A second physical
   private-network and native receiver test is required for intercontinental
   performance, not the local loopback harness.

No real capture, transport, shaper or publication was run by this model.
