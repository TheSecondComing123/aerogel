#!/usr/bin/env python3
"""Offline *illustrative* one-hop packet/deadline model, not WebRTC emulator.

No sockets, encoded media, WebRTC, SFU, tracing user data or capture. This
tests a hypothesis about RTT-limited RTX, parity repair, and capacity.
A constant 60-frame/s, 8-Mbps 1080p-representative payload is assumed,
with a six-times larger keyframe every two seconds. The model never
claims actual encoder throughput, transport or perceptual quality.
"""
import argparse
from dataclasses import dataclass
import heapq
import json
import math
import statistics
from typing import NamedTuple

FPS = 60
GOP = 120
KEY_FACTOR = 6
PAYLOAD = 1200
MEDIA_HEADERS = 40
REPAIR_HEADERS = 60
BASE_MEDIA_BPS = 8_000_000
PERIOD_MS = 1000 / FPS
MASK64 = (1 << 64) - 1


@dataclass(frozen=True)
class Scenario:
    name: str
    capacity_bps: int
    rtt_ms: float
    iid_loss: float = 0
    bursts: tuple[tuple[float, float], ...] = ()
    duration_s: int = 10
    slack_ms: float = 120
    queue_ms: float = 100
    nack_wait_ms: float = 8


# Time-based outages are identical across policies. Isolated packet erasures
# use stable logical packet identities, not mutable PRNG call order.
def random01(seed, frame, kind, packet):
    x = (seed ^ (frame * 0x9e3779b97f4a7c15) ^
         ((kind + 1) * 0xbf58476d1ce4e5b9) ^
         ((packet + 1) * 0x94d049bb133111eb)) & MASK64
    x = ((x ^ (x >> 30)) * 0xbf58476d1ce4e5b9) & MASK64
    x = ((x ^ (x >> 27)) * 0x94d049bb133111eb) & MASK64
    x ^= x >> 31
    return x / (1 << 64)


def sizes(media_bps, frame):
    # GOP-normalized: total intended payload bitrate stays fixed across keyframes.
    weight = KEY_FACTOR if frame % GOP == 0 else 1
    size = round(media_bps / 8 / FPS * weight * GOP / (GOP + KEY_FACTOR - 1))
    chunks, remainder = divmod(size, PAYLOAD)
    return [PAYLOAD] * chunks + ([remainder] if remainder else [])


def repair_groups(packet_count, ratio):
    """Partition one frame into interleaved XOR groups, one repair each.
    A received parity can repair only one missing original in its group.
    Real FlexFEC selects masks dynamically; this is not that implementation.
    """
    count = min(packet_count, math.ceil(packet_count * ratio))
    return [list(range(i, packet_count, count)) for i in range(count)]


def offered_wire_bps(media_bps, ratio):
    total = 0
    for i in range(GOP):
        packets = sizes(media_bps, i)
        total += sum(n + MEDIA_HEADERS for n in packets)
        total += sum(max(packets[j] for j in group) + REPAIR_HEADERS
                     for group in repair_groups(len(packets), ratio))
    return total * 8 * FPS / GOP


def equal_wire_media(base_media_bps, ratio):
    target = offered_wire_bps(base_media_bps, 0)
    lo, hi = 1, base_media_bps
    # Packetization has jumps. Conservative bisection plus final verification.
    while lo < hi:
        mid = (lo + hi + 1) // 2
        if offered_wire_bps(mid, ratio) <= target:
            lo = mid
        else:
            hi = mid - 1
    assert offered_wire_bps(lo, ratio) <= target
    return lo


class Arrival(NamedTuple):
    time: float
    finish: float


class Link:
    def __init__(self, scenario, seed):
        self.s = scenario
        self.seed = seed
        self.next_free = 0.0
        self.queue_drops = 0
        self.network_drops = 0
        self.wire = [0, 0, 0]  # media, parity, retransmission bytes actually queued/transmitted
        self.sent = [0, 0, 0]

    def send(self, ready, size, frame, kind, packet):
        start = max(ready, self.next_free)
        if start - ready > self.s.queue_ms:
            self.queue_drops += 1
            return Arrival(math.inf, ready)
        finish = start + 8000 * size / self.s.capacity_bps
        self.next_free = finish
        self.wire[kind] += size
        self.sent[kind] += 1
        starts_in_outage = any(a <= start < b for a, b in self.s.bursts)
        if starts_in_outage or random01(self.seed, frame, kind, packet) < self.s.iid_loss:
            self.network_drops += 1
            return Arrival(math.inf, finish)
        return Arrival(finish + self.s.rtt_ms / 2, finish)


class Frame:
    def __init__(self, index, capture, packets, groups, deadline):
        self.index = index
        self.capture = capture
        self.packets = packets
        self.groups = groups
        self.deadline = deadline
        self.arrivals = [math.inf] * len(packets)
        self.parity = [math.inf] * len(groups)

    def received(self, cutoff):
        """Return available source packet indices and count repaired by parity."""
        have = {i for i, at in enumerate(self.arrivals) if at <= cutoff}
        repaired = 0
        for group, repair_at in zip(self.groups, self.parity):
            if repair_at <= cutoff:
                missing = [i for i in group if i not in have]
                if len(missing) == 1:
                    have.add(missing[0])
                    repaired += 1
        return have, repaired


def longest_stall(success):
    longest = run = 0
    for ok in success:
        run = 0 if ok else run + 1
        longest = max(longest, run)
    return longest * PERIOD_MS


def simulate(scenario, ratio, seed=1729, media_bps=BASE_MEDIA_BPS):
    """One constrained leg only, with a modeled receiving repair deadline.
    RTX is one idealized feedback attempt per missing packet, only scheduled
    when a no-queue resend could still meet deadline. No RTCP loss, pacing,
    congestion controller, jitter, packet reordering, SFU, or decode model.
    Parity/missing packet checks use arrival cutoff, never future knowledge.
    """
    link = Link(scenario, seed)
    total = scenario.duration_s * FPS
    events = [(i * PERIOD_MS, 0, i) for i in range(total)]
    heapq.heapify(events)
    frames = {}
    while events:
        ready, kind, i = heapq.heappop(events)
        if kind == 0:
            packets = sizes(media_bps, i)
            groups = repair_groups(len(packets), ratio)
            f = Frame(i, ready, packets, groups, ready + scenario.rtt_ms / 2 + scenario.slack_ms)
            frames[i] = f
            last_finish = ready
            for j, n in enumerate(packets):
                arrival = link.send(ready, n + MEDIA_HEADERS, i, 0, j)
                f.arrivals[j] = arrival.time
                last_finish = max(last_finish, arrival.finish)
            # Frame's fresh media queue first; parity follows, never a second source.
            for j, group in enumerate(groups):
                n = max(packets[k] for k in group) + REPAIR_HEADERS
                f.parity[j] = link.send(ready, n, i, 1, j).time
            # Detect missing media after expected final original arrival, with
            # modeled small grace. Feedback arrives at the sender after one RTT.
            nack_ready = last_finish + scenario.rtt_ms + scenario.nack_wait_ms
            heapq.heappush(events, (nack_ready, 1, i))
        else:
            f = frames[i]
            observed = ready - scenario.rtt_ms / 2
            have, _ = f.received(observed)
            for j, n in enumerate(f.packets):
                if j in have:
                    continue
                # Optimistic RTX: no lost feedback, suppress obviously late repairs.
                if ready + (n + MEDIA_HEADERS) * 8000 / scenario.capacity_bps + scenario.rtt_ms / 2 > f.deadline:
                    continue
                arrival = link.send(ready, n + MEDIA_HEADERS, i, 2, j)
                f.arrivals[j] = min(f.arrivals[j], arrival.time)
    complete = []
    chain = []
    linked = False
    parity_recovered = 0
    for i in range(total):
        f = frames[i]
        have, repaired = f.received(f.deadline)
        parity_recovered += repaired
        ok = len(have) == len(f.packets)
        complete.append(ok)
        # Separate illustrative pessimistic chain. Real H.264 prediction has
        # other reference/recovery behaviors, and PLI can request new keyframes.
        linked = ok if i % GOP == 0 else linked and ok
        chain.append(linked)
    return {
        "requested_wire_mbps": round(offered_wire_bps(media_bps, ratio) / 1e6, 3),
        "media_payload_mbps": round(media_bps / 1e6, 3),
        "wire_mbps": round(sum(link.wire) * 8 / scenario.duration_s / 1e6, 3),
        "repair_overhead_ratio": round(link.wire[1] / max(link.wire[0], 1), 3),
        "queue_drops": link.queue_drops, "network_drops": link.network_drops,
        "parity_packets_sent": link.sent[1], "rtx_packets_sent": link.sent[2],
        "parity_packets_recovered_by_deadline": parity_recovered,
        "complete_frame_fps_model": round(sum(complete) / scenario.duration_s, 2),
        "strict_chain_fps_model": round(sum(chain) / scenario.duration_s, 2),
        "complete_gap_max_ms_model": round(longest_stall(complete), 1),
        "strict_chain_gap_max_ms_model": round(longest_stall(chain), 1),
    }


SCENARIOS = (
    Scenario("clean_headroom", 14_000_000, 20),
    Scenario("iid_1pct_long_rtt", 14_000_000, 220, 0.01),
    Scenario("burst_50ms_long_rtt", 14_000_000, 220, 0.01, ((2000,2050),(5000,5050),(8000,8050))),
    Scenario("iid_1pct_short_rtt", 14_000_000, 40, 0.01),
    Scenario("capacity_only", 8_800_000, 220),
    Scenario("iid_1pct_narrow", 9_000_000, 220, 0.01),
)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--seeds", type=int, default=3, help="stable seeds 1729 onward")
    args = parser.parse_args()
    if not 1 <= args.seeds <= 100:
        parser.error("seeds must be between 1 and 100")
    for scenario in SCENARIOS:
        for ratio in (0, .15, .25, .35):
            for budget in ("equal-media", "equal-wire") if ratio else ("disabled",):
                bpm = equal_wire_media(BASE_MEDIA_BPS, ratio) if budget == "equal-wire" else BASE_MEDIA_BPS
                results = [simulate(scenario, ratio, 1729+i, bpm) for i in range(args.seeds)]
                median = {k: statistics.median(row[k] for row in results) for k in results[0]}
                print(json.dumps({"model": "illustrative-one-hop", "scenario": scenario.name,
                    "ratio": ratio, "budget": budget, "seeds": args.seeds, "median":median}))


if __name__ == "__main__":
    main()
