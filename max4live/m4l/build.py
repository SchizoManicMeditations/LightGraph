"""Builds every device defined in devices_src/.

    python -m m4l.build              # build + validate all devices
    python -m m4l.build gate         # only devices whose name contains "gate" (case-insensitive)

Each devices_src/*.py module defines `devices()` returning {"Device Name": Patch}. Each patch is
validated before it is written; a device with validation errors is not written and the command
exits with status 1.
"""

import importlib.util
import sys
from pathlib import Path

from .patch import PatchError

ROOT = Path(__file__).resolve().parent.parent
SRC = ROOT / "devices_src"


def load_modules():
    # Device scripts may import shared helpers from devices_src/_*.py (e.g. `from _kit import ...`).
    if str(SRC) not in sys.path:
        sys.path.insert(0, str(SRC))
    for path in sorted(SRC.glob("*.py")):
        if path.name.startswith("_"):
            continue
        spec = importlib.util.spec_from_file_location(f"devices_src.{path.stem}", path)
        module = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(module)
        if not hasattr(module, "devices"):
            print(f"skipping {path.name}: no devices() function")
            continue
        yield path, module


def main(argv=None):
    argv = sys.argv[1:] if argv is None else argv
    pattern = argv[0].lower() if argv else ""
    failed = built = 0
    for path, module in load_modules():
        for name, patch in module.devices().items():
            if pattern not in name.lower():
                continue
            try:
                patch.save(name)
                built += 1
                print(f"built devices/{name}.amxd  ({path.name})")
            except PatchError as e:
                failed += 1
                print(f"FAILED {e}")
    print(f"{built} device(s) built, {failed} failed")
    return 1 if failed or not built else 0


if __name__ == "__main__":
    sys.exit(main())
