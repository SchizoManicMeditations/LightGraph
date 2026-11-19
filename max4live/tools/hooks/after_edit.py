"""PostToolUse hook (Edit|Write): rebuild and validate devices after their sources change.

  devices_src/*.py  -> python -m m4l.build
  m4l/*.py          -> unit tests, then python -m m4l.build

Failures exit with status 2 so the output goes back to Claude to fix.
"""

import json
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]

event = json.load(sys.stdin)
path = (event.get("tool_input") or {}).get("file_path") or ""
if len(path) > 2 and path[0] == "/" and path[2] == "/" and sys.platform == "win32":
    path = f"{path[1]}:{path[2:]}"  # Git Bash style /c/Users/... -> c:/Users/...
try:
    rel = Path(path).resolve().relative_to(ROOT)
except ValueError:
    sys.exit(0)

if rel.suffix != ".py" or rel.parts[0] not in ("devices_src", "m4l"):
    sys.exit(0)

steps = [[sys.executable, "-m", "m4l.build"]]
if rel.parts[0] == "m4l":
    steps.insert(0, [sys.executable, "-m", "unittest", "discover", "-q", "tests"])

for cmd in steps:
    result = subprocess.run(cmd, cwd=ROOT, capture_output=True, text=True)
    if result.returncode != 0:
        print(f"`{' '.join(cmd[1:])}` failed after editing {rel}:\n{result.stdout}{result.stderr}",
              file=sys.stderr)
        sys.exit(2)
