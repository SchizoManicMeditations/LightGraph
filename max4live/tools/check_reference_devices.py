"""Runs the validator over the unencrypted devices that ship with Live.

    python tools/check_reference_devices.py [-v]

Those devices are known to work, so every error reported here is either a validator false
positive (fix the validator) or a genuine defect in Ableton's file (listed in KNOWN below).
Run this after changing m4l/validate.py or rebuilding m4l/objects.json.
"""

import collections
import glob
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT))

from m4l import amxd, validate  # noqa: E402

# Real (harmless) defects in Ableton's own files; anything else is a validator bug.
KNOWN = {
    ("Max Instrument.amxd", "plugout~ has nothing connected"),     # empty template
    ("Max Instrument.amxd", "instrument has no midiin"),            # empty template
    ("Analogue Drums.amxd", "initial value"),                       # Live clamps it
    ("Waveshaper.amxd", "cut off by the 169px device height"),      # 1 px overflow
}


def known(name, msg):
    return any(name == n and m in msg for n, m in KNOWN)


def main():
    verbose = "-v" in sys.argv
    roots = glob.glob("C:/ProgramData/Ableton/*/Resources") + glob.glob("/Applications/Ableton Live*.app/Contents/App-Resources")
    if not roots:
        sys.exit("No Ableton Live installation found.")
    files = [f for r in roots for f in Path(r).rglob("*.amxd")]
    checked, unexpected, warnings = 0, [], collections.Counter()
    for f in files:
        try:
            issues = validate.validate_file(f)
        except amxd.AmxdError:
            continue  # encrypted built-ins
        checked += 1
        for i in issues:
            if i.level == "error" and not known(f.name, i.msg):
                unexpected.append(f"{f.name}: {i}")
            elif i.level == "warning":
                warnings[re.sub(r"obj-\d+|\d+(\.\d+)?", "N", i.msg)[:70]] += 1
    print(f"{checked} reference devices checked, {len(unexpected)} unexpected error(s)")
    for line in unexpected:
        print("  " + line)
    if verbose:
        print("\nWarning kinds (style choices in Ableton's devices, not failures):")
        for msg, n in warnings.most_common(15):
            print(f"  {n:4} {msg}")
    return 1 if unexpected else 0


if __name__ == "__main__":
    sys.exit(main())
