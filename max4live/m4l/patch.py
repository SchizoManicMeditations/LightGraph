"""A small builder for Max for Live patchers.

    p = Patch("audio", width=200)
    src = p.obj("plugin~")
    gain = p.obj("*~ 0.5")
    p.connect(src, 0, gain, 0)
    ...
    p.save("My Device")          # devices/My Device.amxd + src/My Device.maxpat (validated)

Inlet/outlet counts come from m4l/objects.json, so you write the box text only. Connections are
range-checked as you make them. Boxes without x/y are laid out top-to-bottom by signal flow.
Presentation coordinates (what the user sees in Live) are always explicit: `pres=[x, y, w, h]`.
"""

import re
from pathlib import Path

from . import amxd, objects

ROOT = Path(__file__).resolve().parent.parent
DEVICE_HEIGHT = 169  # Live's device view is 169 px tall; presentation content must fit.

UNITSTYLES = {"int": 0, "float": 1, "ms": 2, "hz": 3, "db": 4, "%": 5, "pan": 6,
              "semitones": 7, "midi": 8, "custom": 9, "native": 10}


class PatchError(Exception):
    pass


class Box:
    def __init__(self, patch, data, ins, outs, outlettype):
        self.patch = patch
        self.data = data
        self.ins = ins
        self.outs = outs
        self.outlettype = outlettype

    @property
    def id(self):
        return self.data["id"]

    def __repr__(self):
        return f"<{self.id} {self.data.get('text') or self.data['maxclass']}>"


class Patch:
    def __init__(self, devtype, width, *, height=DEVICE_HEIGHT, latency=0):
        """latency: samples of delay the device adds, reported to Live for delay compensation."""
        if devtype not in amxd.TYPE_CODES:
            raise PatchError(f"devtype must be one of {sorted(amxd.TYPE_CODES)}")
        self.devtype = devtype
        self.width = width
        self.height = height
        self.latency = latency
        self.boxes = []
        self.lines = []
        self.deps = {}  # frozen dependencies: {"name.maxpat": patcher json}
        self._n = 0

    # ----------------------------------------------------------------- boxes

    def _add(self, data, ins, outs, outlettype, x, y, w, h):
        self._n += 1
        data["id"] = f"obj-{self._n}"
        data["numinlets"] = ins
        data["numoutlets"] = outs
        if outs:
            data["outlettype"] = list(outlettype)
        data["patching_rect"] = [x, y, w, h]  # x/y may be None until layout()
        box = Box(self, data, ins, outs, list(outlettype))
        self.boxes.append(box)
        return box

    def obj(self, text, x=None, y=None, *, ins=None, outs=None, outlettype=None, w=None, **attrs):
        """An object box, e.g. obj("delay 100"). Counts are looked up unless given explicitly."""
        if ins is None or outs is None:
            info = objects.lookup(text)
            ins = info["ins"] if ins is None else ins
            outs = info["outs"] if outs is None else outs
            outlettype = outlettype or info["outlettype"]
        outlettype = outlettype or [""] * outs
        if len(outlettype) != outs:
            raise PatchError(f"{text!r}: outlettype has {len(outlettype)} entries for {outs} outlets")
        data = {"maxclass": "newobj", "text": text, **attrs}
        return self._add(data, ins, outs, outlettype, x, y, w or _text_width(text), 22)

    def msg(self, text, x=None, y=None, **attrs):
        data = {"maxclass": "message", "text": text, **attrs}
        return self._add(data, 2, 1, [""], x, y, max(30, _text_width(text)), 22)

    def comment(self, text, x=None, y=None, *, pres=None, w=None, **attrs):
        data = {"maxclass": "comment", "text": text, **attrs}
        _presentation(data, pres)
        return self._add(data, 1, 0, [], x, y, w or _text_width(text), 20)

    def ui(self, maxclass, pres=None, x=None, y=None, **attrs):
        """A non-parameter UI object (button, live.meter~, live.scope~...)."""
        shape = objects.ui(maxclass)
        if shape is None:
            raise PatchError(f"unknown UI class {maxclass!r}")
        ins, outs, types = shape
        data = {"maxclass": maxclass, **attrs}
        _presentation(data, pres)
        w, h = (pres[2], pres[3]) if pres else (24, 24)
        return self._add(data, ins, outs, types, x, y, w, h)

    def param(self, maxclass, name, pres, *, vmin=0.0, vmax=1.0, initial=None, unit="float",
              ptype=None, options=None, shortname=None, info=None, x=None, y=None, **attrs):
        """A Live parameter: automatable, MIDI-mappable, saved with the Set.

        maxclass: live.dial | live.slider | live.numbox | live.toggle | live.button |
                  live.text | live.menu | live.tab
        unit:     one of UNITSTYLES (int, float, ms, hz, db, %, pan, semitones, midi...)
        ptype:    'float' | 'int' | 'enum' (inferred: options/toggles -> enum, unit int/midi -> int)
        options:  list of labels for live.menu / live.tab (and optionally live.text/toggle)
        info:     text shown in Live's Info View when hovering the control
        """
        shape = objects.ui(maxclass)
        if shape is None or not maxclass.startswith("live."):
            raise PatchError(f"{maxclass!r} is not a live.* parameter object")
        if unit not in UNITSTYLES:
            raise PatchError(f"unit must be one of {sorted(UNITSTYLES)}")
        if maxclass in ("live.toggle", "live.button", "live.text") and options is None:
            options = ["off", "on"]
        if ptype is None:
            ptype = "enum" if options else ("int" if unit in ("int", "midi") else "float")
        valueof = {
            "parameter_longname": name,
            "parameter_shortname": shortname or name,
            "parameter_type": {"float": 0, "int": 1, "enum": 2}[ptype],
            "parameter_linknames": 1,
        }
        if ptype == "enum":
            valueof["parameter_enum"] = list(options)
            valueof["parameter_mmax"] = float(len(options) - 1)
            initial = 0 if initial is None else initial
        else:
            valueof["parameter_mmin"] = float(vmin)
            valueof["parameter_mmax"] = float(vmax)
            valueof["parameter_unitstyle"] = UNITSTYLES[unit]
            initial = vmin if initial is None else initial
        valueof["parameter_initial_enable"] = 1
        valueof["parameter_initial"] = [initial]

        data = {"maxclass": maxclass, "parameter_enable": 1, "varname": name,
                "saved_attribute_attributes": {"valueof": valueof}, **attrs}
        if info:
            data["annotation"] = info
        if maxclass == "live.text":
            data.setdefault("text", shortname or name)
            data.setdefault("texton", shortname or name)
        _presentation(data, pres)
        ins, outs, types = shape
        return self._add(data, ins, outs, types, x, y, pres[2], pres[3])

    def gen(self, code, x=None, y=None, **attrs):
        """A gen~ box whose DSP is written as GenExpr in an embedded codebox.

        Inlets/outlets follow the in1..inN / out1..outN used in the code. Declare
        `Param name(default);` in the code and set it by sending "name <value>" to inlet 0.
        """
        n_in = max([int(n) for n in re.findall(r"\bin(\d+)\b", code)] + [0])
        n_out = max([int(n) for n in re.findall(r"\bout(\d+)\b", code)] + [0])
        if n_out == 0:
            raise PatchError("gen~ code must assign at least out1")
        sub = _gen_patcher(code, n_in, n_out)
        data = {"maxclass": "newobj", "text": "gen~", "patcher": sub, **attrs}
        return self._add(data, max(n_in, 1), n_out, ["signal"] * n_out, x, y, 120, 22)

    def pfft(self, name, kernel, *, size=2048, overlap=4, ffts=1, sigs=0, outs=1, sig_outs=0,
             x=None, y=None):
        """A pfft~ whose spectral patcher is a gen~ kernel (GenExpr run once per bin, in bin order).

        pfft~ inlets:  ffts spectral inputs (fftin~), then sigs plain signals (fftin~ nofft), then
                       one message inlet: send "name value" there to set the kernel's Params.
        pfft~ outlets: outs spectral outputs (fftout~), then sig_outs plain signals.
        Kernel ins:    in1/in2 = real/imag of spectral input 1, in3/in4 of input 2, ...; then the
                       bin index (0 .. size/2 - 1); then the plain signals. A kernel must read all
                       of them up to the last one it uses.
        Kernel outs:   real/imag per spectral output, then the plain signals.
        The patcher is frozen into the device, under a name that changes with its contents (Max
        caches patchers by name, so an edited kernel never loads a stale copy).
        """
        sub = Patch(self.devtype, 0)
        gen = sub.gen(kernel)
        bin_in = 2 * ffts
        for i in range(ffts):
            src = sub.obj(f"fftin~ {i + 1}")
            for k in range(2):
                if 2 * i + k < gen.ins:
                    sub.connect(src, k, gen, 2 * i + k)
            if i == 0 and bin_in < gen.ins:
                sub.connect(src, 2, gen, bin_in)
        for j in range(sigs):
            src = sub.obj(f"fftin~ {ffts + j + 1} nofft")
            if bin_in + 1 + j < gen.ins:
                sub.connect(src, 0, gen, bin_in + 1 + j)
        msgs = sub.obj(f"in {ffts + sigs + 1}")
        sub.connect(msgs, 0, gen, 0)
        if gen.outs != 2 * outs + sig_outs:
            raise PatchError(f"pfft kernel has {gen.outs} outs; {outs} spectral + {sig_outs} plain "
                             f"outputs need {2 * outs + sig_outs}")
        for i in range(outs):
            dst = sub.obj(f"fftout~ {i + 1}")
            sub.connect(gen, 2 * i, dst, 0)
            sub.connect(gen, 2 * i + 1, dst, 1)
        for j in range(sig_outs):
            dst = sub.obj(f"fftout~ {outs + j + 1} nofft")
            sub.connect(gen, 2 * outs + j, dst, 0)
        data = sub.subpatcher_json()
        import hashlib
        import json
        digest = hashlib.sha1(json.dumps(data, sort_keys=True).encode("utf-8")).hexdigest()[:8]
        fname = f"{name}_{digest}"
        self.deps[f"{fname}.maxpat"] = data
        n_out = outs + sig_outs
        return self.obj(f"pfft~ {fname} {size} {overlap}", x, y, ins=ffts + sigs + 1, outs=n_out,
                        outlettype=["signal"] * n_out)

    def subpatch(self, name, sub, *, window=None, title=None, x=None, y=None):
        """A `p name` box holding the Patch `sub` (built with Patch(self.devtype, 0)).

        Its inlets/outlets are sub's `inlet` / `outlet` boxes, numbered in the order they were
        created. window=(w, h) makes it a pop-out window that opens in presentation (open it by
        sending "open" through a pcontrol into the box); sub's parameters belong to the device
        like any other. Parameter `pres` rects in a window are checked against the window size.
        """
        ports = {"inlet": [], "outlet": []}
        for b in sub.boxes:
            if b.data.get("maxclass") == "newobj" and b.data.get("text", "").split()[:1] in (["inlet"], ["outlet"]):
                ports[b.data["text"].split()[0]].append(b)
        sub.layout()
        bottom = max([b.data["patching_rect"][1] for b in sub.boxes] + [0]) + 60
        # Max numbers inlets and outlets by their x position.
        for i, b in enumerate(ports["inlet"]):
            b.data["patching_rect"][:2] = [20.0 + 120 * i, 0.0]
        for i, b in enumerate(ports["outlet"]):
            b.data["patching_rect"][:2] = [20.0 + 120 * i, bottom]
        data = sub.subpatcher_json()["patcher"]
        if window:
            w, h = window
            data.update({"rect": [80.0, 80.0, float(w), float(h)], "openinpresentation": 1,
                         "toolbarvisible": 0, "statusbarvisible": 0, "enablehscroll": 0,
                         "enablevscroll": 0, "default_fontsize": 10.0, "default_fontname": "Arial Bold",
                         "bgcolor": [0.12, 0.12, 0.13, 1.0], "editing_bgcolor": [0.12, 0.12, 0.13, 1.0],
                         "title": title or name})
        sub_attrs = {"saved_object_attributes": {"globalpatchername": "", "tags": ""}}
        n_in, n_out = len(ports["inlet"]), len(ports["outlet"])
        box = self.obj(f"p {name}", x, y, ins=max(n_in, 1) if n_in else 0, outs=n_out,
                       outlettype=[""] * n_out, patcher=data, **sub_attrs)
        box.sub = sub
        return box

    def v8(self, code, x=None, y=None, **attrs):
        """A v8.codebox: JavaScript embedded in the device. Declare `inlets = N; outlets = M;`."""
        n_in = _js_count(code, "inlets")
        n_out = _js_count(code, "outlets")
        data = {"maxclass": "v8.codebox", "code": code, "filename": "none",
                "fontface": 0, "fontname": "<Monospaced>", "fontsize": 12.0,
                "saved_object_attributes": {"parameter_enable": 0}, **attrs}
        lines = code.count("\n") + 1
        return self._add(data, n_in, n_out, [""] * n_out, x, y, 400, min(600, 20 + 15 * lines))

    def v8ui(self, code, pres, x=None, y=None, **attrs):
        """A v8ui: JavaScript that draws (mgraphics) and takes mouse clicks, embedded in the device.
        Declare `inlets = N; outlets = M;` (defaults 1 and 1). It is a UI object, so it needs a
        `pres` rect, and it is skipped by the overlap check (put controls on top of it freely)."""
        n_in = _js_count(code, "inlets")
        n_out = _js_count(code, "outlets")
        data = {"maxclass": "v8ui", "filename": "none", "parameter_enable": 0,
                "textfile": {"text": code, "filename": "none", "flags": 0, "embed": 1, "autowatch": 1},
                **attrs}
        _presentation(data, pres)
        return self._add(data, n_in, n_out, [""] * n_out, x, y, pres[2], pres[3])

    # ------------------------------------------------------------ patchcords

    def connect(self, src, outlet, dst, inlet):
        if not (0 <= outlet < src.outs):
            raise PatchError(f"{src!r} has {src.outs} outlet(s); no outlet {outlet}")
        if not (0 <= inlet < dst.ins):
            raise PatchError(f"{dst!r} has {dst.ins} inlet(s); no inlet {inlet}")
        self.lines.append({"patchline": {"source": [src.id, outlet], "destination": [dst.id, inlet]}})

    def chain(self, *boxes):
        """connect(a, 0, b, 0), connect(b, 0, c, 0), ..."""
        for a, b in zip(boxes, boxes[1:]):
            self.connect(a, 0, b, 0)

    # --------------------------------------------------------------- output

    def layout(self):
        """Give every unplaced box a patching position: one row per depth in the signal flow."""
        depth = {b.id: 0 for b in self.boxes}
        edges = [(l["patchline"]["source"][0], l["patchline"]["destination"][0]) for l in self.lines]
        for _ in range(len(self.boxes)):  # longest-path relaxation; bounded so feedback loops end
            changed = False
            for s, d in edges:
                if depth[d] < depth[s] + 1:
                    depth[d] = depth[s] + 1
                    changed = True
            if not changed:
                break
        rows = {}
        for b in self.boxes:
            if b.data["patching_rect"][0] is None or b.data["patching_rect"][1] is None:
                rows.setdefault(depth[b.id], []).append(b)
        y = 20.0
        for d in sorted(rows):
            x, tallest = 20.0, 22.0
            for b in rows[d]:
                rect = b.data["patching_rect"]
                rect[0], rect[1] = x, y
                x += rect[2] + 20
                tallest = max(tallest, rect[3])
            y += tallest + 25

    def to_json(self):
        self.layout()
        params = self._parameters()
        return {
            "patcher": {
                "fileversion": 1,
                "appversion": {"major": 9, "minor": 0, "revision": 0,
                               "architecture": "x64", "modernui": 1},
                "classnamespace": "box",
                "rect": [100.0, 100.0, 1000.0, 700.0],
                "openrect": [0.0, 0.0, float(self.width), float(self.height)],
                "openinpresentation": 1,
                "default_fontsize": 10.0,
                "default_fontface": 0,
                "default_fontname": "Arial Bold",
                "gridonopen": 1,
                "gridsize": [8.0, 8.0],
                "devicewidth": float(self.width),
                "boxes": [{"box": b.data} for b in self.boxes],
                "lines": self.lines,
                "parameters": params,
                "dependency_cache": [{"name": dep, "type": "JSON", "implicit": 1} for dep in self.deps],
                "latency": self.latency,
                "is_mpe": 0,
            }
        }

    def _parameters(self, prefix=""):
        """Every Live parameter, including those in subpatchers ("outer::inner" ids, as Max saves)."""
        params = {}
        for b in self.boxes:
            valueof = b.data.get("saved_attribute_attributes", {}).get("valueof", {})
            if b.data.get("parameter_enable") and "parameter_shortname" in valueof:
                params[prefix + b.id] = [b.data["varname"], valueof["parameter_shortname"], 0]
            if hasattr(b, "sub"):
                params.update(b.sub._parameters(f"{prefix}{b.id}::"))
        return params

    def subpatcher_json(self):
        """This patch as a plain patcher (no device settings), e.g. the inside of a pfft~."""
        self.layout()
        return {
            "patcher": {
                "fileversion": 1,
                "appversion": {"major": 9, "minor": 0, "revision": 0,
                               "architecture": "x64", "modernui": 1},
                "classnamespace": "box",
                "rect": [100.0, 100.0, 800.0, 600.0],
                "default_fontsize": 12.0,
                "default_fontface": 0,
                "default_fontname": "Arial",
                "boxes": [{"box": b.data} for b in self.boxes],
                "lines": self.lines,
            }
        }

    def save(self, name, *, validate=True):
        """Write devices/<name>.amxd and src/<name>.maxpat (frozen dependencies go to
        src/frozen/<name>/). Raises if validation finds errors."""
        from . import validate as v
        patcher = self.to_json()
        if validate:
            issues = v.validate(patcher, self.devtype, deps=self.deps)
            errors = [i for i in issues if i.level == "error"]
            for i in issues:
                print(f"  {name}: {i}")
            if errors:
                raise PatchError(f"{name}: {len(errors)} validation error(s); device not written")
        amxd.write(ROOT / "devices" / f"{name}.amxd", patcher, self.devtype, self.deps)
        import json
        (ROOT / "src").mkdir(exist_ok=True)
        (ROOT / "src" / f"{name}.maxpat").write_text(json.dumps(patcher, indent=1), encoding="utf-8")
        frozen = ROOT / "src" / "frozen" / name
        if frozen.exists():
            for old in frozen.glob("*.maxpat"):
                old.unlink()
        for dep, data in self.deps.items():
            frozen.mkdir(parents=True, exist_ok=True)
            (frozen / dep).write_text(json.dumps(data, indent=1), encoding="utf-8")
        return patcher


def _text_width(text):
    return float(max(40, 6 * len(text) + 14))


def _presentation(data, pres):
    if pres is not None:
        if len(pres) != 4:
            raise PatchError("pres must be [x, y, width, height]")
        data["presentation"] = 1
        data["presentation_rect"] = [float(v) for v in pres]


def _js_count(code, name):
    m = re.search(rf"\b{name}\s*=\s*(\d+)", code)
    return int(m.group(1)) if m else 1


def _gen_patcher(code, n_in, n_out):
    boxes, lines = [], []
    code_id = "obj-codebox"
    boxes.append({"box": {
        "id": code_id, "maxclass": "codebox", "code": code,
        "fontface": 0, "fontname": "<Monospaced>", "fontsize": 12.0,
        "numinlets": n_in, "numoutlets": n_out, "outlettype": [""] * n_out,
        "patching_rect": [20.0, 60.0, 500.0, 300.0],
    }})
    for i in range(1, n_in + 1):
        boxes.append({"box": {"id": f"obj-in{i}", "maxclass": "newobj", "text": f"in {i}",
                              "numinlets": 0, "numoutlets": 1, "outlettype": [""],
                              "patching_rect": [20.0 + 60 * (i - 1), 20.0, 30.0, 22.0]}})
        lines.append({"patchline": {"source": [f"obj-in{i}", 0], "destination": [code_id, i - 1]}})
    for i in range(1, n_out + 1):
        boxes.append({"box": {"id": f"obj-out{i}", "maxclass": "newobj", "text": f"out {i}",
                              "numinlets": 1, "numoutlets": 0,
                              "patching_rect": [20.0 + 60 * (i - 1), 380.0, 37.0, 22.0]}})
        lines.append({"patchline": {"source": [code_id, i - 1], "destination": [f"obj-out{i}", 0]}})
    return {
        "fileversion": 1,
        "appversion": {"major": 9, "minor": 0, "revision": 0, "architecture": "x64", "modernui": 1},
        "classnamespace": "dsp.gen",
        "rect": [100.0, 100.0, 600.0, 450.0],
        "boxes": boxes,
        "lines": lines,
    }
