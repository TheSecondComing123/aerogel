#!/usr/bin/env python3
"""Strict encoder-stage evidence parser. This does not infer visual quality or WAN latency."""
import argparse
import json
import math
import sys
from pathlib import Path

EXPECTED = {
    "schema": 1, "source": "nv12-iosurface-crc4",
    "baseline": "986566f73aa4883dc726d61c9e8469c49bb113c4",
    "arm": "direct_vt", "codec": "H264", "width": 1920, "height": 1080,
    "fps": 60, "frames": 600, "bitrate_bps": 8_000_000,
    "keyframe_every": 120, "timing_scope": "submit_to_native_callback", "physical_capture": False,
}


class Invalid(ValueError):
    pass


def require(condition, message):
    if not condition:
        raise Invalid(message)


def numeric(value):
    return type(value) in (float, int) and math.isfinite(value) and value >= 0


def quantile(values, q):
    return sorted(values)[math.ceil(q * len(values)) - 1]


def score(records):
    require(isinstance(records, list) and records and all(isinstance(r, dict) for r in records), "missing or invalid JSONL records")
    header = records[0]
    require(header.get("type") == "header" and all(type(header.get(k)) is type(v) and header[k] == v for k, v in EXPECTED.items()), "benchmark header mismatch")
    pattern = header.get("pattern")
    require(pattern in ("motion", "full_change"), "unknown fixture")
    if len(records) == 2 and records[1].get("type") == "error":
        error = records[1]
        require(error.get("status") in ("failed", "unavailable") and isinstance(error.get("reason"), str), "invalid error record")
        return {"status": error["status"], "pattern": pattern, "reason": error["reason"], "comparable": False}
    count, fps = header["frames"], header["fps"]
    require(len(records) == count + 2, "incomplete frame records")
    summary = records[-1]
    require(summary.get("type") == "summary", "missing summary")
    require(summary.get("hardware") is True, "hardware not verified")
    for name, value in {"submitted":count, "output":count, "dropped":0, "errors":0, "in_flight":0, "unmatched":0}.items():
        require(type(summary.get(name)) is int and summary[name] == value, f"invalid counter {name}")
    lags, durations, sizes, actual = [], [], [], []
    idrs = 0
    profiles = set()
    for index, row in enumerate(records[1:-1]):
        require(row.get("type") == "frame" and type(row.get("index")) is int and row["index"] == index, "duplicate/missing/unordered output ID")
        require(type(row.get("timestamp_us")) is int and row["timestamp_us"] == 1 + index * 1_000_000 // fps, "unexpected output timestamp")
        delay, lag, size = row.get("encode_callback_ms"), row.get("schedule_lag_ms"), row.get("encoded_bytes")
        require(numeric(delay) and numeric(lag) and type(size) is int and size > 0, "missing/invalid timing or bytes")
        types = row.get("nal_types")
        require(isinstance(types, list) and types and all(type(n) is int and 0 < n < 32 for n in types) and any(n in (1, 5) for n in types), "missing H264 coded picture")
        # All keyframes must be IDR, and each must be independently decodable.
        keyframe = row.get("keyframe")
        forced = index % header["keyframe_every"] == 0
        require(row.get("forced_idr") is forced and type(keyframe) is bool and keyframe == (5 in types), "keyframe flag mismatch")
        if forced:
            require(keyframe, "forced recovery frame not IDR")
        if keyframe:
            require(7 in types and 8 in types and max(types.index(7), types.index(8)) < types.index(5), "IDR missing preceding SPS/PPS")
            sps = row.get("sps_profile_level")
            require(isinstance(sps, list) and len(sps) == 3 and all(type(n) is int and 0 <= n <= 255 for n in sps), "invalid SPS profile/level")
            profiles.add(tuple(sps))
            idrs += 1
        lags.append(lag)
        durations.append(delay)
        sizes.append(size)
        actual.append(index * 1000 / fps + lag)
    require(len(profiles) == 1, "profile/level changed")
    profile, constraints, level = next(iter(profiles))
    require(profile == 66 and constraints & 0x40 and level >= 42, "not constrained baseline H264 level 4.2+ at 1080p60")
    intervals = [b - a for a,b in zip(actual,actual[1:])]
    target_ms = 1000 / fps
    source_paced = all(v > 0 for v in intervals) and quantile(lags,0.95) <= target_ms / 2 and max(lags) <= target_ms * 2 and quantile(intervals, 0.95) <= target_ms * 1.5 and quantile(intervals, 0.05) >= target_ms * 0.5
    source_fps = (count - 1) * 1000 / (actual[-1] - actual[0])
    source_paced = source_paced and 59 <= source_fps <= 61
    return {
        "status": "measured" if source_paced else "invalid_pacing", "pattern":pattern,
        "comparable": False,  # only direct encoder stage, not a baseline A/B claim
        "hardware_verified": True, "encoded_unique_timestamps":count, "idr_count":idrs,
        "profile_level_id":f"{profile:02x}{constraints:02x}{level:02x}",
        "source_fps":source_fps, "p95_source_lag_ms":quantile(lags,0.95),
        "max_source_lag_ms":max(lags), "p05_input_interval_ms":quantile(intervals,0.05),
        "p95_input_interval_ms":quantile(intervals,0.95),
        "first_callback_ms":durations[0], "p50_callback_ms":quantile(durations,0.5),
        "p95_callback_ms":quantile(durations,0.95), "max_callback_ms":max(durations),
        "mean_callback_ms":sum(durations)/count, "encoded_bytes":sum(sizes),
        "encoded_mbps":sum(sizes)*8/((count/fps)*1_000_000),
    }


def read(path):
    return [json.loads(line) for line in Path(path).read_text().splitlines() if line.strip()]


def main():
    p = argparse.ArgumentParser()
    p.add_argument("jsonl")
    args = p.parse_args()
    try:
        result = score(read(args.jsonl))
    except (Invalid, OSError, ValueError, TypeError, ZeroDivisionError) as e:
        result = {"status":"invalid_evidence","reason":str(e),"comparable":False}
    print(json.dumps(result, indent=2))
    return {"measured":0, "unavailable":77}.get(result["status"],1)


if __name__ == "__main__":
    sys.exit(main())
