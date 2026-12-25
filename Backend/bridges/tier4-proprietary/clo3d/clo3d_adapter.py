"""CLO 3D projects (.zprj). Files only: no API of the program is used.

License: MIT. CLO 3D is paid software of its maker; nothing of it is in here.
"""

import sys
import zipfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "shared"))
import taricha_cli as cli  # noqa: E402


def get_garment_info(project_file: str) -> dict:
    """The size of a project and, where it is a zip, the files in it."""
    path = cli.here(project_file)
    entries = zipfile.ZipFile(path).namelist() if zipfile.is_zipfile(path) else None
    return cli.about(path, entries=entries)


if __name__ == "__main__":
    cli.main(get_garment_info)
