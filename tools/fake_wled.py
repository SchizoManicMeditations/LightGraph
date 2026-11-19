"""Pretends to be a WLED controller: receives DDP on UDP 4048 and draws the tubes in the terminal.

    python tools/fake_wled.py                       # 5 tubes x 60 px, listening on 0.0.0.0:4048
    python tools/fake_wled.py --tubes 5 --ppt 60 --rows 20
    python tools/fake_wled.py --stats               # only print fps / packet stats (no drawing)

Needs a terminal with 24-bit color (Windows Terminal, VS Code). Standard library only.
Point a WLED Out node at 127.0.0.1 (the default) to use it.
"""

import argparse
import socket
import sys
import time


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--port", type=int, default=4048)
    ap.add_argument("--tubes", type=int, default=5)
    ap.add_argument("--ppt", type=int, default=60, help="pixels per tube")
    ap.add_argument("--rows", type=int, default=20, help="terminal rows per tube")
    ap.add_argument("--stats", action="store_true")
    a = ap.parse_args()

    if sys.platform == "win32":
        import os
        os.system("")  # enables ANSI escape handling in the classic Windows console

    sock = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
    sock.bind(("0.0.0.0", a.port))
    sock.settimeout(0.5)
    n = a.tubes * a.ppt
    frame = bytearray(n * 3)
    frames = packets = bad = 0
    last_draw = last_stat = time.perf_counter()
    fps = 0.0
    print(f"listening for DDP on 0.0.0.0:{a.port} ({a.tubes} tubes x {a.ppt} px)")
    if not a.stats:
        sys.stdout.write("\x1b[2J")

    try:
        while True:
            try:
                data, _ = sock.recvfrom(65535)
            except socket.timeout:
                data = None
            if data:
                packets += 1
                if len(data) < 10 or data[0] & 0xC0 != 0x40:
                    bad += 1
                    continue
                offset = int.from_bytes(data[4:8], "big")
                length = int.from_bytes(data[8:10], "big")
                payload = data[10:10 + length]
                end = min(len(frame), offset + len(payload))
                if offset < len(frame):
                    frame[offset:end] = payload[: end - offset]
                if data[0] & 0x01:
                    frames += 1

            now = time.perf_counter()
            if now - last_stat >= 1.0:
                fps = frames / (now - last_stat)
                frames = 0
                last_stat = now
                if a.stats:
                    print(f"{fps:5.1f} fps  {packets} packets  {bad} bad")
            if not a.stats and now - last_draw >= 1 / 30:
                last_draw = now
                draw(frame, a, fps)
    except KeyboardInterrupt:
        pass
    finally:
        if not a.stats:
            sys.stdout.write("\x1b[0m\n")


def draw(frame, a, fps):
    out = ["\x1b[H"]
    out.append(f"\x1b[0m fake WLED  {fps:5.1f} fps\x1b[K\n\n")
    per_row = a.ppt / a.rows
    for row in range(a.rows - 1, -1, -1):  # top of the tube first
        line = ["  "]
        for t in range(a.tubes):
            # Average the pixels that fall into this terminal row.
            i0 = int(row * per_row)
            i1 = max(i0 + 1, int((row + 1) * per_row))
            r = g = b = 0
            for i in range(i0, i1):
                k = (t * a.ppt + i) * 3
                r += frame[k]
                g += frame[k + 1]
                b += frame[k + 2]
            c = i1 - i0
            line.append(f"\x1b[48;2;{r // c};{g // c};{b // c}m    \x1b[0m   ")
        out.append("".join(line) + "\x1b[K\n")
    out.append("\n  " + "".join(f"  {t + 1}    " for t in range(a.tubes)) + "\x1b[K\n")
    sys.stdout.write("".join(out))
    sys.stdout.flush()


if __name__ == "__main__":
    main()
