"""Maya scenes (.ma, the text kind). Files only: no API of the program is used.

License: MIT. Autodesk Maya is paid software of its maker; nothing of it is in here.
"""

import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "shared"))
import taricha_cli as cli  # noqa: E402


def get_scene_info(scene_file: str) -> dict:
    """The Maya version and unit of a scene."""
    text = cli.text(scene_file)
    found = {k: re.search(p, text) for k, p in (("maya", r'requires maya "([^"]+)"'), ("unit", r"currentUnit -l (\w+)"))}
    return cli.about(scene_file, **{k: m.group(1) if m else None for k, m in found.items()})


def get_nodes(scene_file: str) -> dict:
    """The nodes of a scene."""
    found = re.findall(r'^createNode (\w+)(?: -s)? -n "([^"]+)"', cli.text(scene_file), re.M)
    return cli.listed(scene_file, "nodes", [{"name": name, "type": kind} for kind, name in found])


if __name__ == "__main__":
    cli.main(get_scene_info, get_nodes)
