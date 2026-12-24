#!/usr/bin/env python3
"""Offline lab scorecard. Takes numeric fixture/readout evidence, never media or credentials."""
import argparse
import json
import math
import re
import statistics
import sys

FPS, COVERAGE, WINDOW_MS, TOL_MS = 55, .95, 5000, 500
SIZE = (1920, 1080)
COUNTS = ("complete", "native", "adapter_forwarded", "replay_attempt", "replay_forwarded")
SETUP = ("rig", "fixture", "workload", "route", "encryption", "profile")


class Unknown(ValueError):
    pass


def need(condition, reason):
    if not condition:
        raise Unknown(reason)


def num(value):
    return type(value) in (int, float) and 0 <= value <= 10**15 and math.isfinite(value)


def integer(value):
    return num(value) and value == int(value)


def result(status, reason, **metrics):
    return {"status": status, "reason": reason, **metrics}


def safe(fn, *args):
    try:
        return fn(*args)
    except Unknown as exc:
        return result("unknown", str(exc))
    except (KeyError, TypeError, AttributeError, IndexError, ValueError, OverflowError):
        return result("unknown", "missing or malformed evidence")


def parse_status(text):
    """Accept exactly one status/timings pair; ignore other telemetry and IDs."""
    need(isinstance(text, str), "sender status readout missing")
    status = [line.split() for line in text.splitlines() if line.startswith("status generation=")]
    timing = [line.split() for line in text.splitlines() if line.startswith("timings generation=")]
    need(len(status) == len(timing) == 1, "sender requires one status/timing pair per reading")
    def tokens(line, names):
        out = {}
        for word in line[1:]:
            key, sep, value = word.partition("=")
            if sep and key in names:
                need(key not in out, "duplicate sender field")
                out[key] = value
        need(set(out) == set(names), "sender field missing")
        return out
    s = tokens(status[0], ("generation", "session_exists", "dims", *COUNTS))
    t = tokens(timing[0], ("generation", "clock_ms"))
    need(s["generation"] == t["generation"] and s["generation"].isdigit() and num(int(s["generation"])), "sender generation mismatch")
    need(s["session_exists"] in ("true", "false"), "sender session state missing")
    need(re.fullmatch(r"\d+x\d+", s["dims"]) is not None, "sender dimensions malformed")
    clock = float(t["clock_ms"])
    need(num(clock), "sender clock unavailable")
    need(all(s[k].isdigit() and num(int(s[k])) for k in COUNTS), "sender counter unavailable")
    return {"generation": int(s["generation"]), "active": s["session_exists"] == "true",
            "size": tuple(map(int, s["dims"].split("x"))), "clock": clock,
            **{k: int(s[k]) for k in COUNTS}}


def span(value):
    need(isinstance(value, list) and len(value) == 2 and all(map(num, value))
         and value[1] > value[0], "common-clock span missing or invalid")
    return value


def duration(window):
    return window[1] - window[0]


def close(a, b, tolerance=TOL_MS):
    return num(a) and num(b) and abs(a-b) <= tolerance


def sender_delta(sender, expected_active):
    before, after = (parse_status(sender[k]) for k in ("before", "after"))
    need(before["generation"] == after["generation"], "sender generation changed")
    need(before["size"] == after["size"], "sender geometry changed")
    need(before["active"] is expected_active and after["active"] is expected_active, "sender session not in required state")
    dt = after["clock"] - before["clock"]
    need(dt > 0, "sender clock reset")
    counts = {k: after[k]-before[k] for k in COUNTS}
    need(all(v >= 0 for v in counts.values()), "sender counter reset")
    return before, after, dt, counts


def interval(row, *, exact_size=True):
    """Qualify matched source/sender/receiver evidence before applying a rate gate."""
    source, sender, receiver = (row[k] for k in ("source", "sender", "receiver"))
    sw, nw, rw = (span(x["span"]) for x in (source, sender, receiver))
    need(4500 <= duration(sw) <= 5500, "source window must be approximately five seconds")
    need(all(close(w[i], sw[i]) for w in (nw, rw) for i in (0, 1)), "source/sender/receiver intervals not aligned")
    matched = [max(sw[0], nw[0], rw[0]), min(sw[1], nw[1], rw[1])]
    need(duration(matched) > 4000, "insufficient common observation window")
    need(source["visibleThroughout"] is True and source["motion"] is True, "source not visibly moving throughout")
    need((source["width"], source["height"]) == SIZE, "source dimensions are not 1920x1080")
    need(close(source["intervalMs"], duration(sw)), "source calibration duration mismatch")
    need(all(num(source[k]) and source[k] >= FPS for k in ("distinctFps", "compositorFps")), "source below 55 FPS or calibration unavailable")
    need(source["distinctFps"] <= source["compositorFps"] + .25, "source marker cadence exceeds compositor evidence")
    n0, n1, dt, counts = sender_delta(sender, True)
    need(close(dt, duration(nw)), "sender status clock does not match interval")
    need(n0["size"] == SIZE, "native sender capture is not 1920x1080")

    previous, after = receiver["before"], receiver["after"]
    need(receiver["sameAttachment"] is True and after["baseline"] is False, "receiver not an uninterrupted interval")
    need(all(sample["rvfcSupported"] is True and sample["markerEnabled"] is True for sample in (previous, after)),
         "receiver presentation or calibrated marker unavailable")
    pres, rtp = after["presentation"], after["rtp"]
    previous_rtp = previous["rtp"]
    need(pres["visibleThroughout"] is True, "receiver was hidden")
    need(close(pres["intervalMs"], duration(rw)) and close(rtp["intervalMs"], duration(rw)),
         "receiver/RTC interval clock mismatch or reset")

    keys = ("callbackFps", "compositorFps", "observedMarkerFps", "markerCoverage", "markerAttempts",
            "validMarkers", "repeatedMarkers", "olderMarkers")
    need(all(num(pres.get(k)) for k in keys) and num(rtp.get("decodedFps")), "receiver counters unavailable or reset")
    need(all(integer(pres[k]) for k in ("markerAttempts", "validMarkers", "repeatedMarkers", "olderMarkers"))
         and pres["markerAttempts"] > 0 and pres["validMarkers"] <= pres["markerAttempts"], "invalid marker count")
    coverage = pres["validMarkers"] / pres["markerAttempts"]
    need(COVERAGE <= coverage <= 1 and close(coverage, pres["markerCoverage"], .005), "CRC coverage below 95% or inconsistent")
    need(pres["olderMarkers"] == 0, "older/reordered marker: reset or stale content not excluded")
    need(pres["repeatedMarkers"] <= pres["validMarkers"] and
         pres["markerAttempts"] * 1000 / pres["intervalMs"] <= pres["callbackFps"] + .25
         and pres["callbackFps"] <= pres["compositorFps"] + 1, "marker and presentation counters disagree")
    observed = pres["observedMarkerFps"]
    possible = max(0, pres["validMarkers"] - pres["repeatedMarkers"]) * 1000 / pres["intervalMs"]
    # Small boundary tolerance: callback and SDK counters need not advance atomically.
    need(observed <= possible + .25 and observed <= min(pres["callbackFps"], pres["compositorFps"]) + .25,
         "marker rate exceeds actual callback/count evidence")
    native = {k: counts[k] * 1000 / dt for k in COUNTS}
    need(observed <= min(native[k] for k in COUNTS[:3]) + 2 and observed <= source["distinctFps"] + 2
         and observed <= rtp["decodedFps"] + 2,
         "receiver/source/sender stage counts inconsistent")
    codec = rtp.get("codec")
    need(isinstance(codec, str) and codec.lower() in ("video/h264", "video/vp8", "video/vp9", "video/av1", "video/h265", "video/hevc"),
         "actual receiver codec unavailable")
    need(all(num(sample.get(k)) and sample[k] > 0 for sample in (previous, after) for k in ("videoWidth", "videoHeight"))
         and all(num(r.get(k)) and r[k] > 0 for r in (previous_rtp, rtp) for k in ("width", "height")), "actual decoded dimensions unavailable")
    size_ok = all((sample["videoWidth"], sample["videoHeight"]) == SIZE for sample in (previous, after))         and all((r["width"], r["height"]) == SIZE for r in (previous_rtp, rtp))
    if exact_size and not size_ok:
        qualifies = False
    else:
        qualifies = min(observed, pres["compositorFps"], rtp["decodedFps"]) >= FPS
    optional = lambda key: rtp[key] if num(rtp.get(key)) else None
    return {"span": matched, "generation": n0["generation"], "pass": qualifies, "size_ok": size_ok,
            "marker_fps": observed, "compositor_fps": pres["compositorFps"], "decoded_fps": rtp["decodedFps"],
            "source_fps": source["distinctFps"], "sender_fps": native, "codec": rtp["codec"],
            "freeze_seconds": optional("freezeSeconds"), "lost_packets": optional("lostPackets"),
            "dropped": optional("dropped")}


def qualify_rows(rows, min_ms=0, exact_size=True):
    need(isinstance(rows, list) and rows, "no measured intervals")
    values = []
    for index, row in enumerate(rows):
        try:
            value = interval(row, exact_size=exact_size)
            if index:
                need(value["generation"] == values[-1]["generation"], "generation changed between windows")
                gap = value["span"][0] - values[-1]["span"][1]
                need(abs(gap) <= 250, "noncontiguous or overlapping intervals")
                need(row["receiver"]["before"] == rows[index-1]["receiver"]["after"],
                     "receiver sample chain not contiguous")
                need(parse_status(row["sender"]["before"]) == parse_status(rows[index-1]["sender"]["after"]),
                     "sender status chain not contiguous")
            values.append(value)
        except Unknown as exc:
            raise Unknown(f"interval {index+1}: {exc}") from None
    # Do not count overlap twice and do not hide skipped intervals.
    covered = sum(duration(v["span"]) for v in values) - sum(
        max(0, a["span"][1]-b["span"][0]) for a, b in zip(values, values[1:]))
    gaps = sum(max(0, b["span"][0]-a["span"][1]) for a, b in zip(values, values[1:]))
    need(covered >= min_ms and gaps <= 1000, "insufficient contiguous observation duration")
    return values, covered


def motion(rows):
    values, covered = qualify_rows(rows, 60_000)
    passed = sum(v["pass"] for v in values)
    fraction = passed / len(values)
    freeze = [v["freeze_seconds"] for v in values]
    return result("pass" if fraction >= .95 else "fail",
                  "at least 95% of qualified five-second intervals met the 1080p60 lab target" if fraction >= .95
                  else "fewer than 95% of qualified intervals reached 55 decoded, presented and unique marker FPS at 1080p",
                  interval_count=len(values), qualified_ms=covered, passing_intervals=passed,
                  median_marker_fps=statistics.median(v["marker_fps"] for v in values),
                  median_decoded_fps=statistics.median(v["decoded_fps"] for v in values),
                  median_source_fps=statistics.median(v["source_fps"] for v in values),
                  frozen_fraction=sum(freeze)/(covered/1000) if all(map(num, freeze)) and sum(freeze) <= covered/1000 else None,
                  intervals=values)


def static(case):
    need(case["sourceChangedExactlyOnce"] is True, "source A/B transition not calibrated")
    stamps = [case[k]["sourceStamp"] for k in ("a", "b", "late")]
    need(all(integer(x) and 0 <= x < 1 << 20 for x in stamps) and stamps[0] != stamps[1] == stamps[2],
         "source stamps do not prove one A-to-B change")
    for name in ("a", "b", "late"):
        trial = case[name]
        need(trial["sourceStable"] is True and trial["sourceVisible"] is True, f"{name}: source unstable or hidden")
        # Explicit observed no-picture is a failure only after a bounded wait.
        need(num(trial.get("waitedMs")) and trial["waitedMs"] >= 5000, f"{name}: observation too short")
        if trial.get("picturePresent") is False:
            return result("fail", f"{name}: no remote picture after bounded wait")
        need(trial.get("picturePresent") is True, f"{name}: picture presence unavailable")
        sample = trial["receiver"]
        need(sample["markerEnabled"] is True and integer(sample.get("videoSnapshotMarker"))
             and 0 <= sample["videoSnapshotMarker"] < 1 << 20, f"{name}: current decoded marker unknown")
        if sample["videoSnapshotMarker"] != trial["sourceStamp"]:
            return result("fail", f"{name}: decoded video contains wrong known source marker")
    return result("pass", "initial A, final B and late-join B decoded; snapshot evidence, not physical display latency")


def stop(case):
    fields = ("localRevoked", "roomClosed", "remoteTrackRemoved", "noFreshUniqueAfterBarrier", "noTeardownTimeout")
    if any(case.get(k) is False for k in fields):
        return result("fail", "local/remote stop or teardown check explicitly failed")
    need(all(case.get(k) is True for k in fields), "stop acknowledgement or remote observation missing")
    need(num(case.get("observedMs")) and case["observedMs"] >= 2000, "post-barrier observation too short")
    a, b, dt, counts = sender_delta(case, False)
    need(close(case["observedMs"], dt), "stop observation clock mismatch")
    if any(counts[k] > 0 for k in COUNTS[1:]):
        return result("fail", "fresh or replay handoff advanced after revocation barrier", counter_deltas=counts)
    return result("pass", "settled sender submissions unchanged, remote removal and room close observed")


def loss(case):
    need(case["pathVerified"] is True and num(case["measuredLossPct"]) and 0 < case["measuredLossPct"] <= 100,
         "actual impaired path/loss not independently verified")
    during, _ = qualify_rows(case["during"], 5000, exact_size=False)
    recovery, _ = qualify_rows(case["recovery"], 4500)
    need(all(num(v["lost_packets"]) and num(v["freeze_seconds"]) for v in during + recovery),
         "receiver packet-loss/freeze counters unavailable")
    restored = case["restoredAtMs"]
    need(num(restored) and during[-1]["span"][1] <= restored + TOL_MS
         and recovery[0]["span"][0] >= restored and recovery[0]["generation"] == during[-1]["generation"],
         "impairment and recovery windows do not match restoration or generation")
    need(recovery[0]["span"][0] - restored <= 15000, "no observation starts within 15 seconds of restoration")
    # Explicit lab smoke threshold, not a claim of high quality under every loss level.
    if not all(v["marker_fps"] >= 15 and v["freeze_seconds"] * 1000 <= .2 * duration(v["span"]) for v in during):
        return result("fail", "impairment smoke threshold missed (15 unique FPS, <=20% reported freeze)")
    if not all(v["pass"] for v in recovery):
        return result("fail", "first observed recovery interval did not meet full 1080p60 target")
    return result("pass", "measured loss path retained motion; observed full-rate recovery began within 15 seconds",
                  receiver_reported_lost_packets=sum(v["lost_packets"] for v in during),
                  impaired_marker_fps=statistics.median(v["marker_fps"] for v in during),
                  observed_recovery_start_delay_ms=recovery[0]["span"][0]-restored)


def baseline(case, candidate, setup):
    other = case["setup"]
    need(all(isinstance(setup.get(k), str) and setup[k] and setup[k] == other.get(k) for k in SETUP),
         "baseline fixture/rig/workload/route/encryption/profile differs or missing")
    old = motion(case["motion"])
    need(candidate["status"] != "unknown" and abs(old["median_source_fps"]-candidate["median_source_fps"]) <= 2,
         "baseline/candidate not comparably calibrated")
    need(all(v["size_ok"] for v in old["intervals"] + candidate["intervals"]), "baseline/candidate decoded dimensions differ")
    need(old["frozen_fraction"] is not None and candidate["frozen_fraction"] is not None,
         "freeze stats not reported for both")
    good = all(candidate[k] >= .9 * old[k] for k in ("median_marker_fps", "median_decoded_fps"))         and candidate["frozen_fraction"] <= old["frozen_fraction"] + .01
    return result("pass" if good else "fail", "matched local baseline nonregression (90% FPS and +1pp freeze margin)",
                  marker_fps_delta=candidate["median_marker_fps"]-old["median_marker_fps"],
                  decoded_fps_delta=candidate["median_decoded_fps"]-old["median_decoded_fps"],
                  frozen_fraction_delta=candidate["frozen_fraction"]-old["frozen_fraction"])


def score(doc):
    # Clocks are not synchronized by comparing browser/Rust clock values directly.
    # Require operator-provided common clock alignment with bounded uncertainty.
    clock = doc.get("clockUncertaintyMs")
    aligned = num(clock) and clock <= 250
    missing = lambda reason: result("unknown", reason)
    m = safe(motion, doc.get("motion")) if aligned else missing("common-clock uncertainty not bounded to 250ms")
    cases = {"motion": m, "static": safe(static, doc.get("static")),
             "safe_stop": safe(stop, doc.get("stop")),
             "loss": safe(loss, doc.get("loss")) if aligned else missing("common-clock uncertainty not bounded to 250ms"),
             "baseline": safe(baseline, doc.get("baseline"), m, doc.get("setup", {})) if aligned else missing("common-clock uncertainty not bounded to 250ms")}
    statuses = [v["status"] for v in cases.values()]
    overall = "fail" if "fail" in statuses else "unknown" if "unknown" in statuses else "pass"
    return {"status": overall, "evidence": "illustrative synthetic input only" if doc.get("example") is True
            else "operator-supplied numeric evidence; not independently verified",
            "scope": "same-rig lab gates only; not physical optical latency, WAN or Zoom superiority",
            "gates": cases}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("input", help="local JSON scorecard (numeric evidence only)")
    args = parser.parse_args()
    try:
        with open(args.input, encoding="utf-8") as file:
            doc = json.load(file)
        need(isinstance(doc, dict), "JSON root must be an object")
        report = score(doc)
    except (OSError, ValueError):
        report = {"status": "unknown", "reason": "invalid or unreadable numeric JSON"}
    print(json.dumps(report, indent=2, allow_nan=False))
    return {"pass": 0, "fail": 1, "unknown": 2}[report["status"]]


if __name__ == "__main__":
    sys.exit(main())
