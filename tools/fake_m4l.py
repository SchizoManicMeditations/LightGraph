"""Pretends to be the Lightgraph Send M4L device: sends a drum pattern as OSC, no Ableton needed.

    python tools/fake_m4l.py                   # 128 BPM four-on-the-floor, hats on the off-beats
    python tools/fake_m4l.py --bpm 140 --ch 1 --port 9100 --seconds 30
    python tools/fake_m4l.py --once low        # a single low hit, then exit

Same addresses as the device (max4live/devices_src/lightgraph_send.py):
    /lg/<ch>/hit/{low,mid,high} <vel>      /lg/<ch>/env/{low,mid,high,full} <level>
Standard library only.
"""

import argparse
import math
import socket
import struct
import time


def osc_message(address, *floats):
    def pad(b):
        return b + b"\x00" * (4 - len(b) % 4)
    tags = "," + "f" * len(floats)
    return pad(address.encode()) + pad(tags.encode()) + b"".join(struct.pack(">f", f) for f in floats)


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--host", default="127.0.0.1")
    ap.add_argument("--port", type=int, default=9100)
    ap.add_argument("--ch", type=int, default=1)
    ap.add_argument("--bpm", type=float, default=128.0)
    ap.add_argument("--seconds", type=float, default=0, help="stop after this long (0 = until Ctrl+C)")
    ap.add_argument("--once", choices=["low", "mid", "high"], help="send one hit and exit")
    a = ap.parse_args()

    sock = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
    dest = (a.host, a.port)

    def send(addr, *vals):
        sock.sendto(osc_message(f"/lg/{a.ch}/{addr}", *vals), dest)

    if a.once:
        send(f"hit/{a.once}", 1.0)
        print(f"sent /lg/{a.ch}/hit/{a.once} 1.0 to {a.host}:{a.port}")
        return

    sixteenth = 60.0 / a.bpm / 4
    print(f"sending to {a.host}:{a.port}, channel {a.ch}, {a.bpm:g} BPM  (Ctrl+C to stop)")
    start = time.perf_counter()
    step = 0
    env = {"low": 0.0, "mid": 0.0, "high": 0.0, "full": 0.0}
    next_env = start
    try:
        while True:
            now = time.perf_counter()
            if a.seconds and now - start > a.seconds:
                break
            # Drum hits on the 16th grid.
            if now >= start + step * sixteenth:
                pos = step % 16
                if pos % 4 == 0:  # kick on every beat
                    send("hit/low", 0.9)
                    env["low"] = 1.0
                if pos in (4, 12):  # clap on 2 and 4
                    send("hit/mid", 0.8)
                    env["mid"] = 1.0
                if pos % 4 == 2 or (pos % 2 == 1 and step % 32 >= 16):  # off-beat hats, rolls every other bar
                    send("hit/high", 0.6 + 0.3 * (pos % 4 == 2))
                    env["high"] = 1.0
                step += 1
            # Envelopes at ~60 Hz, decaying like the device's Smooth release.
            if now >= next_env:
                next_env += 1 / 60
                for k in ("low", "mid", "high"):
                    env[k] *= math.exp(-(1 / 60) / 0.15)
                    send(f"env/{k}", round(env[k], 4))
                env["full"] = max(env["low"], env["mid"], env["high"]) * 0.8 + 0.1
                send("env/full", round(env["full"], 4))
            time.sleep(0.001)
    except KeyboardInterrupt:
        pass
    print(f"stopped after {step} steps")


if __name__ == "__main__":
    main()
