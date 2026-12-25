"""LMMS projects: .mmp is XML, .mmpz the same XML compressed by Qt.

License: GPL-2.0-or-later (LMMS is GPL-2.0-or-later).
"""

import sys
import xml.etree.ElementTree as ET
import zlib
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "shared"))
import taricha_cli as cli  # noqa: E402


def _read(project_file):
    data = cli.here(project_file).read_bytes()
    # Qt puts the length in 4 bytes before the compressed data.
    return ET.fromstring(zlib.decompress(data[4:]) if project_file.lower().endswith(".mmpz") else data)


def get_project_info(project_file: str) -> dict:
    """The tempo and version of a project."""
    root = _read(project_file)
    head = root.find("head")
    return cli.about(project_file, lmms=root.get("creatorversion"), bpm=head.get("bpm") if head is not None else None)


def get_tracks(project_file: str) -> dict:
    """The tracks of a project."""
    tracks = _read(project_file).iter("track")
    return cli.listed(project_file, "tracks", [{"name": t.get("name"), "type": t.get("type")} for t in tracks])


if __name__ == "__main__":
    cli.main(get_project_info, get_tracks)
