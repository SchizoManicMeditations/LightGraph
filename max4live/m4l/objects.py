"""Knowledge about Max objects: does it exist, and how many inlets/outlets does a given box have.

Backed by objects.json (built by tools/build_objects_db.py from the refpages and real patches
shipped with Max). Lookup order for a box text like "pack 0 0.":

  1. special rules for objects whose counts follow their arguments in a known way (trigger, expr...)
  2. a per-class model fitted over all observed boxes, e.g. "outlets = first arg"
     (spray 12) or "inlets = number of args" (pack 0 0 0)               confidence "model"
  3. an argument-type-signature match seen in a real patch              confidence "exact"
  4. the refpage's default counts                                       confidence "refpage"

Objects whose counts come from their contents (js, v8, gen~, patcher, poly~...) must be given
explicit counts; m4l.patch does that for the helpers it provides (e.g. Patch.gen).
"""

import json
import re
from functools import lru_cache
from pathlib import Path

DB_PATH = Path(__file__).with_name("objects.json")

ALIASES = {
    "t": "trigger", "b": "bangbang", "sel": "select", "r": "receive", "s": "send",
    "f": "float", "i": "int", "del": "delay", "p": "patcher", "v": "value",
    "s~": "send~", "r~": "receive~",
}

# Counts depend on the object's contents (a file or an embedded patcher), not its arguments.
CONTENT_DEFINED = {"js", "v8", "jsui", "v8ui", "node.script", "patcher", "bpatcher", "poly~",
                   "mc.poly~", "pfft~", "gen~", "gen", "mc.gen~", "rnbo~", "jit.gen", "jit.pix"}

TRIGGER_TYPES = {"b": "bang", "i": "int", "f": "float", "l": "list", "s": "", "a": ""}


class UnknownObject(Exception):
    pass


class NeedsExplicitCounts(Exception):
    pass


@lru_cache(maxsize=1)
def db():
    if not DB_PATH.exists():
        raise FileNotFoundError(f"{DB_PATH} missing; run: python tools/build_objects_db.py")
    return json.loads(DB_PATH.read_text(encoding="utf-8"))


def parse_text(text):
    """'pack 0 0. @foo 1' -> ('pack', ['0', '0.'], {'foo': ['1']})."""
    tokens = re.findall(r'"(?:[^"\\]|\\.)*"|\S+', text or "")
    if not tokens:
        return "", [], {}
    cls, rest = tokens[0], tokens[1:]
    args, attrs, current = [], {}, None
    for tok in rest:
        if tok.startswith("@") and len(tok) > 1:
            current = tok[1:]
            attrs[current] = []
        elif current is not None:
            attrs[current].append(tok)
        else:
            args.append(tok)
    return cls, args, attrs


def _arg_type(tok):
    if re.fullmatch(r"[-+]?\d+", tok):
        return "i"
    if re.fullmatch(r"[-+]?(\d+\.\d*|\.\d+|\d+\.)(e[-+]?\d+)?", tok, re.I):
        return "f"
    return "s"


def signature(args):
    return " ".join(_arg_type(a) for a in args)


def canonical(cls):
    return ALIASES.get(cls, cls)


def exists(cls):
    cls = canonical(cls)
    return cls in db()["objects"] or cls in db()["ui"]


def ref(cls):
    return db()["objects"].get(canonical(cls), {}).get("ref")


def _special(cls, args):
    if cls == "trigger":
        if not args:
            return 1, 2, ["int", "int"]
        types = []
        for a in args:
            if a in TRIGGER_TYPES:
                types.append(TRIGGER_TYPES[a])
            else:
                types.append({"i": "int", "f": "float"}.get(_arg_type(a), ""))
        return 1, len(args), types
    if cls == "bangbang":
        n = int(args[0]) if args and _arg_type(args[0]) == "i" else 2
        return 1, n, ["bang"] * n
    if cls == "gate":
        n = int(args[0]) if args and _arg_type(args[0]) == "i" else 1
        return 2, n, [""] * n
    if cls == "sprintf":
        fmt = [a for a in args if a != "symout"]
        specs = len(re.findall(r"%[-+ #0-9.]*[a-zA-Z]", " ".join(fmt)))
        return max(specs, 1), 1, [""]
    if cls == "plugin~":
        # One signal per channel argument (plugin~ 3 4 is the sidechain pair); default 1 2.
        n = len(args) or 2
        return n, n, ["signal"] * n
    if cls in ("expr", "vexpr"):
        refs = [int(n) for n in re.findall(r"\$[ifsx](\d+)", " ".join(args))]
        return max(refs + [1]), 1, [""]
    return None


def lookup(text):
    """Return {'cls', 'ins', 'outs', 'outlettype', 'confidence'} for a newobj box text."""
    raw_cls, args, _ = parse_text(text)
    cls = canonical(raw_cls)
    if not cls:
        raise UnknownObject("empty object box")
    if cls in CONTENT_DEFINED:
        raise NeedsExplicitCounts(
            f"'{raw_cls}' gets its inlets/outlets from its contents; pass ins/outs/outlettype explicitly")

    special = _special(cls, args)
    if special:
        ins, outs, types = special
        return {"cls": cls, "ins": ins, "outs": outs, "outlettype": types, "confidence": "exact"}

    entry = db()["objects"].get(cls)
    if entry is None:
        raise UnknownObject(f"no Max object named '{raw_cls}'" + _suggest(cls))

    sig = signature(args)
    sigs = entry.get("sigs", {})
    model = entry.get("model")
    if model and args:
        ins, outs = _apply(model["ins"], args), _apply(model["outs"], args)
        if ins is not None and outs is not None:
            types = sigs[sig][2] if sig in sigs and len(sigs[sig][2]) == outs else _guess_types(cls, entry, outs)
            return {"cls": cls, "ins": ins, "outs": outs, "outlettype": types, "confidence": "model"}

    if sig in sigs:
        ins, outs, types, _ = sigs[sig]
        return {"cls": cls, "ins": ins, "outs": outs, "outlettype": types, "confidence": "exact"}

    if not args and "" in sigs:
        ins, outs, types, _ = sigs[""]
        return {"cls": cls, "ins": ins, "outs": outs, "outlettype": types, "confidence": "exact"}

    r = entry.get("ref")
    if r and (r["inlets"] or r["outlets"]):
        outs = len(r["outlets"])
        return {"cls": cls, "ins": len(r["inlets"]), "outs": outs,
                "outlettype": _guess_types(cls, entry, outs), "confidence": "refpage"}

    # Seen in patches but never with this many args, and no model: use the most common shape.
    if sigs:
        ins, outs, types, _ = max(sigs.values(), key=lambda v: v[3])
        return {"cls": cls, "ins": ins, "outs": outs, "outlettype": types, "confidence": "refpage"}
    raise NeedsExplicitCounts(f"no inlet/outlet data for '{raw_cls}'; pass ins/outs explicitly")


def ui(maxclass):
    """Return (ins, outs, outlettype) for a UI maxclass (live.dial, button, message...), or None."""
    v = db()["ui"].get(maxclass)
    return (v[0], v[1], v[2]) if v else None


def outlet_is_signal(outlettype):
    return outlettype in ("signal", "multichannelsignal")


def inlet_accepts_signal(cls, inlet):
    """True / False / None (unknown)."""
    cls = canonical(cls)
    if cls.endswith("~"):
        return True
    if cls in ("outlet", "send", "forward", "print", "patcher", "bpatcher", "poly~", "pfft~"):
        return None
    r = ref(cls)
    if r and inlet < len(r["inlets"]):
        t = r["inlets"][inlet].lower()
        if "signal" in t:
            return True
        if t in ("inlet_type", ""):
            return None
        return False
    return False if exists(cls) else None


def _apply(model, args):
    """Models are value = x + k, x being 0, the arg count, or the first/second arg's value."""
    kind, k = model
    if kind == "const":
        return k
    if kind == "nargs":
        return len(args) + k
    i = int(kind[-1])
    if i < len(args) and _arg_type(args[i]) == "i":
        return int(args[i]) + k
    return None


def _guess_types(cls, entry, outs):
    for ins_, outs_, types, _ in sorted(entry.get("sigs", {}).values(), key=lambda v: -v[3]):
        if outs_ == outs:
            return types
    r = entry.get("ref")
    if r and len(r["outlets"]) == outs:
        return ["signal" if "signal" in t.lower() and "/" not in t else "" for t in r["outlets"]]
    return ["signal" if cls.endswith("~") else ""] * outs


def _suggest(cls):
    import difflib
    names = list(db()["objects"]) + list(db()["ui"])
    close = difflib.get_close_matches(cls, names, n=3)
    return f" (did you mean: {', '.join(close)}?)" if close else ""
