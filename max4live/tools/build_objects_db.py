"""Builds m4l/objects.json: which Max objects exist and how many inlets/outlets they have.

    python tools/build_objects_db.py [MAX_RESOURCES_DIR ...]

Sources (defaults to the Max bundled with any installed Ableton Live):
  - refpages (*.maxref.xml): the authoritative list of object names, digests and default
    inlet/outlet counts.
  - every *.maxpat / *.maxhelp / unencrypted *.amxd: real saved boxes, which record the
    counts and outlet types Max actually instantiated for a given argument list.

Counts often depend on arguments (pack 0 0 0 has 3 inlets, spray 12 has 12 outlets), so per
class we fit "count = x + k" where x is 0, the number of arguments, or the value of the first or
second argument, accepting a model when 85% of observed boxes agree. Boxes are also grouped by
argument-type signature as a fallback. Max 8+ patches take precedence over older ones, because
some objects gained ports over time.
"""

import collections
import glob
import json
import sys
import xml.etree.ElementTree as ET
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT))

from m4l import amxd  # noqa: E402
from m4l.objects import ALIASES, parse_text, signature  # noqa: E402


def default_sources():
    found = []
    for pattern in ("C:/ProgramData/Ableton/*/Resources/Max",
                    "C:/Program Files/Cycling '74/Max */resources",
                    "C:/Program Files/Cycling '74/Max */examples",
                    "/Applications/Ableton Live*.app/Contents/App-Resources/Max/Max.app/Contents/Resources/C74",
                    "/Applications/Max.app/Contents/Resources/C74"):
        found += glob.glob(pattern)
    return [Path(p) for p in found]


def read_refpage(path):
    try:
        root = ET.parse(path).getroot()
    except ET.ParseError:
        return None
    if root.tag != "c74object":
        return None
    digest = (root.findtext("digest") or "").strip()
    inlets = [i.get("type", "") for i in root.iter("inlet")]
    outlets = [o.get("type", "") for o in root.iter("outlet")]
    return {
        "module": root.get("module", ""),
        "digest": " ".join(digest.split()),
        "inlets": inlets,
        "outlets": outlets,
    }


def app_version(patcher):
    v = patcher.get("appversion", {})
    return (v.get("major", 0), v.get("minor", 0), v.get("revision", 0))


def walk_boxes(patcher, namespace="box"):
    """Yield (namespace, box) for every box, recursing into subpatchers."""
    ns = patcher.get("classnamespace", namespace)
    for entry in patcher.get("boxes", []):
        box = entry.get("box", {})
        yield ns, box
        sub = box.get("patcher")
        if isinstance(sub, dict):
            child_ns = sub.get("classnamespace")
            if child_ns is None:
                text = box.get("text", "")
                child_ns = "dsp.gen" if text.startswith(("gen~", "gen ")) else ns
            yield from walk_boxes(sub, child_ns)


def load_patch(path):
    try:
        if path.suffix == ".amxd":
            return amxd.read(path)[1]
        return json.loads(path.read_text(encoding="utf-8"))
    except Exception:
        return None


MODEL_KINDS = ("const", "nargs", "arg0", "arg1")  # simplest first; ties go to the simpler model


def _x(kind, args):
    """The quantity a model adds its offset to, or None when the model can't apply to these args."""
    if kind == "const":
        return 0
    if kind == "nargs":
        return len(args)
    i = int(kind[-1])
    return int(args[i]) if i < len(args) and _is_int(args[i]) else None


def _is_int(tok):
    return tok.lstrip("+-").isdigit()


def fit(samples, dim):
    """samples: [(args, (ins, outs, types), weight)] with at least one arg; dim 0 = ins, 1 = outs.

    Finds value = x + k where x is 0, the number of args, or the value of the first/second
    argument. Accepted when 85% of the weight agrees, which absorbs boxes saved by old Max
    versions and the odd hand-edited file.
    """
    total = sum(w for _, _, w in samples)
    best = None
    for rank, kind in enumerate(MODEL_KINDS):
        votes = collections.Counter()
        spread = collections.defaultdict(set)
        for args, shape, w in samples:
            x = _x(kind, args)
            if x is not None:
                votes[shape[dim] - x] += w
                spread[shape[dim] - x].add(x)
        if not votes:
            continue
        k, weight = votes.most_common(1)[0]
        if kind != "const" and len(spread[k]) < 2:
            continue
        if best is None or weight > best[0]:
            best = (weight, [kind, k])
    if best and total and best[0] >= 0.85 * total:
        return best[1]
    return None


def main(sources):
    refpages = {}
    samples = collections.defaultdict(list)  # cls -> [(args, version, (ins, outs, types))]
    ui = collections.defaultdict(collections.Counter)
    patch_count = 0

    for src in sources:
        for ref in src.rglob("*.maxref.xml"):
            info = read_refpage(ref)
            if info:
                refpages.setdefault(ref.name[:-len(".maxref.xml")], info)
        for path in [p for ext in ("*.maxpat", "*.maxhelp", "*.amxd") for p in src.rglob(ext)]:
            patch = load_patch(path)
            if not patch or "patcher" not in patch:
                continue
            patch_count += 1
            version = app_version(patch["patcher"])
            for ns, box in walk_boxes(patch["patcher"]):
                if ns != "box":
                    continue  # gen~ / rnbo~ / jitter-gen operators live in their own namespaces
                ins, outs = box.get("numinlets"), box.get("numoutlets")
                if not isinstance(ins, int) or not isinstance(outs, int):
                    continue
                types = tuple(box.get("outlettype", [""] * outs))
                if box.get("maxclass") == "newobj":
                    cls, args, _ = parse_text(box.get("text", ""))
                    if cls:
                        samples[ALIASES.get(cls, cls)].append((tuple(args), version, (ins, outs, types)))
                elif box.get("maxclass"):
                    ui[box["maxclass"]][(ins, outs, types)] += 1

    classes = {}
    for cls in sorted(set(refpages) | set(samples)):
        entry = {}
        if cls in refpages:
            entry["ref"] = refpages[cls]
        found = samples.get(cls, [])
        # Ports changed across Max versions (route gained inlets in Max 8, midiparse an outlet in
        # Max 9), so learn from Max 8+ patches, falling back to older ones only for argument
        # counts that no recent patch uses (e.g. multi-tap tapout~).
        recent = [s for s in found if s[1] >= (8, 0, 0)]
        recent_nargs = {len(s[0]) for s in recent}
        modern = recent + [s for s in found if s[1] < (8, 0, 0) and len(s[0]) not in recent_nargs]
        if modern:
            by_sig = collections.defaultdict(collections.Counter)
            newest = {}
            for args, version, shape in modern:
                sig = signature(args)
                by_sig[sig][shape] += 1
                newest[(sig, shape)] = max(newest.get((sig, shape), ()), version)
            sigs = {}
            for sig, counter in by_sig.items():
                (ins, outs, types), _ = max(counter.items(), key=lambda kv: (newest[(sig, kv[0])], kv[1]))
                sigs[sig] = [ins, outs, list(types), sum(counter.values())]
            entry["sigs"] = sigs
            with_args = [(args, shape, 1) for args, _, shape in modern if args]
            ins_model, outs_model = fit(with_args, 0), fit(with_args, 1)
            if ins_model and outs_model:
                entry["model"] = {"ins": ins_model, "outs": outs_model}
        classes[cls] = entry

    ui_classes = {}
    for cls, counter in sorted(ui.items()):
        (ins, outs, types), n = counter.most_common(1)[0]
        ui_classes[cls] = [ins, outs, list(types), sum(counter.values())]

    out = {
        "_generated_by": "tools/build_objects_db.py",
        "_sources": [str(s) for s in sources],
        "_patches_scanned": patch_count,
        "objects": classes,
        "ui": ui_classes,
    }
    dest = ROOT / "m4l" / "objects.json"
    dest.write_text(json.dumps(out, indent=0, sort_keys=True), encoding="utf-8")
    print(f"{len(classes)} object classes, {len(ui_classes)} UI classes from {patch_count} patches -> {dest}")


if __name__ == "__main__":
    srcs = [Path(a) for a in sys.argv[1:]] or default_sources()
    if not srcs:
        sys.exit("No Max resources found; pass the path to a Max 'resources' folder.")
    main(srcs)
