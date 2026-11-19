"""python -m unittest discover tests"""

import json
import struct
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))

from m4l import amxd, genexpr, objects  # noqa: E402
from m4l.patch import Patch, PatchError  # noqa: E402
from m4l.validate import validate  # noqa: E402


def errors(patch, devtype):
    return [i.msg for i in validate(patch, devtype) if i.level == "error"]


def warnings(patch, devtype):
    return [i.msg for i in validate(patch, devtype) if i.level == "warning"]


def passthrough():
    p = Patch("audio", width=100)
    a, b = p.obj("plugin~"), p.obj("plugout~")
    p.connect(a, 0, b, 0)
    p.connect(a, 1, b, 1)
    return p, a, b


def raw(boxes, lines):
    """A hand-written patcher, the way an agent editing JSON directly would produce one."""
    return {"patcher": {"devicewidth": 200.0, "openinpresentation": 1,
                        "boxes": [{"box": b} for b in boxes],
                        "lines": [{"patchline": {"source": s, "destination": d}} for s, d in lines]}}


def box(i, text, ins, outs, types=None):
    return {"id": i, "maxclass": "newobj", "text": text, "numinlets": ins, "numoutlets": outs,
            "outlettype": types if types is not None else [""] * outs, "patching_rect": [0, 0, 50, 22]}


class ObjectLookup(unittest.TestCase):
    def test_counts_follow_arguments(self):
        self.assertEqual(objects.lookup("pack 0 0 0")["ins"], 3)
        self.assertEqual(objects.lookup("unpack 0 0 0 0")["outs"], 4)
        self.assertEqual(objects.lookup("t b b f")["outlettype"], ["bang", "bang", "float"])
        self.assertEqual(objects.lookup("spray 12")["outs"], 12)
        self.assertEqual(objects.lookup("expr $f1 * $f2 + $f3")["ins"], 3)
        self.assertEqual(objects.lookup("route a b c")["outs"], 4)

    def test_unknown_object_suggests(self):
        with self.assertRaisesRegex(objects.UnknownObject, "peakamp~"):
            objects.lookup("peakamp 5")

    def test_content_defined_needs_counts(self):
        with self.assertRaises(objects.NeedsExplicitCounts):
            objects.lookup("js foo.js")


class Builder(unittest.TestCase):
    def test_connect_checks_ranges(self):
        p, a, b = passthrough()
        d = p.obj("delay 100")
        with self.assertRaises(PatchError):
            p.connect(d, 1, b, 0)  # delay has one outlet
        with self.assertRaises(PatchError):
            p.connect(a, 0, d, 2)  # and two inlets

    def test_gen_counts_from_code(self):
        p = Patch("audio", width=100)
        g = p.gen("out1 = in1 * in2; out2 = in3;")
        self.assertEqual((g.ins, g.outs), (3, 2))

    def test_v8_counts_from_code(self):
        p = Patch("midi", width=100)
        v = p.v8("inlets = 2;\noutlets = 3;\nfunction bang() {}")
        self.assertEqual((v.ins, v.outs), (2, 3))

    def test_v8ui_is_embedded(self):
        p, a, b = passthrough()
        ui = p.v8ui("inlets = 2;\noutlets = 3;\nfunction paint() {}", pres=[0, 0, 100, 40])
        self.assertEqual((ui.ins, ui.outs), (2, 3))
        self.assertEqual(ui.data["textfile"]["embed"], 1)
        self.assertIn("function paint", ui.data["textfile"]["text"])
        self.assertEqual(validate(p.to_json(), "audio"), [])
        del ui.data["textfile"]
        self.assertTrue(any("not embedded" in w for w in warnings(p.to_json(), "audio")))

    def test_amxd_round_trip(self):
        p, _, _ = passthrough()
        with tempfile.TemporaryDirectory() as d:
            path = Path(d) / "x.amxd"
            amxd.write(path, p.to_json(), "audio")
            data = path.read_bytes()
            self.assertEqual(data[:12], b"ampf" + struct.pack("<I", 4) + b"aaaa")
            devtype, patcher, frozen = amxd.read(path)
            self.assertEqual((devtype, frozen), ("audio", {}))
            self.assertEqual(patcher, p.to_json())

    def test_clean_device_has_no_issues(self):
        p, _, _ = passthrough()
        self.assertEqual(validate(p.to_json(), "audio"), [])

    def spectral(self):
        p = Patch("audio", width=100, latency=1024)
        a, b = p.obj("plugin~"), p.obj("plugout~")
        f = p.pfft("t", "out1 = in1 * 0.5;\nout2 = in2 * 0.5;\n", size=1024, ffts=1, outs=1)
        p.connect(a, 0, f, 0)
        p.connect(f, 0, b, 0)
        p.connect(f, 0, b, 1)
        return p, f

    def test_pfft_freezes_its_patcher(self):
        p, f = self.spectral()
        self.assertEqual((f.ins, f.outs), (2, 1))  # fftin~ 1 + the message inlet
        name = f.data["text"].split()[1]
        self.assertEqual(list(p.deps), [name + ".maxpat"])
        self.assertEqual(validate(p.to_json(), "audio", deps=p.deps), [])
        with tempfile.TemporaryDirectory() as d:
            path = Path(d) / "x.amxd"
            amxd.write(path, p.to_json(), "audio", p.deps)
            devtype, patcher, frozen = amxd.read(path)
            self.assertEqual(patcher, p.to_json())
            self.assertEqual(patcher["patcher"]["latency"], 1024)
            self.assertEqual(json.loads(frozen[name + ".maxpat"]), p.deps[name + ".maxpat"])

    def test_pfft_counts_checked_against_patcher(self):
        p, f = self.spectral()
        f.data["numinlets"] = 1
        self.assertTrue(any("has 2 in/1 out" in e for e in
                            [i.msg for i in validate(p.to_json(), "audio", deps=p.deps) if i.level == "error"]))

    def window(self, rect):
        p, a, b = passthrough()
        sub = Patch("audio", 0)
        knob = sub.param("live.dial", "Deep", rect)
        tag = sub.obj("prepend deep")
        sub.connect(knob, 0, tag, 0)
        sub.connect(tag, 0, sub.obj("outlet"), 0)
        sub.connect(sub.obj("inlet"), 0, knob, 0)
        win = p.subpatch("edit", sub, window=(300, 200))
        opener = p.obj("pcontrol")
        p.connect(p.msg("open"), 0, opener, 0)
        p.connect(opener, 0, win, 0)
        p.connect(win, 0, p.obj("print"), 0)
        return p, win

    def test_window_subpatch(self):
        p, win = self.window([10, 150, 44, 44])  # below the 169 px device, inside the window
        self.assertEqual((win.ins, win.outs), (1, 1))
        pj = p.to_json()
        self.assertIn(f"{win.id}::obj-1", pj["patcher"]["parameters"])
        self.assertEqual(win.data["patcher"]["openinpresentation"], 1)
        self.assertEqual(validate(pj, "audio"), [])

    def test_window_param_outside_window(self):
        p, _ = self.window([280, 10, 44, 44])
        self.assertTrue(any("outside its 300x200 window" in e for e in errors(p.to_json(), "audio")))

    def test_window_param_names_unique_across_device(self):
        p, _ = self.window([10, 10, 44, 44])
        p.param("live.dial", "Deep", [0, 0, 40, 40], info="dup")
        self.assertTrue(any("share the long name 'Deep'" in e for e in errors(p.to_json(), "audio")))


class ValidatorCatches(unittest.TestCase):
    """Mistakes that are easy to make when writing patches as JSON."""

    def test_patchcord_to_missing_inlet(self):
        pj = raw([box("a", "plugin~", 2, 2, ["signal", "signal"]), box("b", "plugout~", 2, 2),
                  box("c", "metro 100", 2, 1, ["bang"])],
                 [(["a", 0], ["b", 0]), (["c", 0], ["b", 5])])
        self.assertTrue(any("inlet 5" in e for e in errors(pj, "audio")))

    def test_wrong_counts_are_checked_against_real_object(self):
        # The agent claims makenote has 4 outlets and wires outlet 3; makenote has 2.
        pj = raw([box("a", "plugin~", 2, 2, ["signal", "signal"]), box("b", "plugout~", 2, 2),
                  box("m", "makenote 100 100", 3, 4), box("x", "print", 1, 0)],
                 [(["a", 0], ["b", 0]), (["m", 3], ["x", 0])])
        self.assertTrue(any("outlet 3" in e for e in errors(pj, "audio")))

    def test_hallucinated_object(self):
        pj = raw([box("a", "plugin~", 2, 2, ["signal", "signal"]), box("b", "plugout~", 2, 2),
                  box("c", "lowpass~ 1000", 2, 1, ["signal"])],
                 [(["a", 0], ["c", 0]), (["c", 0], ["b", 0])])
        self.assertTrue(any("no Max object named 'lowpass~'" in e for e in errors(pj, "audio")))

    def test_signal_into_control_object(self):
        p, a, b = passthrough()
        n = p.obj("+ 1")
        p.connect(a, 0, n, 0)
        self.assertTrue(any("signal" in e for e in errors(p.to_json(), "audio")))

    def test_dac_in_m4l(self):
        p, a, b = passthrough()
        d = p.obj("dac~")
        p.connect(a, 0, d, 0)
        self.assertTrue(any("dac~" in e for e in errors(p.to_json(), "audio")))

    def test_missing_plugout(self):
        p = Patch("audio", width=100)
        p.obj("plugin~")
        self.assertTrue(any("plugout~" in e for e in errors(p.to_json(), "audio")))

    def test_duplicate_parameter_names(self):
        p, a, b = passthrough()
        for x in (0, 60):
            d = p.param("live.dial", "Gain", [x, 0, 50, 48])
            p.connect(d, 0, p.obj("print"), 0)
        self.assertTrue(any("share the long name" in e for e in errors(p.to_json(), "audio")))

    def test_initial_outside_range(self):
        p, a, b = passthrough()
        d = p.param("live.dial", "Gain", [0, 0, 50, 48], vmin=0, vmax=1, initial=5)
        p.connect(d, 0, p.obj("print"), 0)
        self.assertTrue(any("outside range" in e for e in errors(p.to_json(), "audio")))

    def test_control_cut_off_by_device_height(self):
        p, a, b = passthrough()
        d = p.param("live.dial", "Gain", [0, 140, 50, 48])
        p.connect(d, 0, p.obj("print"), 0)
        self.assertTrue(any("169px" in e for e in errors(p.to_json(), "audio")))

    def test_fan_out_warns(self):
        p, a, b = passthrough()
        d = p.param("live.dial", "Gain", [0, 0, 50, 48])
        p.connect(d, 0, p.obj("print"), 0)
        p.connect(d, 0, p.obj("print"), 0)
        self.assertTrue(any("fans out" in w for w in warnings(p.to_json(), "audio")))

    def test_cold_inlet_only_warns(self):
        p, a, b = passthrough()
        d = p.param("live.dial", "Gain", [0, 0, 50, 48])
        f = p.obj("f")
        p.connect(d, 0, f, 1)
        p.connect(f, 0, p.obj("print"), 0)
        self.assertTrue(any("cold" in w for w in warnings(p.to_json(), "audio")))


class GenExprChecks(unittest.TestCase):
    def msgs(self, code, **kw):
        return " | ".join(i.msg for i in genexpr.lint(code, **kw))

    def test_function_after_declaration(self):
        self.assertIn("defined after", self.msgs("Param a(1);\nf(x) {\n return x;\n}\nout1 = f(a);"))
        self.assertEqual(self.msgs("f(x) {\n return x;\n}\nParam a(1);\nout1 = f(a);"), "")

    def test_operator_as_variable(self):
        self.assertIn("'mix' is a gen operator", self.msgs("mix = in1;\nout1 = mix;"))

    def test_peek_in_else_if(self):
        code = "Data d(4, 1);\nif (in1 > 0) {\n out1 = 1;\n} else if (peek(d, 0, 0) > 0) {\n out1 = 2;\n}"
        self.assertIn("else if", self.msgs(code))

    def test_samplerate_alias(self):
        self.assertIn("samplerate", self.msgs("sr = samplerate;\nout1 = in1 / sr;"))

    def test_rate_function_in_block(self):
        # Shatter 2 (2026-10-26): this exact shape fails in Live with "assertion failed".
        fn = "coef(ms) {\n return exp(-1 / max(mstosamps(ms), 1));\n}\nData d(4, 1);\nParam decay(4);\n"
        self.assertIn("sample rate", self.msgs(fn + "if (in1 > 0) {\n poke(d, coef(decay * 1000), 0, 0);\n}\nout1 = 0;"))
        # These compile in Live: constant argument in a block, computed argument at the top level,
        # and a function that doesn't touch the sample rate.
        self.assertEqual(self.msgs(fn + "x = 0;\nif (in1 > 0) {\n x = coef(10);\n}\nout1 = x;"), "")
        self.assertEqual(self.msgs(fn + "c = coef(decay * 1000);\nif (in1 > 0) {\n poke(d, c, 0, 0);\n}\nout1 = c;"), "")
        self.assertEqual(self.msgs("u(x) {\n return clamp(x, 0, 1);\n}\nData d(4, 1);\n"
                                   "if (in1 > 0) {\n poke(d, u(in1), 0, 0);\n}\nout1 = 0;"), "")

    def test_ternary_peek_only_strict(self):
        code = "Data d(4, 1);\nout1 = in1 > 0 ? peek(d, 0, 0) : 0;"
        self.assertEqual(self.msgs(code), "")
        self.assertIn("?:", self.msgs(code, strict=True))

    def test_lint_error_fails_validation(self):
        p, a, b = passthrough()
        g = p.gen("ln = in1 * 2;\nout1 = ln;")
        p.connect(a, 0, g, 0)
        self.assertTrue(any("gen operator" in e for e in errors(p.to_json(), "audio")))

    def test_simulator_history_and_data(self):
        sim = genexpr.Simulator("Param gain(2);\nHistory acc(0);\nData d(8, 1);\n"
                                "acc = acc + in1;\npoke(d, acc, 3, 0);\n"
                                "out1 = peek(d, 3, 0) * gain;\nout2 = acc > 2 ? 1 : 0;", samplerate=1000)
        sim.set("gain", 3)
        o1, o2 = sim.run([[1.0, 1.0, 1.0, 1.0]])
        self.assertEqual(o1, [3.0, 6.0, 9.0, 12.0])
        self.assertEqual(o2, [0.0, 0.0, 1.0, 1.0])

    def test_simulator_functions_and_loops(self):
        sim = genexpr.Simulator("twice(x) {\n y = x * 2;\n return y;\n}\ns = 0;\n"
                                "for (i = 0; i < 4; i += 1) {\n s += twice(i);\n}\nout1 = s % 5;")
        self.assertEqual(sim.run([[0.0]])[0], [2.0])


class BuiltDevices(unittest.TestCase):
    def test_all_devices_build_clean(self):
        from m4l.build import load_modules
        for path, module in load_modules():
            for name, patch in module.devices().items():
                with self.subTest(device=name):
                    issues = validate(patch.to_json(), patch.devtype, deps=patch.deps)
                    self.assertEqual([str(i) for i in issues], [])


if __name__ == "__main__":
    unittest.main()
