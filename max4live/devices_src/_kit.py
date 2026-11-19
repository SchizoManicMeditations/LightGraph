"""Shared patch helpers for devices in this folder (not a device: m4l.build skips "_" modules).

bind(p, control, name, target)   control -> "name <value>" -> target (a gen~ Param or a v8)
init_on_load(p, controls)        live.thisdevice -> t b b ... -> every control (right to left)
"""


def bind(p, control, name, target):
    """control -> prepend name -> target inlet 0 (sets a gen~ Param or messages a v8)."""
    msg = p.obj(f"prepend {name}")
    p.connect(control, 0, msg, 0)
    p.connect(msg, 0, target, 0)
    return msg


def init_on_load(p, controls):
    """On load, bang every control so its restored value reaches the DSP. The first control in
    the list is banged first (triggers fire right to left)."""
    loaded = p.obj("live.thisdevice")
    fire = p.obj("t " + " ".join(["b"] * len(controls)))
    p.connect(loaded, 0, fire, 0)
    for i, ctl in enumerate(controls):
        p.connect(fire, len(controls) - 1 - i, ctl, 0)
    return fire
