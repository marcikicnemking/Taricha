"""Seamly2D patterns and measurements, read from outside Seamly2D.

License: GPL-3.0-or-later (Seamly2D is GPLv3+).
"""

import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "shared"))
import taricha_cli as cli  # noqa: E402


def get_pattern_info(pattern_file: str) -> dict:
    """The kind, version and unit of a file."""
    root = cli.xml(pattern_file)
    return cli.about(pattern_file, kind=root.tag, version=root.findtext("version"), unit=root.findtext("unit"))


def export_pattern(output_file: str, pattern_content: str) -> dict:
    """Write a new pattern file."""
    return cli.written(output_file, pattern_content)


def get_measurements(pattern_file: str) -> dict:
    """Body measurements, or the increments of a pattern."""
    found = [e for e in cli.xml(pattern_file).iter() if e.tag in ("m", "increment")]
    return cli.listed(pattern_file, "measurements", [
        {"name": e.get("name"), "value": e.get("value") or e.get("formula") or e.get("base")} for e in found])


if __name__ == "__main__":
    cli.main(get_pattern_info, export_pattern, get_measurements)
