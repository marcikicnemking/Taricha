"""Godot scenes (.tscn), read from outside Godot.

License: MIT (Godot is MIT).
"""

import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "shared"))
import taricha_cli as cli  # noqa: E402


def get_scene_info(scene_file: str) -> dict:
    """What is in a scene file."""
    return cli.about(scene_file, content_preview=cli.text(scene_file)[:10000])


def export_scene(output_file: str, scene_content: str) -> dict:
    """Write a new scene file."""
    return cli.written(output_file, scene_content)


def get_nodes(scene_file: str) -> dict:
    """The nodes of a scene."""
    found = re.findall(r'^\[node name="([^"]*)"(?: type="([^"]*)")?', cli.text(scene_file), re.M)
    return cli.listed(scene_file, "nodes", [{"name": name, "type": kind or None} for name, kind in found])


if __name__ == "__main__":
    cli.main(get_scene_info, export_scene, get_nodes)
