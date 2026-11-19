# Max for Live devices (Lightgraph bridges), generated from Python

This folder is the Ableton side of Lightgraph. It is a copy of the `m4l` toolkit from the
Max4LiveTest repo. **Run every command below from `max4live/`.** Devices are written as Python
scripts in `devices_src/` that build Max patchers with the `m4l` library, which writes
`devices/<Name>.amxd` (load this in Live) and `src/<Name>.maxpat` (the same patcher as plain
JSON, for reading diffs).

## Devices here

- `devices_src/lightgraph_send.py` -> **Lightgraph Send** (audio effect). 3-band transient
  detector + band envelopes -> OSC `/lg/<ch>/hit/{low,mid,high}` and `/lg/<ch>/env/{low,mid,high,full}`
  to 127.0.0.1:9100. Its OSC contract is parsed by `engine/src/nodes/lightgraph_in.rs`; change both
  together and keep `tools/fake_m4l.py` (repo root) in step.
- `tests/test_lightgraph_send.py` runs the detector's GenExpr offline on synthetic kick/clap/hat
  audio. Add a test like it for any new detector.

## OSC conventions for new bridge devices

- Address prefix `/lg/<ch>/...`, `<ch>` = a device Channel param 1-16.
- Triggers: one message per event, one float arg 0-1 (velocity). Continuous values: float 0-1,
  sent on change plus a 250 ms heartbeat, at most ~60 Hz.
- Default target 127.0.0.1:9100 (the engine's OSC port). Max sends whole JS numbers as ints; the
  engine accepts int or float args.

## Commands (from `max4live/`)

```
python -m m4l.build [name-filter]        # build + validate every device in devices_src/
python -m m4l.validate devices/X.amxd    # check any .amxd/.maxpat, including hand-made ones
python -m unittest discover tests        # library tests
python tools/check_reference_devices.py  # validator vs. Ableton's own devices (0 unexpected errors)
python tools/build_objects_db.py         # rebuild m4l/objects.json after a Live/Max update
```

## Rules

- Never edit `.amxd` or `src/*.maxpat` by hand; they are build outputs (a hook blocks it).
  Change the device script and rebuild.
- A device is done only when `python -m m4l.build` reports it with **0 errors and 0 warnings**.
  A PostToolUse hook (`.claude/settings.json` at the repo root) runs the build after every
  edit to `max4live/devices_src/` or `max4live/m4l/`.
- Static checks cannot prove a device works in Live. When you finish a device, say what the user
  should test in Live and ask for the Max Console output if anything misbehaves.

## Writing a device

`devices_src/<name>.py` defines `devices()` returning `{"Device Name": Patch}`. See
`devices_src/lightgraph_send.py` for a complete audio effect (gen~ + v8 + OSC out).

- `Patch("audio" | "midi" | "instrument", width=...)`. Device height is fixed at 169 px.
- `p.obj("text")` makes an object box; inlet/outlet counts come from `m4l/objects.json` (mined
  from Max's refpages and ~4000 real patches). An unknown name raises with suggestions; never
  pass `ins=`/`outs=` to silence that.
- `p.param(maxclass, name, pres=[x, y, w, h], vmin, vmax, initial, unit, info)` makes a Live
  parameter (automatable, saved with the Set). `p.ui(...)` makes non-parameter UI. Every
  parameter needs a unique name and a `pres` rect inside the device.
- `p.connect(src, outlet, dst, inlet)` checks ranges immediately. Patch positions are laid out
  automatically; only presentation (`pres`) coordinates matter to the user.
- **Prefer code over patch cords.** DSP goes in `p.gen(genexpr)` (inlets/outlets follow
  `in1..`/`out1..`; set `Param`s by sending `"name value"` to inlet 0). Non-trivial control
  logic goes in `p.v8(js)` (declare `inlets = N; outlets = M;`). Both are embedded in the
  device, so there are no external files to freeze. Keep the patch itself as thin wiring.
- Custom displays go in `p.v8ui(js, pres=[...])` (mgraphics `paint()`, `onclick()`), embedded
  like `p.v8`; (`Shatter 2` in the Max4LiveTest repo draws its whole UI this way.)
- The validator lints every gen~ codebox for the rules gen~ only enforces in Live (see
  `m4l/genexpr.py`). `genexpr.Simulator(code, samplerate=16000)` runs GenExpr offline: feed it
  test audio and check the outputs are finite and do what you expect before handing a device over.
- Spectral DSP goes in `p.pfft(name, kernel_genexpr, size=, overlap=, ffts=, outs=)`: a gen~
  kernel run once per bin inside a `pfft~` whose patcher the library freezes into the device
  (see its docstring for the in/out layout; `glass_freeze.py` in the Max4LiveTest repo is the example).
  Pass `Patch(..., latency=size)` so Live compensates the FFT delay.

## Max semantics agents get wrong

- Outlets fire **right to left**. One outlet feeding several inputs has no reliable order, so use
  `t b b`, `t f f` and so on (the validator warns on fan-out). Connect the right outlet of the
  trigger to whatever must happen first.
- Only the **left inlet is hot** (triggers output). Right inlets store values silently. A box fed
  only through right inlets never outputs (validator warning).
- Audio (`~`) and control messages are different domains. Use `snapshot~` / `peakamp~` /
  `edge~` to go from signal to messages, and `sig~` / `line~` to go back.
- In Max for Live use `plugin~`/`plugout~` (never `adc~`/`dac~`), `midiin`/`midiout`, and
  `live.thisdevice` (not `loadbang`) to initialise anything that touches the Live API.
- Live parameters restore their values with the Set, but nothing downstream hears them until
  they output: bang each control from `live.thisdevice` (through a trigger).
- `send`/`receive`/`forward` names are global across every device in Live; prefix them with the
  device name.
