"""Summarize only adjacent counters from the same received SSRC, never cumulative lifetime averages."""
import json
import math
import statistics
import sys
from pathlib import Path

def percentile(values, q=.95):
    return sorted(values)[math.ceil(len(values) * q) - 1] if values else None

def summarize(path):
    rows = [json.loads(line) for line in path.read_text().splitlines()]
    print(json.dumps({"source": str(path), **rows[0]}))
    for phase in ("clean", "shaped", "recovered"):
        samples = [row for row in rows if row.get("phase") == phase]
        if not samples:
            continue
        intervals = []
        skipped = 0
        for a, b in zip(samples, samples[1:]):
            before, after = a["recv"], b["recv"]
            if (before["id"], before["ssrc"]) != (after["id"], after["ssrc"]):
                skipped += 1
                continue
            def d(k):
                x, y = before["stats"].get(k), after["stats"].get(k)
                return y - x if x is not None and y is not None and y >= x else None
            emitted, all_samples, concealed, silent = [d(k) for k in (
                "jitterBufferEmittedCount", "totalSamplesReceived", "concealedSamples", "silentConcealedSamples")]
            delay, minimum, demanded, energy = [d(k) for k in (
                "jitterBufferDelay", "jitterBufferMinimumDelay", "jitterBufferTargetDelay", "totalAudioEnergy")]
            if None in (emitted, all_samples, concealed, silent, delay, energy) or emitted <= 0 or all_samples <= 0:
                skipped += 1
                continue
            intervals.append({
                "t": b["t"], "emitted": emitted, "all": all_samples, "concealed": concealed,
                "nonSilent": max(0, concealed - silent), "delayMs": delay / emitted * 1000,
                "minimumMs": minimum / emitted * 1000 if minimum is not None else None,
                "effectiveTargetMs": demanded / emitted * 1000 if demanded is not None else None,
                "targetMs": after.get("target"), "energy": energy,
                "rttMs": after.get("rtt", 0)*1000,
            })
        if not intervals:
            raise ValueError(f"{path} {phase} no valid progressing audio intervals")
        if sum(i["energy"] for i in intervals) <= 0:
            raise ValueError(f"{path} {phase} no nonzero decoded signal")
        count = sum(i["all"] for i in intervals)
        out = {
            "phase": phase, "validIntervals": len(intervals), "skippedIntervals": skipped,
            "concealedPct": sum(i["concealed"] for i in intervals)/count*100,
            "nonSilentConcealedPct": sum(i["nonSilent"] for i in intervals)/count*100,
            "emittedSamples": sum(i["emitted"] for i in intervals),
            "actualBufferDelayMs": sum(i["delayMs"]*i["emitted"] for i in intervals)/sum(i["emitted"] for i in intervals),
            "actualBufferP95IntervalMs": percentile([i["delayMs"] for i in intervals]),
            "minimumDelayMedianMs": statistics.median(v) if (v := [i["minimumMs"] for i in intervals if i["minimumMs"] is not None]) else None,
            "effectiveTargetMedianMs": statistics.median(v) if (v := [i["effectiveTargetMs"] for i in intervals if i["effectiveTargetMs"] is not None]) else None,
            "maxRequestedBufferMs": max([i["targetMs"] for i in intervals if i["targetMs"] is not None], default=None),
            "finalRequestedBufferMs": intervals[-1]["targetMs"], "rttMedianMs": statistics.median(i["rttMs"] for i in intervals)
        }
        print(json.dumps(out))
if __name__ == "__main__":
    for name in sys.argv[1:]:
        summarize(Path(name))
