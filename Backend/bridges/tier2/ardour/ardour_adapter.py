"""Ardour sessions (.ardour), read from outside Ardour.

License: GPL-2.0-or-later (Ardour is GPL-2.0-or-later).
"""

import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "shared"))
import taricha_cli as cli  # noqa: E402


def get_session_info(ardour_file: str) -> dict:
    """The name, version and sample rate of a session."""
    root = cli.xml(ardour_file)
    return cli.about(ardour_file, **{k: root.get(k) for k in ("name", "version", "sample-rate")})


def export_session(output_file: str, session_content: str) -> dict:
    """Write a new session file."""
    return cli.written(output_file, session_content)


def get_tracks(ardour_file: str) -> dict:
    """The tracks and busses of a session."""
    routes = cli.xml(ardour_file).iter("Route")
    return cli.listed(ardour_file, "tracks", [{"name": r.get("name"), "type": r.get("default-type")} for r in routes])


if __name__ == "__main__":
    cli.main(get_session_info, export_session, get_tracks)
