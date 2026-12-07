"""Run with Blender: blender -b --python-exit-code 1 -P harness/test_body_study.py."""
from pathlib import Path
import sys
import unittest

import numpy as np
from mathutils import Quaternion, Vector

sys.path.insert(0, str(Path(__file__).resolve().parent))
from body_study import measure


def tube(radius, offset=0, sides=4):
    points = np.asarray([(offset + x * radius, y * radius, z)
                         for z in (0, 2) for x, y in ((-1, -1), (1, -1), (1, 1), (-1, 1))])
    faces = []
    for i in range(sides):
        j = (i + 1) % 4
        faces.extend(((i, j, j + 4), (i, j + 4, i + 4)))
    return points, np.asarray(faces)


class Sections(unittest.TestCase):
    def test_rotated_span_ignores_adjacent_closed_surface(self):
        a, faces = tube(1)
        b, other = tube(2, offset=5)
        turn = Quaternion(Vector((1, 2, 3)), 1.1)
        points = np.asarray([tuple(turn @ Vector(v)) for v in np.concatenate((a, b))])
        center, axis = turn @ Vector((0, 0, 1)), turn @ Vector((0, 0, 1))
        weights = [{"limb": 1.0}] * len(a) + [{"neighbor": 1.0}] * len(b)
        section = measure(points, np.concatenate((faces, other + len(a))), center, axis, 1e-6, weights)
        self.assertEqual(section["closed_contours"], 2)
        self.assertEqual(section["enclosing_contours"], 1)
        self.assertAlmostEqual(section["tape_girth"], 8, places=5)
        self.assertAlmostEqual(section["contour_perimeter"], 8, places=5)
        self.assertEqual(section["skin_weights"], {"limb": 1.0})

    def test_open_surface_does_not_get_closed_by_the_tape(self):
        points, faces = tube(1, sides=3)
        section = measure(points, faces, Vector((0, 0, 1)), Vector((0, 0, 1)), 1e-6)
        self.assertEqual(section["status"], "no_closed_contour_around_axis")
        self.assertEqual(section["open_contours"], 1)
        self.assertNotIn("tape_girth", section)

    def test_nested_layers_require_a_surface_choice(self):
        a, faces = tube(1)
        b, other = tube(2)
        section = measure(np.concatenate((a, b)), np.concatenate((faces, other + len(a))),
                          Vector((0, 0, 1)), Vector((0, 0, 1)), 1e-6)
        self.assertEqual(section["status"], "ambiguous")
        self.assertNotIn("tape_girth", section)


if __name__ == "__main__":
    result = unittest.TextTestRunner().run(unittest.defaultTestLoader.loadTestsFromTestCase(Sections))
    if not result.wasSuccessful():
        raise RuntimeError("body study tests failed")
