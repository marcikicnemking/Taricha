"""O3DE projects (project.json).

License: Apache-2.0 (O3DE is Apache-2.0).
"""

import json
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "shared"))
import taricha_cli as cli  # noqa: E402


def get_project_info(project_file: str) -> dict:
    """The name and engine of a project."""
    data = json.loads(cli.text(project_file))
    return cli.about(project_file, name=data.get("project_name"), engine=data.get("engine"), gems=len(data.get("gem_names", [])))


def export_project(output_file: str, project_data: dict) -> dict:
    """Write a new project.json."""
    return cli.written(output_file, project_data)


def get_gems(project_file: str) -> dict:
    """The gems a project uses."""
    return cli.listed(project_file, "gems", json.loads(cli.text(project_file)).get("gem_names", []))


if __name__ == "__main__":
    cli.main(get_project_info, export_project, get_gems)
