"""Figma files as JSON, the way Figma's REST API gives them (.fig itself is closed). Files only: no API of the program is used.

License: MIT. Figma is paid software of its maker; nothing of it is in here.
"""

import json
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "shared"))
import taricha_cli as cli  # noqa: E402


def get_file_info(json_file: str) -> dict:
    """The name and version of a file."""
    data = json.loads(cli.text(json_file))
    return cli.about(json_file, name=data.get("name"), version=data.get("version"), last_modified=data.get("lastModified"))


def get_components(json_file: str) -> dict:
    """The components in a file."""
    components = json.loads(cli.text(json_file)).get("components", {})
    return cli.listed(json_file, "components", [c.get("name") for c in components.values()])


if __name__ == "__main__":
    cli.main(get_file_info, get_components)
