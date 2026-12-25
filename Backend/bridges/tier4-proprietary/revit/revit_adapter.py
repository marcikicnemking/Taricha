"""Revit projects (.rvt, .rfa). Files only: no API of the program is used.

License: MIT. Autodesk Revit is paid software of its maker; nothing of it is in here.
"""

import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "shared"))
import taricha_cli as cli  # noqa: E402


def get_project_info(rvt_file: str) -> dict:
    """The Revit version that saved a file, which Revit writes in it as plain text."""
    data = cli.here(rvt_file).read_bytes()
    found = re.search("Format: ".encode("utf-16-le") + rb"((?:\d\x00){4})", data)
    return cli.about(rvt_file, revit=found.group(1).decode("utf-16-le") if found else None)


if __name__ == "__main__":
    cli.main(get_project_info)
