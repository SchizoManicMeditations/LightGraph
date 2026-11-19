"""PreToolUse hook (Edit|Write): refuse direct edits to generated device files.

.amxd files and src/*.maxpat are build outputs. Editing them by hand bypasses the object
database and the validator, and the next build overwrites the change anyway.
"""

import json
import sys
from pathlib import PurePath

event = json.load(sys.stdin)
path = (event.get("tool_input") or {}).get("file_path") or ""
p = PurePath(path.replace("\\", "/"))

if p.suffix.lower() == ".amxd" or (p.suffix.lower() == ".maxpat" and p.parent.name == "src"):
    print(f"{p.name} is generated. Edit the device's script in devices_src/ (or m4l/ for the "
          f"library) and run `python -m m4l.build` instead.", file=sys.stderr)
    sys.exit(2)
