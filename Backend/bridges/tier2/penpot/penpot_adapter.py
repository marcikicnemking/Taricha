"""Penpot exports (.penpot, a zip of JSON files).

License: MPL-2.0 (Penpot is MPL-2.0).
"""

import json
import sys
import zipfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "shared"))
import taricha_cli as cli  # noqa: E402


def _read(z, name):
    return json.loads(z.read(name))


def get_project_info(project_file: str) -> dict:
    """The files in an export."""
    with zipfile.ZipFile(cli.here(project_file)) as z:
        files = _read(z, "manifest.json").get("files", [])
        return cli.about(project_file, files=[f.get("name") for f in files], entries=len(z.namelist()))


def get_components(project_file: str) -> dict:
    """The components in an export."""
    with zipfile.ZipFile(cli.here(project_file)) as z:
        names = [_read(z, n).get("name") for n in z.namelist() if "/components/" in n and n.endswith(".json")]
        return cli.listed(project_file, "components", names)


if __name__ == "__main__":
    cli.main(get_project_info, get_components)
