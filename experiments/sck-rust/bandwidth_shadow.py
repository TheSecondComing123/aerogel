#!/usr/bin/env python3
"""A deliberately non-actuating outer policy; never talks to WebRTC or a device.

Run: python3 bandwidth_shadow.py [--evidence PATH]
All estimates are observations of one publisher->SFU transport, not a
receiver's downlink. Simulation compares *suggestion stability*, not QoE.
"""
import argparse
from dataclasses import dataclass
from enum import IntEnum
import json
import math
from pathlib import Path
import random
import statistics
import unittest


class Tier(IntEnum):
    SURVIVE = 0  # suggestion: 15 fps ceiling, not a guaranteed decode rate
    MIDDLE = 1   # suggestion: 30 fps
    FAST = 2     # suggestion: 60 fps


# The reserve is for control/retransmissions/audio on top of measured other
# RTP payload. Accounting must be for the SAME publisher transport; uncertain
# load is missing evidence. Neither this reserve nor BWE guarantees audio QoE.
RESERVE_KBPS = 256
MARGIN = 0.85
DOWN = (0, 1300, 4200)
UP = (2100, 6000, math.inf)


@dataclass(frozen=True)
class Sample:
    at: float
    path: str | None
    bwe: float | None   # selected candidate available outgoing, kbps
    other: float | None # observed concurrent own RTP payload, kbps
    rtt: float | None   # milliseconds; no absolute trans-Pacific cutoff
    loss: float | None  # fresh matching remote-inbound RTP fraction, 0..1

    def budget(self):
        if not self.path or self.bwe is None or self.other is None:
            return None
        if not all(math.isfinite(v) for v in (self.bwe, self.other)):
            return None
        if self.bwe <= 0 or self.other < 0:
            return None
        return max(0, self.bwe * MARGIN - self.other - RESERVE_KBPS)


def immediate(budget, text=False):
    """Comparator: no hysteresis and no RTT/loss checks."""
    if budget < DOWN[Tier.MIDDLE]:
        return Tier.SURVIVE
    if budget < DOWN[Tier.FAST] or text:
        return Tier.MIDDLE
    return Tier.FAST


class Shadow:
    """Only recommends a local screen profile; no bitrate cap, probes,
    sender mutation, audio mutation, upscaling, or source changes.
    'Text' is explicit intent, not inferred from few callbacks.
    """
    def __init__(self, text=False):
        self.text = text
        self.max_tier = Tier.MIDDLE if text else Tier.FAST
        self.tier = self.max_tier
        self.path = None
        self.last_at = None
        self.base_rtt = None
        self.bad = self.good = 0

    def observe(self, s):
        if not math.isfinite(s.at):
            return self.tier
        # Do not count duplicate/out-of-order samples or let rapid replay
        # manufacture multiple consecutive observations.
        if self.last_at is not None and s.at - self.last_at < 1.5:
            return self.tier
        if s.path != self.path or self.last_at is None or s.at - self.last_at > 4:
            self.path = s.path
            self.base_rtt = None
            self.bad = self.good = 0
        self.last_at = s.at

        budget = s.budget()
        if budget is None:
            self.bad = self.good = 0
            return self.tier

        rtt_valid = s.rtt is not None and math.isfinite(s.rtt) and s.rtt > 0
        loss_valid = s.loss is not None and math.isfinite(s.loss) and 0 <= s.loss <= 1
        if rtt_valid:
            self.base_rtt = s.rtt if self.base_rtt is None else min(self.base_rtt, s.rtt)
        rising_queue = rtt_valid and s.rtt - self.base_rtt > max(60, 0.3 * self.base_rtt)
        # Random loss alone is not congestion and old absolute latency is not
        # the queue: the BWE budget is the primary actionable signal.
        pressure = rising_queue and loss_valid and s.loss >= 0.02
        too_low = budget < DOWN[self.tier]
        marginal = self.tier > Tier.SURVIVE and budget < UP[self.tier - 1]  # downshift boundary
        if too_low or (self.tier > Tier.SURVIVE and pressure and marginal):
            self.bad += 1
            self.good = 0
            if self.bad >= 2:
                # Direct downshift when severely constrained, otherwise one step.
                floor = immediate(budget, self.text)
                self.tier = Tier(max(Tier.SURVIVE, min(self.tier - 1, floor)))
                self.bad = 0
        elif (self.tier < self.max_tier and budget >= UP[self.tier]
              and rtt_valid and loss_valid and not rising_queue and s.loss < 0.02):
            self.bad = 0
            self.good += 1
            if self.good >= 3:
                self.tier = Tier(self.tier + 1)
                self.good = 0
        else:
            self.bad = self.good = 0
        return self.tier

    def profile(self):
        # The original requested preference stays unchanged during FAST.
        # Preserve text intent in all tiers; don't infer detail from bitrate.
        return {
            "fps_ceiling": (15, 30, 60)[self.tier],
            "degradation": "maintain-resolution" if self.text
                else ("maintain-framerate" if self.tier == Tier.FAST else "balanced"),
        }


class Tests(unittest.TestCase):
    def s(self, t, bwe, rtt=200, loss=0.0, path="A", other=0):
        return Sample(t, path, bwe, other, rtt, loss)

    def test_high_rtt_alone_is_not_congestion(self):
        p = Shadow()
        for t in range(0, 20, 2):
            self.assertEqual(p.observe(self.s(t, 9500, rtt=245, loss=0.03)), Tier.FAST)

    def test_sustained_drop_and_qualified_stepwise_recovery(self):
        p = Shadow()
        self.assertEqual(p.observe(self.s(0, 700)), Tier.FAST)
        self.assertEqual(p.observe(self.s(2, 700)), Tier.SURVIVE)
        for t in (4, 6):
            self.assertEqual(p.observe(self.s(t, 9500)), Tier.SURVIVE)
        self.assertEqual(p.observe(self.s(8, 9500)), Tier.MIDDLE)
        for t in (10, 12):
            self.assertEqual(p.observe(self.s(t, 9500)), Tier.MIDDLE)
        self.assertEqual(p.observe(self.s(14, 9500)), Tier.FAST)

    def test_no_recovery_on_missing_or_stale_evidence(self):
        p = Shadow()
        p.observe(self.s(0, 700)); p.observe(self.s(2, 700))
        for t in (4, 6, 8, 10):
            self.assertEqual(p.observe(self.s(t, 9500, loss=None)), Tier.SURVIVE)
        p.observe(self.s(12, 9500))
        self.assertEqual(p.observe(self.s(12, 9500)), Tier.SURVIVE)
        self.assertEqual(p.observe(self.s(11, 9500)), Tier.SURVIVE)
        self.assertEqual(p.observe(self.s(14, None)), Tier.SURVIVE)
        p.observe(self.s(16, 9500))
        p.observe(self.s(22, 9500))  # gap breaks consecutive evidence
        self.assertEqual(p.observe(self.s(24, 9500)), Tier.SURVIVE)
        self.assertEqual(p.observe(self.s(26, 9500)), Tier.MIDDLE)

    def test_route_epoch_reset(self):
        p = Shadow()
        p.observe(self.s(0, 700)); p.observe(self.s(2, 700))
        p.observe(self.s(4, 9500)); p.observe(self.s(6, 9500))
        self.assertEqual(p.observe(self.s(8, 9500, rtt=245, path="B")), Tier.SURVIVE)
        self.assertEqual(p.base_rtt, 245)
        self.assertEqual(p.observe(self.s(10, 9500, rtt=245, path="B")), Tier.SURVIVE)
        self.assertEqual(p.observe(self.s(12, 9500, rtt=245, path="B")), Tier.MIDDLE)

    def test_concurrent_payload_and_reserve_budget(self):
        p = Shadow()
        self.assertAlmostEqual(self.s(0, 3000, other=1700).budget(), 594)
        p.observe(self.s(0, 3000, other=1700))
        self.assertEqual(p.observe(self.s(2, 3000, other=1700)), Tier.SURVIVE)
        for t in (4, 6, 8):
            self.assertEqual(p.observe(self.s(t, 9500, other=None)), Tier.SURVIVE)

    def test_text_intent_never_selects_motion_or_lower_resolution_preference(self):
        p = Shadow(text=True)
        for t in range(0, 30, 2):
            p.observe(self.s(t, 9500 if t > 10 else 500))
            self.assertLessEqual(p.tier, Tier.MIDDLE)
            self.assertEqual(p.profile()["degradation"], "maintain-resolution")

    def test_queue_growth_with_loss_blocks_recovery(self):
        p = Shadow()
        p.observe(self.s(0, 700)); p.observe(self.s(2, 700))
        for t in range(4, 18, 2):
            self.assertEqual(p.observe(self.s(t, 9500, rtt=320, loss=.04)), Tier.SURVIVE)
        # Expanding the base RTT without a path change is deliberately not
        # counted as proof of a repaired queue.
        for t in (18, 20, 22):
            p.observe(self.s(t, 9500, rtt=200))
        self.assertEqual(p.tier, Tier.MIDDLE)

    def test_single_bad_sample_never_drops_profile(self):
        p = Shadow()
        for t, bwe in enumerate((9500, 500, 9500, 500, 9500)):
            self.assertEqual(p.observe(self.s(t*2, bwe)), Tier.FAST)

    def test_insufficient_headroom_is_not_recovered_by_random_optimism(self):
        p = Shadow()
        for t, bwe in enumerate((700, 700, 3100, 3100, 1500, 3100, 3100, 1500)):
            p.observe(self.s(t*2, bwe))
        self.assertEqual(p.tier, Tier.SURVIVE)

    def test_invalid_measurements_are_not_zero_or_recovery(self):
        p = Shadow()
        for t, bad in enumerate((math.nan, math.inf, 0, -4, None)):
            self.assertEqual(p.observe(self.s(t*2, bad)), Tier.FAST)


# Deterministic scenario traces are independent of the advice. A delayed noisy
# observation of available bandwidth is not a model of TCP/GCC/SFU/encoding.
def scenario(name, base_rtt, seed):
    rng = random.Random(seed)
    for t in range(0, 120, 2):
        delayed = max(0, t - 2)  # stat/report lag; RTT 100–250 ms plus interval
        if name == "step":
            throughput = 9000 if delayed < 20 or delayed >= 90 else 700 if delayed < 50 else 3200
        elif name == "jitter":
            throughput = 5250  # osc near 60/30 boundary
        elif name == "burst":
            throughput = 9000 if delayed not in (20, 48, 80, 82) else 650
        elif name == "audio-load":
            throughput = 5000
        else:
            raise ValueError(name)
        other = 1900 if name == "audio-load" and 30 <= delayed < 80 else 150
        congested = throughput < 1000
        rtt = base_rtt + (90 if congested else 0) + rng.uniform(0, 10)
        loss = rng.uniform(.02, .05) if congested else rng.uniform(0, .012)
        estimate = throughput * rng.uniform(.82, 1.18)
        if name == "burst" and t in (54, 56):
            estimate = None
        yield Sample(t, "P1", estimate, other, rtt, loss)


def changes(values):
    return sum(a != b for a, b in zip(values, values[1:]))


def longest(values, predicate):
    best = run = 0
    for v in values:
        run = run + 1 if predicate(v) else 0
        best = max(best, run)
    return best


def compare():
    print("ADVISORY TRACE COMPARISON (no media or network simulated)")
    print("name,rtt_ms,immediate_transitions,shadow_transitions,shadow_longest_tier_seconds,step_survive_delay,step_fast_recovery_delay")
    for name in ("step", "jitter", "burst", "audio-load"):
        for rtt in (100, 175, 250):
            rows = list(scenario(name, rtt, seed=1729))
            p = Shadow()
            shadow = [p.observe(s) for s in rows]
            plain = []
            for s in rows:
                plain.append(immediate(s.budget()) if s.budget() is not None else plain[-1])
            low = next((s.at - 20 for s, t in zip(rows, shadow) if s.at >= 20 and t == Tier.SURVIVE), "-") if name == "step" else "-"
            fast = next((s.at - 90 for s, t in zip(rows, shadow) if s.at >= 90 and t == Tier.FAST), "-") if name == "step" else "-"
            long = max(longest(shadow, lambda t: t == tier) for tier in Tier) * 2
            print(f"{name},{rtt},{changes(plain)},{changes(shadow)},{long},{low},{fast}")


def evidence(path):
    """Inspect *actual* old browser/SFU stats, but not replay as native.
    The logs lack selected pair IDs, and browser was 1440p15/multilayer.
    """
    def selected_view(row, i):
        try:
            pic = row["received"][i]["picture"]
            return pic[0] * pic[1] if pic and pic[0] and pic[1] else 0
        except (KeyError, IndexError, TypeError):
            return 0
    files = sorted(path.glob("r*-*/shaped-*.jsonl"))
    if not files:
        raise SystemExit("Evidence directory contains no shaped JSONL trials")
    print("\nHISTORICAL BROWSER SHAPER (observed publisher BWE and viewer picture; not native replay)")
    print("trial,valid_shaped_rows,median_publisher_bwe_kbps,fast_720pplus_slow_360porless_rows")
    for f in files:
        rows = [json.loads(l) for l in f.read_text().splitlines()]
        shaped = [r for r in rows if r.get("phase") == "shaped" and "sent" in r and "received" in r]
        usable = []
        for r in shaped:
            v = r["sent"].get("bwe", {}).get("availableOutgoingBitrate")
            if isinstance(v, (float, int)) and v > 0 and math.isfinite(v):
                usable.append((r, v / 1000))
        concurrent = sum(selected_view(r, 0) >= 1280*720 and 0 < selected_view(r, 1) <= 640*360 for r, _ in usable)
        bwe = round(statistics.median(v for _, v in usable)) if usable else "NA"
        print(f"{f.parent.name}/{f.stem},{len(usable)},{bwe},{concurrent}")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--evidence", type=Path)
    args = parser.parse_args()
    result = unittest.TextTestRunner(verbosity=1).run(unittest.defaultTestLoader.loadTestsFromTestCase(Tests))
    if not result.wasSuccessful():
        raise SystemExit(1)
    compare()
    if args.evidence:
        evidence(args.evidence)
