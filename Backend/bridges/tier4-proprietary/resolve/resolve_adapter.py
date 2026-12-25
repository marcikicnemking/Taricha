"""DaVinci Resolve projects (.drp, a zip). Files only: no API of the program is used.

License: MIT. Blackmagic Design Resolve is paid software of its maker; nothing of it is in here.
"""

import sys
import zipfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "shared"))
import taricha_cli as cli  # noqa: E402


def get_timeline_info(project_file: str) -> dict:
    """The files inside a project."""
    with zipfile.ZipFile(cli.here(project_file)) as z:
        return cli.about(project_file, entries=z.namelist())


if __name__ == "__main__":
    cli.main(get_timeline_info)
