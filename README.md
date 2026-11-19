# Lightgraph

A node-based, audio-reactive light engine for WLED tubes. Ableton (via a Max for Live device)
sends transients and band levels over OSC; you patch them into effects in a Blender-style node
editor in the browser; the engine streams the result to WLED over DDP at 100 fps.

```
 DJ mixer → audio interface → Ableton audio track
                                   └─ Lightgraph Send (M4L) ──OSC :9100──┐
                                                                         ▼
                          browser editor ◄──WebSocket──► Lightgraph engine (Rust)
                                                                         │ DDP :4048
                                                                         ▼
                                                              WLED → 5 × 60 px tubes
```

## Run it

You need Rust (https://rustup.rs) and, for the testers, Python 3. From the repo root:

```
cargo run --release --manifest-path engine/Cargo.toml
```

The editor opens at http://127.0.0.1:7700. The project autosaves to `projects/default.json`.
Options: `--project FILE`, `--osc-port 9100`, `--http-port 7700`, `--no-browser`.

The first open loads a demo patch: kick → strobe, hats → tube chase, low-band level → a
color-cycling fill, all mixed into one WLED output.

## Test without anything else

- **Button node**: add one (Shift+A → Button), wire it to a Strobe's Pulse, click FIRE.
- **Fake Ableton**: `python tools/fake_m4l.py` plays a 128 BPM drum pattern as OSC (`--bpm`, `--ch`).
- **Fake WLED**: `python tools/fake_wled.py` draws the tubes in the terminal from the DDP the
  engine sends to 127.0.0.1 (`--stats` for fps only).

The STAGE panel on the right always shows what's being sent.

## With Ableton

1. Drag `max4live/devices/Lightgraph Send.amxd` onto the audio track with the mix (or a song).
2. Play. The L/M/H lights in the device blink on kicks / snares / hats, and the editor's OSC pill
   shows messages per second. **Test** fires all three bands once.
3. Tune per band: **Sens** (how sharp a jump counts as a hit) and **Gate** (ignore anything
   quieter). **Hold** stops double-triggers, **Smooth** is the release of the level outputs.
4. **Channel** must match the Ableton In node's Channel (both default to 1).

## With the real tubes

In WLED (web UI of the controller):

- **Config → LED Preferences**: 300 LEDs total, tube 1 first, pixel 0 at the **bottom** of each
  tube (if one controller drives all five, set up 5 outputs × 60 in tube order). WS2815 = type WS281x.
- **Config → Sync Interfaces → Realtime**: "Receive UDP realtime" on (default). DDP needs no port setting.
- Give the controller a fixed IP (DHCP reservation in your router), then put that IP in the
  **WLED Out** node's Host field. The node's footer shows `→ ip:4048 · 300 px` once it's sending.
- If you have one controller per tube, use one WLED Out per controller with Start Tube 1…5 and
  Tube Count 1.

WLED goes back to its own preset ~2.5 s after frames stop, so if the laptop dies the tubes don't
go dark. WLED's brightness/current limiter still applies. For shows, Ethernet beats Wi-Fi
(less jitter).

**Setup** (top bar, or click the OUT pill) holds the show-wide output settings:

- **Live / Blackout / Release**: Blackout keeps WLED under Lightgraph's control but dark; Release
  stops sending so WLED returns to its own preset. Every launch starts Live.
- **Master brightness** and **white balance** (R/G/B trim for the strip's tint).
- **Power limiter**: Max current (A) for all outputs together, 0 = off. Set it ~20% under your
  PSU's rating. "Per pixel, full white" defaults to 25 mA; measure one tube at full white to
  make the estimate exact. The OUT pill shows the estimated amps and the limit % when it kicks in.
- **Data enters at top**: tubes wired from the top, e.g. `2,4`. The graph still treats pixel 0 as
  the bottom.

## Templates

Shift+A → **Templates** inserts a ready-wired group at the cursor (reusing your Ableton In) and
wires it into a WLED Out whose Light input is free: **Kick Flash**, **Rainstorm**, **Hat Sparkle**,
**Snare Ripple**, **Drop Bomb**. They're ordinary nodes afterwards; tweak or rewire freely.

## Editor keys

| | |
|---|---|
| Shift+A / right-click | add node (search, ↑↓, Enter) |
| drag empty space / middle-drag | pan |
| wheel | zoom |
| Shift/Ctrl-drag | box select |
| drag output → input | link (dropping on empty space opens the add menu and auto-connects) |
| drag a linked input away | unplug |
| X / Delete | delete selected |
| Ctrl+D | duplicate |
| Ctrl+Z / Ctrl+Shift+Z | undo / redo |
| F / Home | frame all |
| drag a number sideways | scrub (Shift = fine); click it to type |

Socket colors: **amber diamond** = Trigger, **blue** = Value, **pink** = Color, **mint** = Field (the pixels).

## Beta-test feedback that helps most

- Latency: does the strobe feel late against the kick? (Engine fps, Wi-Fi or Ethernet?)
- False/missed hits on real DJ mixes: which band, and the Sens/Gate values you ended up with.
- Anything in the editor that felt clumsy, and which effect you wished existed.
- For bugs: the engine's terminal output and a screenshot.

## Repo

- `engine/` Rust engine (graph runtime, nodes, OSC in, DDP out, web server)
- `ui/` the editor (plain ES modules, no build step; served by the engine)
- `max4live/` the M4L devices, generated from Python (see `max4live/CLAUDE.md`)
- `tools/` testers: `fake_m4l.py`, `fake_wled.py`, `ui_smoke.mjs`
