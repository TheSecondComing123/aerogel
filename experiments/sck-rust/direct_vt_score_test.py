"""Synthetic unit tests of the scorer only; these do NOT constitute encoder data."""
import unittest
from direct_vt_score import EXPECTED, Invalid, score


def valid():
    records = [{"type":"header", **EXPECTED, "pattern":"motion"}]
    for i in range(EXPECTED["frames"]):
        idr = i % EXPECTED["keyframe_every"] == 0
        records.append({"type":"frame","index":i,"timestamp_us":1+i*1_000_000//60,
                        "schedule_lag_ms":0.3,"encode_callback_ms":2.0 if idr else 1.0,
                        "encoded_bytes":1000,"forced_idr":idr,"keyframe":idr,
                        "nal_types":[7,8,5] if idr else [1],
                        "sps_profile_level":[66,224,42] if idr else None})
    return records + [{"type":"summary","hardware":True,"submitted":600,"output":600,
                       "dropped":0,"errors":0,"in_flight":0,"unmatched":0}]


class ScorerTest(unittest.TestCase):
    def test_valid(self):
        result = score(valid())
        self.assertEqual(result["status"],"measured")
        self.assertFalse(result["comparable"])
        self.assertEqual(result["encoded_unique_timestamps"],600)
        self.assertEqual(result["idr_count"],5)
        self.assertAlmostEqual(result["source_fps"],60)
        self.assertEqual(result["p95_callback_ms"],1)
        self.assertEqual(result["encoded_bytes"],600_000)

    def test_unavailable(self):
        records = [valid()[0], {"type":"error","status":"unavailable","reason":"hardware absent"}]
        result = score(records)
        self.assertEqual(result["status"],"unavailable")
        self.assertNotIn("p95_callback_ms",result)

    def test_missing_stats_and_fake_hardware(self):
        for field, value in [("hardware",False),("hardware",1),("submitted",None),("output",599),
                             ("dropped",1),("errors",1),("in_flight",1),("unmatched",1)]:
            rows = valid()
            rows[-1][field] = value
            with self.subTest(field=field,value=value), self.assertRaises(Invalid):
                score(rows)

    def test_invalid_frames(self):
        for idx, field, value in [(2,"index",0),(2,"timestamp_us",1),(2,"encoded_bytes",0),
                                  (1,"keyframe",False),(1,"nal_types",[5,7,8]),
                                  (1,"sps_profile_level",[100,0,42]),(1,"sps_profile_level",[66,224,31]),
                                  (1,"encode_callback_ms",float("nan")),(2,"schedule_lag_ms",-1),
                                  (2,"nal_types",[6])]:
            rows = valid()
            rows[idx][field] = value
            with self.subTest(idx=idx,field=field,value=value), self.assertRaises(Invalid):
                score(rows)

    def test_unpaced(self):
        rows = valid()
        for i,row in enumerate(rows[1:-1]):
            row["schedule_lag_ms"] = float(i) * 3
        result = score(rows)
        self.assertEqual(result["status"],"invalid_pacing")
        self.assertFalse(result["comparable"])

    def test_configuration_mismatch(self):
        rows = valid()
        rows[0]["bitrate_bps"] = 100_000
        with self.assertRaises(Invalid):
            score(rows)


if __name__ == "__main__":
    unittest.main()
