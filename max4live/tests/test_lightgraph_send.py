"""Offline checks of the Lightgraph Send detector (python -m unittest discover tests).

Runs the device's GenExpr in m4l.genexpr.Simulator on synthetic drums and checks that each band
fires on the right instrument, with sensible velocities, and that envelopes stay in 0..1.
"""

import math
import random
import sys
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT))
sys.path.insert(0, str(ROOT / "devices_src"))

from m4l import genexpr  # noqa: E402
import lightgraph_send  # noqa: E402

SR = 32000


def kick(n):
    """60 Hz sine with a fast pitch drop and 120 ms decay."""
    out, ph = [], 0.0
    for i in range(n):
        t = i / SR
        f = 60 + 90 * math.exp(-t / 0.02)
        ph += 2 * math.pi * f / SR
        out.append(0.9 * math.sin(ph) * math.exp(-t / 0.12))
    return out


def hat(n, seed=3):
    """White noise, differentiated (tilts it bright), 25 ms decay."""
    rng, prev, out = random.Random(seed), 0.0, []
    for i in range(n):
        w = rng.uniform(-1, 1)
        out.append(0.5 * (w - prev) * math.exp(-i / SR / 0.025))
        prev = w
    return out


def clap(n, seed=5):
    """Noise through a crude 1.5 kHz resonator, 60 ms decay."""
    rng, y1, y2, out = random.Random(seed), 0.0, 0.0, []
    w = 2 * math.pi * 1500 / SR
    r = 0.97
    for i in range(n):
        x = rng.uniform(-1, 1)
        y = x + 2 * r * math.cos(w) * y1 - r * r * y2
        y2, y1 = y1, y
        out.append(0.04 * y * math.exp(-i / SR / 0.06))
    return out


def place(events, total):
    buf = [0.0] * total
    for start, sig in events:
        for i, v in enumerate(sig):
            if start + i < total:
                buf[start + i] += v
    return buf


def run(buf):
    sim = genexpr.Simulator(lightgraph_send.detector_code(), samplerate=SR)
    outs = sim.run([buf, buf])
    hits = {}
    for band, idx in (("low", 0), ("mid", 1), ("high", 2)):
        times = [i for i, v in enumerate(outs[idx]) if v > 0.5]
        hits[band] = [(t, outs[3 + idx][t]) for t in times]
    return hits, outs


class DetectorTest(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        n = int(SR * 0.3)
        q = SR // 4  # a hit every 250 ms
        cls.kick_hits, cls.kick_outs = run(place([(q * k, kick(n)) for k in range(4)], SR + n))
        cls.hat_hits, _ = run(place([(q * k, hat(n)) for k in range(4)], SR + n))
        cls.clap_hits, _ = run(place([(q * k, clap(n)) for k in range(4)], SR + n))

    def test_kicks_fire_low_band_once_each(self):
        self.assertEqual(len(self.kick_hits["low"]), 4, self.kick_hits["low"])
        for _, vel in self.kick_hits["low"]:
            self.assertGreater(vel, 0.5)

    def test_kicks_do_not_fire_high_band(self):
        self.assertEqual(self.kick_hits["high"], [])

    def test_hats_fire_high_band_not_low(self):
        self.assertEqual(len(self.hat_hits["high"]), 4, self.hat_hits["high"])
        self.assertEqual(self.hat_hits["low"], [])

    def test_claps_fire_mid_band(self):
        self.assertEqual(len(self.clap_hits["mid"]), 4, self.clap_hits["mid"])

    def test_hits_land_within_10ms_of_onset(self):
        q = SR // 4
        for k, (t, _) in enumerate(self.kick_hits["low"]):
            self.assertLess(t - q * k, SR * 0.010)

    def test_envelopes_stay_in_range(self):
        for idx in range(6, 10):
            sig = self.kick_outs[idx]
            self.assertTrue(all(0.0 <= v <= 1.0 and math.isfinite(v) for v in sig))
        self.assertGreater(max(self.kick_outs[6]), 0.5)


class LintTest(unittest.TestCase):
    def test_detector_lints_clean(self):
        issues = genexpr.lint(lightgraph_send.detector_code())
        self.assertEqual([str(i) for i in issues], [])


if __name__ == "__main__":
    unittest.main()
