import unittest

from qa_observation import grade, same_stock_site, witnesses


class Observations(unittest.TestCase):
    def test_two_frames_cannot_contribute_half_a_defect_each(self):
        base = {"kind": "poke", "a_cls": "skin", "b_cls": "gear", "region": "hip", "frame": 1, "centroid": [0, 0, 0]}
        idle = dict(base, depth_mm=9, vis_px=1, clip="idle")
        dash = dict(base, depth_mm=1, vis_px=500, clip="dash")
        self.assertEqual([grade(idle), grade(dash)], ["minor", "minor"])
        self.assertEqual(witnesses([dash, idle]), {"largest": idle, "most_visible": dash, "first_failing": None})
        actual = dict(dash, depth_mm=9)
        self.assertEqual(grade(actual), "defect")
        self.assertFalse(same_stock_site(actual, dash))
        self.assertFalse(same_stock_site(actual, dict(actual, centroid=[0, 0, 0.1])))
        self.assertTrue(same_stock_site(actual, dict(actual, centroid=[0, 0, 0.01])))


if __name__ == "__main__":
    unittest.main()
