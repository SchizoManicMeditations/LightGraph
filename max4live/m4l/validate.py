"""Static checks for Max for Live patchers.

    python -m m4l.validate devices/*.amxd           # check devices (exit 1 on errors)
    python -m m4l.validate --strict devices/*.amxd  # warnings fail too

Errors are things that break a device (wrong inlet counts, impossible patchcords, signal into a
control inlet, missing plugout~, parameters outside the device...). Warnings are likely bugs
(fan-out without trigger, objects only fed through cold inlets, unconnected controls...).
"""

import argparse
import json
import re
import sys
from collections import Counter, defaultdict
from pathlib import Path

from . import amxd, genexpr, objects
from .patch import DEVICE_HEIGHT

ROOT = Path(__file__).resolve().parent.parent

# Objects that are commonly used without patchcords.
STANDALONE = {"send", "receive", "send~", "receive~", "value", "pv", "buffer~", "coll", "dict",
              "table", "loadbang", "live.thisdevice", "comment", "panel", "live.comment",
              "inlet", "outlet", "in", "out", "thispatcher", "pattrstorage", "autopattr"}
# Objects whose right inlet makes them output: live.observer reports its property once it is given
# an id there (and on every change after that).
RIGHT_INLET_HOT = {"live.observer"}
# Live-only objects that replace the Max audio driver objects.
NOT_IN_M4L = {"dac~": "plugout~", "adc~": "plugin~", "ezdac~": "plugout~", "ezadc~": "plugin~"}
PARAM_CLASSES = {"live.dial", "live.slider", "live.numbox", "live.toggle", "live.button",
                 "live.text", "live.menu", "live.tab"}


class Issue:
    def __init__(self, level, msg, box=None, path=""):
        self.level, self.msg, self.box, self.path = level, msg, box, path

    def __str__(self):
        where = f"{self.path}{self.box}: " if self.box else (f"{self.path}: " if self.path else "")
        return f"{self.level.upper():7} {where}{self.msg}"


def _label(box):
    return f"{box.get('id')} [{box.get('text') or box.get('maxclass')}]"


def _cls(box):
    if box.get("maxclass") != "newobj":
        return box.get("maxclass", "")
    return objects.canonical(objects.parse_text(box.get("text", ""))[0])


def _abstractions():
    names = set()
    for folder in ("src", "abstractions"):
        for f in (ROOT / folder).glob("*.maxpat"):
            names.add(f.stem)
    return names


def check_patcher(patcher, issues, path="", abstractions=frozenset()):
    """Box- and patchcord-level checks; recurses into subpatchers."""
    boxes = {}
    for entry in patcher.get("boxes", []):
        box = entry.get("box", {})
        bid = box.get("id")
        if bid in boxes:
            issues.append(Issue("error", f"duplicate box id {bid}", path=path))
        boxes[bid] = box

    # What each box *really* has, according to the object database.
    real = {}
    for bid, box in boxes.items():
        label = _label(box)
        ins, outs = box.get("numinlets"), box.get("numoutlets")
        if not isinstance(ins, int) or not isinstance(outs, int):
            issues.append(Issue("error", "missing numinlets/numoutlets", label, path))
            continue
        types = box.get("outlettype", [])
        if outs and len(types) != outs:
            issues.append(Issue("warning", f"outlettype lists {len(types)} types for {outs} outlets", label, path))
        real[bid] = (ins, outs)

        if box.get("maxclass") != "newobj":
            continue
        text = box.get("text", "")
        raw = objects.parse_text(text)[0]
        cls = objects.canonical(raw)
        if cls in NOT_IN_M4L:
            issues.append(Issue("error", f"{cls} does not work in Max for Live; use {NOT_IN_M4L[cls]}", label, path))
        # A number typed into an object box becomes an int or float object.
        if raw in abstractions or raw.endswith((".maxpat", ".js")) or re.fullmatch(r"-?\d+\.?\d*", raw):
            continue
        try:
            info = objects.lookup(text)
        except objects.UnknownObject as e:
            issues.append(Issue("error", str(e), label, path))
            continue
        except objects.NeedsExplicitCounts:
            continue
        if (info["ins"], info["outs"]) != (ins, outs):
            # Max rebuilds every box from its text on load, so stale counts are harmless in
            # themselves (older Max versions saved fewer ports for some objects). Patchcords are
            # checked against the real counts below, which is where wrong counts actually bite.
            issues.append(Issue("warning", f"box says {ins} in/{outs} out but '{cls}' has "
                                           f"{info['ins']} in/{info['outs']} out ({info['confidence']})", label, path))
            if info["confidence"] in ("exact", "model"):
                real[bid] = (info["ins"], info["outs"])

    # Patchcords.
    seen = Counter()
    fanout = defaultdict(list)
    hot_fed, cold_fed, connected = set(), set(), set()
    for entry in patcher.get("lines", []):
        line = entry.get("patchline", {})
        try:
            (src, outlet), (dst, inlet) = line["source"], line["destination"]
        except (KeyError, ValueError):
            issues.append(Issue("error", f"malformed patchline {line}", path=path))
            continue
        seen[(src, outlet, dst, inlet)] += 1
        if src not in boxes or dst not in boxes:
            issues.append(Issue("error", f"patchline {src}:{outlet} -> {dst}:{inlet} references a missing box", path=path))
            continue
        sbox, dbox = boxes[src], boxes[dst]
        connected.update((src, dst))
        if src in real and not (0 <= outlet < real[src][1]):
            issues.append(Issue("error", f"patchline uses outlet {outlet}, box has {real[src][1]}", _label(sbox), path))
            continue
        if dst in real and not (0 <= inlet < real[dst][0]):
            issues.append(Issue("error", f"patchline into inlet {inlet}, box has {real[dst][0]}", _label(dbox), path))
            continue
        (hot_fed if inlet == 0 else cold_fed).add(dst)
        types = sbox.get("outlettype", [])
        # An [inlet] carries whatever the parent patches into it, signals and messages alike.
        is_signal = outlet < len(types) and objects.outlet_is_signal(types[outlet]) \
            and _cls(sbox) != "inlet"
        if is_signal:
            accepts = _accepts_signal(dbox, inlet)
            if accepts is False:
                issues.append(Issue("error", f"signal from {_label(sbox)} into inlet {inlet}, which does not take "
                                             f"signals (use snapshot~/peakamp~ to get numbers)", _label(dbox), path))
        else:
            fanout[(src, outlet)].append(dst)

    for key, n in seen.items():
        if n > 1:
            issues.append(Issue("warning", f"patchline {key[0]}:{key[1]} -> {key[2]}:{key[3]} is duplicated", path=path))

    for (src, outlet), dsts in fanout.items():
        if len(dsts) > 1 and _cls(boxes[src]) != "trigger":
            targets = ", ".join(_label(boxes[d]) for d in dsts)
            issues.append(Issue("warning", f"outlet {outlet} fans out to {len(dsts)} boxes ({targets}); firing order "
                                           f"depends on screen position - use a trigger", _label(boxes[src]), path))

    for bid, box in boxes.items():
        cls = _cls(box)
        if box.get("maxclass") == "newobj" and bid in cold_fed and bid not in hot_fed \
                and not cls.endswith("~") and cls not in RIGHT_INLET_HOT and real.get(bid, (0, 0))[1] > 0:
            issues.append(Issue("warning", "only its cold (right) inlets are connected, so it never outputs",
                                _label(box), path))
        if bid not in connected and box.get("maxclass") in ("newobj", "message") and cls not in STANDALONE:
            issues.append(Issue("warning", "not connected to anything", _label(box), path))
        embedded = box.get("textfile", {}).get("embed") == 1
        if cls in ("js", "v8", "jsui", "node.script") and not embedded:
            issues.append(Issue("warning", "references an external file that must be frozen into the device; "
                                           "prefer v8.codebox (Patch.v8) so the code lives in the .amxd", _label(box), path))
        if box.get("maxclass") in ("jsui", "v8ui") and not embedded:
            issues.append(Issue("warning", "drawing script is not embedded (textfile.embed); the device needs the "
                                           "file next to it - use Patch.v8ui", _label(box), path))

    # Recurse.
    for bid, box in boxes.items():
        sub = box.get("patcher")
        if not isinstance(sub, dict):
            continue
        ns = sub.get("classnamespace", "box")
        if ns == "dsp.gen" or box.get("text", "").startswith("gen~"):
            check_gen(box, sub, issues, path + _label(box) + " > ")
        elif ns == "box":
            check_patcher(sub, issues, path + _label(box) + " > ", abstractions)


def _accepts_signal(box, inlet):
    if box.get("maxclass") == "newobj":
        return objects.inlet_accepts_signal(objects.parse_text(box.get("text", ""))[0], inlet)
    mc = box.get("maxclass", "")
    if mc.endswith("~"):
        return True
    if mc in ("outlet", "inlet", "bpatcher", "codebox", "v8.codebox"):
        return None
    return False


def check_gen(box, sub, issues, path):
    import re
    ins = outs = 0
    for entry in sub.get("boxes", []):
        b = entry["box"]
        m = re.fullmatch(r"(in|out) (\d+).*", b.get("text", ""))
        if m:
            n = int(m.group(2))
            if m.group(1) == "in":
                ins = max(ins, n)
            else:
                outs = max(outs, n)
    for entry in sub.get("boxes", []):
        code = entry["box"].get("code")
        if entry["box"].get("maxclass") == "codebox" and code:
            for problem in genexpr.lint(code):
                if problem.msg.startswith("cannot parse"):
                    issues.append(Issue("warning", f"GenExpr not checked ({problem.msg})", path=path))
                else:
                    issues.append(Issue("error", f"GenExpr {problem} (gen~ won't compile in Live)", path=path))
    if box.get("numoutlets") != outs:
        issues.append(Issue("error", f"gen~ box has {box.get('numoutlets')} outlets but its patcher has {outs} outs", path=path))
    if box.get("numinlets") != max(ins, 1):
        issues.append(Issue("error", f"gen~ box has {box.get('numinlets')} inlets but its patcher has {ins} ins", path=path))


def check_device(patcher, devtype, issues):
    """Device-level checks: audio/MIDI I/O, Live parameters, presentation layout."""
    boxes = [e["box"] for e in patcher.get("boxes", [])]
    lines = [e["patchline"] for e in patcher.get("lines", [])]
    classes = Counter(_cls(b) for b in boxes)
    by_id = {b.get("id"): b for b in boxes}

    def need(cls, why, level="error"):
        if not classes[cls]:
            issues.append(Issue(level, f"{devtype} device has no {cls}: {why}"))

    if devtype in ("audio", "instrument"):
        need("plugout~", "the device outputs no audio (silence in Live)")
        for b in boxes:
            if _cls(b) == "plugout~" and not any(l["destination"][0] == b["id"] for l in lines):
                issues.append(Issue("error", "plugout~ has nothing connected, the device outputs silence", _label(b)))
    if devtype == "audio":
        need("plugin~", "the device ignores its audio input", "warning")
    if devtype == "midi":
        need("midiout", "MIDI stops at this device unless it outputs MIDI", "warning")
        need("midiin", "incoming MIDI is discarded", "warning")
    if devtype == "instrument" and not (classes["midiin"] or classes["notein"] or classes["midiparse"]):
        issues.append(Issue("warning", "instrument has no midiin/notein: it cannot be played"))
    if devtype in ("midi_generator", "midi_transformation"):
        need("live.miditool.in", "MIDI Tools receive notes from live.miditool.in")
        need("live.miditool.out", "MIDI Tools return notes through live.miditool.out")

    if (classes["live.object"] or classes["live.path"] or classes["live.observer"]) and classes["loadbang"]:
        issues.append(Issue("warning", "loadbang fires before the Live API is ready; trigger live.path/live.object "
                                       "from live.thisdevice instead"))

    # Parameters, including those in subpatchers (a pop-out window's controls belong to the device).
    names = Counter()
    for b, wired, path, window in _param_scopes(patcher):
        mc = b.get("maxclass")
        if mc not in PARAM_CLASSES:
            continue
        label = path + _label(b)
        if not b.get("parameter_enable", 1):
            continue
        v = b.get("saved_attribute_attributes", {}).get("valueof", {})
        if not v:
            issues.append(Issue("warning", "live.* object without parameter settings (saved_attribute_attributes.valueof)", label))
            continue
        name = v.get("parameter_longname", "")
        if not name:
            issues.append(Issue("error", "parameter has no parameter_longname", label))
        names[name] += 1
        ptype = v.get("parameter_type", 0)
        if ptype == 2:
            enum = v.get("parameter_enum", [])
            if mc in ("live.menu", "live.tab") and not enum:
                issues.append(Issue("error", "enum parameter with no parameter_enum entries", label))
            lo, hi = 0.0, float(v.get("parameter_mmax", max(len(enum) - 1, 0)))
        else:
            lo, hi = float(v.get("parameter_mmin", 0.0)), float(v.get("parameter_mmax", 127.0))
            if lo >= hi:
                issues.append(Issue("error", f"parameter range is empty ({lo} .. {hi})", label))
            if ptype == 1 and hi - lo > 255:
                issues.append(Issue("warning", f"int parameter range {lo:g} .. {hi:g} has more than 256 steps; "
                                             f"Live clamps it to {lo:g} .. {lo + 255:g} (use a float "
                                             f"parameter, rounded with [i], instead)", label))
        init = v.get("parameter_initial")
        if v.get("parameter_initial_enable") and init:
            try:
                val = float(init[0])
            except (TypeError, ValueError):
                val = None
            if val is not None and not (min(lo, hi) <= val <= max(lo, hi)):
                issues.append(Issue("error", f"initial value {val} outside range {lo} .. {hi}", label))
        if b.get("id") not in wired:
            issues.append(Issue("warning", "parameter is not connected to anything, so it does nothing", label))
        if not b.get("presentation"):
            issues.append(Issue("warning", "parameter is not in presentation view, users can't see it in Live", label))
        elif window and b.get("presentation_rect"):
            x, y, w, h = b["presentation_rect"]
            if x < 0 or y < 0 or x + w > window[0] + 0.5 or y + h > window[1] + 0.5:
                issues.append(Issue("error", f"presentation rect {b['presentation_rect']} is outside its "
                                             f"{window[0]:g}x{window[1]:g} window", label))
    for name, n in names.items():
        if name and n > 1:
            issues.append(Issue("error", f"{n} parameters share the long name '{name}' (Live needs unique names)"))

    # Presentation layout.
    width = float(patcher.get("devicewidth", 0.0))
    shown = [b for b in boxes if b.get("presentation") and b.get("presentation_rect")]
    if shown and not patcher.get("openinpresentation"):
        issues.append(Issue("warning", "boxes are in presentation but openinpresentation is 0, Live will show the patch view"))
    if shown and width <= 0:
        issues.append(Issue("warning", "devicewidth is 0, so Live sizes the device to the whole presentation"))
    for b in shown:
        x, y, w, h = b["presentation_rect"]
        if b.get("hidden") or y >= DEVICE_HEIGHT or (width > 0 and x >= width):
            continue  # parked out of view on purpose
        if y < 0 or y + h > DEVICE_HEIGHT + 0.5:
            issues.append(Issue("error", f"presentation rect y={y} h={h} is cut off by the {DEVICE_HEIGHT}px device height", _label(b)))
        if x < 0 or (width > 0 and x + w > width + 0.5):
            issues.append(Issue("error", f"presentation rect x={x} w={w} is cut off by the {width:g}px device width", _label(b)))
    decorative = ("comment", "live.comment", "panel", "live.line", "fpic", "live.drop", "jsui", "v8ui")
    controls = [b for b in shown if b.get("maxclass") not in decorative
                and not b.get("hidden") and not b.get("background")]
    for i, a in enumerate(controls):
        for b in controls[i + 1:]:
            if _overlap(a["presentation_rect"], b["presentation_rect"]):
                issues.append(Issue("warning", f"overlaps {_label(b)} in presentation", _label(a)))


def _param_scopes(patcher, path="", window=None):
    """(box, ids wired in its patcher, path, window size or None) for the device and every plain
    subpatcher in it (not gen~ or pfft~ insides). window is (w, h) for a pop-out subpatcher."""
    lines = [e["patchline"] for e in patcher.get("lines", [])]
    wired = {l["source"][0] for l in lines} | {l["destination"][0] for l in lines}
    for entry in patcher.get("boxes", []):
        b = entry.get("box", {})
        yield b, wired, path, window
        sub = b.get("patcher")
        if isinstance(sub, dict) and sub.get("classnamespace", "box") == "box" \
                and not b.get("text", "").startswith("gen~"):
            rect = sub.get("rect")
            win = (rect[2], rect[3]) if sub.get("openinpresentation") and rect else None
            yield from _param_scopes(sub, path + _label(b) + " > ", win)


def _overlap(a, b, tolerance=1.0):
    ax, ay, aw, ah = a
    bx, by, bw, bh = b
    return ax + aw - tolerance > bx and bx + bw - tolerance > ax and ay + ah - tolerance > by and by + bh - tolerance > ay


def check_pfft(patcher, deps, issues):
    """pfft~ boxes against their frozen patchers: the patcher must exist and the box's inlet and
    outlet counts must match its fftin~/in and fftout~/out numbers."""
    import re
    for entry in patcher.get("boxes", []):
        box = entry.get("box", {})
        cls, args, _ = objects.parse_text(box.get("text", "")) if box.get("maxclass") == "newobj" else ("", [], {})
        if cls == "patcher" or isinstance(box.get("patcher"), dict):
            check_pfft(box.get("patcher", {}), deps, issues)
        if cls != "pfft~" or not args:
            continue
        name = args[0] if args[0].endswith(".maxpat") else args[0] + ".maxpat"
        sub = deps.get(name)
        if sub is None:
            continue  # loaded from Max's search path (an external file)
        ins = outs = 0
        for e in sub.get("patcher", sub).get("boxes", []):
            m = re.fullmatch(r"(fftin~|in|fftout~|out) (\d+).*", e.get("box", {}).get("text", ""))
            if m:
                n = int(m.group(2))
                if m.group(1) in ("fftin~", "in"):
                    ins = max(ins, n)
                else:
                    outs = max(outs, n)
        if (box.get("numinlets"), box.get("numoutlets")) != (max(ins, 1), outs):
            issues.append(Issue("error", f"box has {box.get('numinlets')} in/{box.get('numoutlets')} out but "
                                         f"{name} has {ins} in/{outs} out", _label(box)))


def validate(patch_json, devtype=None, deps=None):
    """deps: frozen dependencies {"name.maxpat": patcher json}; each is checked as a patcher."""
    issues = []
    patcher = patch_json.get("patcher", patch_json)
    abstractions = frozenset(_abstractions()) | {Path(n).stem for n in (deps or {})}
    check_patcher(patcher, issues, abstractions=abstractions)
    for name, dep in (deps or {}).items():
        if name.endswith(".maxpat") and isinstance(dep, dict):
            check_patcher(dep.get("patcher", dep), issues, f"{name} > ", abstractions)
    check_pfft(patcher, deps or {}, issues)
    if devtype:
        check_device(patcher, devtype, issues)
    order = {"error": 0, "warning": 1}
    return sorted(issues, key=lambda i: order[i.level])


def validate_file(path):
    path = Path(path)
    deps = {}
    if path.suffix == ".amxd":
        devtype, patch_json, frozen = amxd.read(path)
        for name, data in frozen.items():
            if name.endswith(".maxpat"):
                try:
                    deps[name] = json.loads(data.rstrip(b"\x00\n").decode("utf-8"))
                except (UnicodeDecodeError, json.JSONDecodeError):
                    pass
    else:
        devtype, patch_json = None, json.loads(path.read_text(encoding="utf-8"))
    return validate(patch_json, devtype, deps)


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("files", nargs="+")
    ap.add_argument("--strict", action="store_true", help="treat warnings as errors")
    ap.add_argument("-q", "--quiet", action="store_true", help="only print errors")
    args = ap.parse_args(argv)
    failed = False
    for f in args.files:
        try:
            issues = validate_file(f)
        except amxd.AmxdError as e:
            print(f"{f}\n  ERROR   cannot read device: {e}")
            failed = True
            continue
        errors = [i for i in issues if i.level == "error"]
        warnings = [i for i in issues if i.level == "warning"]
        print(f"{f}: {len(errors)} error(s), {len(warnings)} warning(s)")
        for i in issues:
            if i.level == "error" or not args.quiet:
                print(f"  {i}")
        failed |= bool(errors) or (args.strict and bool(warnings))
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
