"""OpenTimelineIO timelines (.otio), as Kdenlive reads and writes them.

License: GPL-3.0-or-later (Kdenlive is GPL-3.0-or-later).
"""

import json
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "shared"))
import taricha_cli as cli  # noqa: E402


def _read(timeline_file):
    return json.loads(cli.text(timeline_file))


def get_timeline_info(timeline_file: str) -> dict:
    """The name and kind of a timeline."""
    data = _read(timeline_file)
    return cli.about(timeline_file, schema=data.get("OTIO_SCHEMA"), name=data.get("name"))


def export_timeline(output_file: str, timeline_data: dict) -> dict:
    """Write a new timeline file."""
    return cli.written(output_file, timeline_data)


def get_clips(timeline_file: str) -> dict:
    """Every clip, also inside tracks and stacks."""
    clips, rest = [], [_read(timeline_file)]
    while rest:
        item = rest.pop()
        if isinstance(item, list):
            rest.extend(reversed(item))
        elif isinstance(item, dict):
            if str(item.get("OTIO_SCHEMA", "")).startswith("Clip."):
                clips.append(item.get("name"))
            else:
                rest.extend([item.get("children"), item.get("tracks")])
    return cli.listed(timeline_file, "clips", clips)


if __name__ == "__main__":
    cli.main(get_timeline_info, export_timeline, get_clips)
