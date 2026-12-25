"""What the bridge scripts share: reading, writing, running, and the command line.

    python su2_adapter.py get_config_info wing.cfg

runs one command and prints its answer as JSON; without a command they are
listed. Arguments that aren't text (lists, tables) are given as JSON.
License: MIT.
"""

import inspect
import json
import subprocess
import sys
import xml.etree.ElementTree as ET
from pathlib import Path

HOUR = 3600  # seconds a program may run
TAIL = 5000  # characters kept of what it says


def here(path, folder=False):
    """The path, if it is there."""
    p = Path(path)
    if not (p.is_dir() if folder else p.is_file()):
        raise FileNotFoundError(f"{'folder' if folder else 'file'} not found: {path}")
    return p


def text(path):
    return here(path).read_text(encoding="utf-8", errors="replace")


def xml(path):
    return ET.fromstring(here(path).read_bytes())


def about(path, **more):
    p = here(path)
    return {"file": str(p), "format": p.suffix.lstrip(".").lower(), "size": p.stat().st_size, **more}


def listed(path, name, items):
    return {"file": str(path), name: items, "count": len(items)}


def written(path, content):
    """Write a new file. One that is there already is never replaced."""
    with open(path, "x", encoding="utf-8", newline="") as f:
        f.write(content if isinstance(content, str) else json.dumps(content, indent=2))
    return about(path, status="written")


def outputs(folder, *endings):
    p = here(folder, folder=True)
    files = sorted(f for f in p.iterdir() if f.is_file() and f.suffix.lower() in endings)
    return listed(p, "outputs", [{"name": f.name, "size": f.stat().st_size} for f in files])


def run(argv, folder=None, timeout=HOUR):
    """Run a program (no shell) and say how it went."""
    try:
        done = subprocess.run(argv, cwd=folder, capture_output=True, text=True, errors="replace", timeout=timeout, check=False)
    except FileNotFoundError:
        return {"error": f"{argv[0]} not found on PATH"}
    except subprocess.TimeoutExpired:
        return {"error": f"{argv[0]} did not finish within {timeout} seconds"}
    return {"command": argv, "returncode": done.returncode, "stdout": done.stdout[-TAIL:], "stderr": done.stderr[-TAIL:]}


def main(*commands):
    known = {c.__name__: c for c in commands}
    name, *args = sys.argv[1:] or [""]
    if name not in known:
        for c in commands:
            print(c.__name__, *inspect.signature(c).parameters, "-", inspect.getdoc(c).splitlines()[0])
        sys.exit(2 if name else 0)
    kinds = [p.annotation for p in inspect.signature(known[name]).parameters.values()]
    try:
        answer = known[name](*[a if k is str else json.loads(a) for a, k in zip(args, kinds)], *args[len(kinds):])
    except Exception as e:  # noqa: BLE001 - whatever went wrong is the answer
        answer = {"error": str(e)}
    print(json.dumps(answer, indent=2, default=str))
    sys.exit(1 if "error" in answer else 0)
