"""Generate explicitly illustrative numeric evidence and test scorecard rejection paths."""
import copy
import json
import sys
import unittest

from score import score, parse_status, Unknown


def status(clock, count, *, generation=1, active=True, replay=0, dims="1920x1080"):
    return (f"status generation={generation} session_exists={str(active).lower()} dims={dims} "
            f"complete={count} native={count} adapter_forwarded={count} replay_attempt={replay} replay_forwarded={replay}\n"
            f"timings generation={generation} clock_ms={clock} first_complete_ms=0.000")


def receiver(*, fps=58, baseline=False, hidden=False, coverage=1, size=(1920, 1080), lost=0, freeze=0):
    w, h = size
    return {"baseline": baseline, "rvfcSupported": True, "markerEnabled": True,
            "videoWidth": w, "videoHeight": h, "videoSnapshotMarker": 102,
            "presentation": {"intervalMs": 5000, "visibleThroughout": not hidden, "callbackFps": 60,
                             "compositorFps": 60, "observedMarkerFps": fps, "markerCoverage": coverage,
                             "markerAttempts": 300, "validMarkers": round(300*coverage),
                             "repeatedMarkers": 0, "olderMarkers": 0},
            "rtp": {"intervalMs": 5000, "codec":"video/H264","width": w,"height": h,
                    "decodedFps": fps, "freezeSeconds": freeze, "lostPackets": lost, "dropped": 0}}


def rows(n, *, start=0, count=0, fps=58, lost=0, freeze=0):
    result = []
    prev = receiver(baseline=True)
    for i in range(n):
        span = [start+i*5000, start+(i+1)*5000]
        after = receiver(fps=fps, lost=lost, freeze=freeze)
        result.append({"source": {"span": span, "intervalMs": 5000,
                                   "visibleThroughout": True,"motion":True,
                                   "width":1920,"height":1080,"distinctFps":60,"compositorFps":60},
                       "sender": {"span": span, "before": status(span[0]+100, count+i*300),
                                  "after": status(span[1]+100, count+(i+1)*300)},
                       "receiver": {"span":span, "sameAttachment":True, "before":prev, "after":after}})
        prev = after
    return result


def example():
    setup = {key: value for key, value in zip(
        ("rig","fixture","workload","route","encryption","profile"),
        ("example-rig","example-fixture","pan","loopback","GCM","motion"))}
    return {"example": True, "clockUncertaintyMs": 50, "setup": setup, "motion": rows(12),
            "static": {"sourceChangedExactlyOnce":True, **{
                k: {"sourceStamp": stamp, "sourceStable":True, "sourceVisible":True,
                    "waitedMs":5000,"picturePresent":True,
                    "receiver": {"markerEnabled":True,"videoSnapshotMarker":stamp}}
                for k, stamp in (("a",101),("b",102),("late",102))}},
            "stop": {"localRevoked":True,"roomClosed":True,"remoteTrackRemoved":True,
                     "noFreshUniqueAfterBarrier":True,"noTeardownTimeout":True,"observedMs":3000,
                     "before":status(80000,4000,active=False),"after":status(83000,4000,active=False)},
            "loss":{"pathVerified":True,"measuredLossPct":1.0,"restoredAtMs":5000,
                    "during":rows(1,fps=30,lost=10,freeze=0.2),"recovery":rows(1,start=10000,count=300)},
            "baseline":{"setup":copy.deepcopy(setup),"motion":rows(12,fps=56)}}


class ScoreTests(unittest.TestCase):
    def setUp(self):
        self.doc = example()

    def gate(self, name):
        return score(self.doc)["gates"][name]["status"]

    def test_positive_example(self):
        out = score(self.doc)
        self.assertEqual(out["status"], "pass")
        self.assertIn("illustrative", out["evidence"])
        self.assertEqual(out["gates"]["motion"]["passing_intervals"], 12)
        self.assertEqual(out["gates"]["baseline"]["marker_fps_delta"], 2)

    def test_missing_source_and_hidden_are_unknown(self):
        for key, value in (("distinctFps", 34), ("distinctFps", None), ("visibleThroughout",False)):
            with self.subTest(key=key, value=value):
                self.doc = example()
                self.doc["motion"][0]["source"][key] = value
                self.assertEqual(self.gate("motion"),"unknown")
        self.doc = example()
        self.doc["motion"][0]["receiver"]["after"]["presentation"]["visibleThroughout"] = False
        self.assertEqual(self.gate("motion"),"unknown")

    def test_missing_stats_reset_or_invalid_marker_unknown(self):
        for key, value in (("markerCoverage", .3), ("olderMarkers", 1), ("observedMarkerFps", None),
                           ("markerAttempts",0),("validMarkers", 10)):
            self.doc = example()
            self.doc["motion"][0]["receiver"]["after"]["presentation"][key]=value
            self.assertEqual(self.gate("motion"), "unknown", key)
        self.doc = example()
        self.doc["motion"][0]["receiver"]["after"]["rtp"]["decodedFps"]=None
        self.assertEqual(self.gate("motion"),"unknown")
        self.doc = example()
        self.doc["motion"][0]["sender"]["after"] = status(5100,100,generation=2)
        self.assertEqual(self.gate("motion"),"unknown")

    def test_short_run_shift_and_broken_chain_unknown(self):
        self.doc["motion"] = rows(2)
        self.assertEqual(self.gate("motion"),"unknown")
        self.doc = example()
        self.doc["motion"][0]["receiver"]["span"]=[1000,6000]
        self.assertEqual(self.gate("motion"),"unknown")
        self.doc = example()
        self.doc["motion"][1]["receiver"]["before"] = copy.deepcopy(self.doc["motion"][1]["receiver"]["before"])
        self.doc["motion"][1]["receiver"]["before"]["videoWidth"]=1000
        self.assertEqual(self.gate("motion"),"unknown")
        self.doc = example()
        self.doc["clockUncertaintyMs"]=999
        self.assertEqual(self.gate("motion"),"unknown")

    def test_qualified_low_rate_or_wrong_resolution_fails(self):
        self.doc["motion"]=rows(12,fps=20)
        self.assertEqual(self.gate("motion"),"fail")
        self.doc=example()
        for row in self.doc["motion"]:
            row["receiver"]["before"]["videoWidth"]=1280
            row["receiver"]["after"]["videoWidth"]=1280
            row["receiver"]["after"]["rtp"]["width"]=1280
        self.assertEqual(self.gate("motion"),"fail")

    def test_static_checks_current_marker_not_stale_callback(self):
        sample = self.doc["static"]["b"]["receiver"]
        sample["lastCallbackMarker"]=102
        sample["videoSnapshotMarker"]=101
        self.assertEqual(self.gate("static"),"fail")
        del sample["videoSnapshotMarker"]
        self.assertEqual(self.gate("static"),"unknown")
        self.doc["static"]["b"]["picturePresent"]=False
        self.assertEqual(self.gate("static"),"fail")

    def test_stop_counter_increase_and_missing_ack(self):
        self.doc["stop"]["after"]=status(83000,4001,active=False)
        self.assertEqual(self.gate("safe_stop"),"fail")
        self.doc=example()
        self.doc["stop"]["after"]=status(83000,4000,active=False,replay=1)
        self.assertEqual(self.gate("safe_stop"),"fail")
        self.doc=example()
        self.doc["stop"].pop("roomClosed")
        self.assertEqual(self.gate("safe_stop"),"unknown")

    def test_loss_and_baseline_evidence_require_real_path_and_known_freeze_stats(self):
        self.doc["loss"]["pathVerified"]=False
        self.assertEqual(self.gate("loss"),"unknown")
        self.doc=example()
        self.doc["loss"]["during"][0]["receiver"]["after"]["rtp"].pop("lostPackets")
        self.assertEqual(self.gate("loss"),"unknown")
        self.doc=example()
        self.doc["baseline"]["setup"]["rig"]="different"
        self.assertEqual(self.gate("baseline"),"unknown")
        self.doc=example()
        self.doc["baseline"]["motion"]=rows(12,fps=60)
        self.doc["motion"]=rows(12,fps=50)
        self.assertEqual(self.gate("baseline"),"fail")

    def test_unreported_values_not_zero_and_not_emitted(self):
        self.doc["motion"][0]["receiver"]["after"]["rtp"]["freezeSeconds"]="PRIVATE"
        self.doc["motion"][1]["receiver"]["before"]["rtp"]["freezeSeconds"]="PRIVATE"
        out=score(self.doc)
        self.assertEqual(out["gates"]["baseline"]["status"],"unknown")
        self.assertNotIn("PRIVATE",json.dumps(out))
        with self.assertRaises(Unknown): parse_status("status generation=1")
        self.assertEqual(score({})["status"],"unknown")


if __name__ == "__main__":
    if sys.argv[1:] == ["--example"]:
        print(json.dumps(example(), indent=2))
    else:
        unittest.main()
