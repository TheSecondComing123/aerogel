import unittest
import repair_model as m


class RepairModelTests(unittest.TestCase):
    def test_clean_link_has_no_missing_frames(self):
        s = m.Scenario("clean", 15_000_000, 220, duration_s=2)
        for ratio in (0, .15, .35):
            r = m.simulate(s, ratio)
            self.assertEqual(r["complete_frame_fps_model"], 60)
            self.assertEqual(r["strict_chain_fps_model"], 60)
            self.assertEqual(r["rtx_packets_sent"], 0)

    def test_parity_can_recover_one_missing_but_not_two(self):
        f = m.Frame(0, 0, [1200]*4, [[0,2],[1,3]], 100)
        f.arrivals = [10,10,float("inf"),float("inf")]
        f.parity = [20,20]
        self.assertEqual(f.received(15), ({0,1},0))
        self.assertEqual(f.received(20), ({0,1,2,3},2))
        f.arrivals[0] = float("inf")
        self.assertEqual(f.received(20), ({1,3},1))

    def test_short_rtt_has_repair_window_long_rtt_does_not(self):
        s = m.Scenario("short", 14_000_000, 40, iid_loss=.03, duration_s=2)
        short = m.simulate(s, 0)
        long = m.simulate(m.Scenario("long", 14_000_000, 220, iid_loss=.03, duration_s=2), 0)
        self.assertGreater(short["rtx_packets_sent"], 0)
        self.assertEqual(long["rtx_packets_sent"], 0)
        self.assertGreater(short["complete_frame_fps_model"], long["complete_frame_fps_model"])

    def test_capacity_drop_can_dominate_equal_media_fec(self):
        s = m.Scenario("narrow", 8_800_000, 220, duration_s=4)
        disabled, fixed = m.simulate(s, 0), m.simulate(s, .25)
        self.assertGreater(fixed["queue_drops"], disabled["queue_drops"])
        self.assertLess(fixed["complete_frame_fps_model"], disabled["complete_frame_fps_model"])

    def test_equal_wire_budget_shaves_media(self):
        base = m.offered_wire_bps(m.BASE_MEDIA_BPS,0)
        for ratio in (.15,.25,.35):
            rate = m.equal_wire_media(m.BASE_MEDIA_BPS, ratio)
            self.assertLess(rate,m.BASE_MEDIA_BPS)
            self.assertLessEqual(m.offered_wire_bps(rate,ratio),base)

    def test_stable_model_is_reproducible(self):
        s = m.Scenario("repro", 14_000_000, 220, .01, ((100,150),), duration_s=1)
        self.assertEqual(m.simulate(s,.15,5),m.simulate(s,.15,5))


if __name__ == "__main__":
    unittest.main()
