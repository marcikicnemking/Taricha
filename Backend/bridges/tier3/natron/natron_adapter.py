"""Natron projects (.ntp), read from outside Natron.

License: GPL-3.0-or-later (Natron is GPLv3).
"""

import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "shared"))
import taricha_cli as cli  # noqa: E402


def get_project_info(ntp_file: str) -> dict:
    """What kind of file it is and how many nodes it has."""
    root = cli.xml(ntp_file)
    return cli.about(ntp_file, root=root.tag, nodes=sum(1 for _ in root.iter("Node")))


def export_project(output_file: str, project_content: str) -> dict:
    """Write a new project file."""
    return cli.written(output_file, project_content)


def get_nodes(ntp_file: str) -> dict:
    """The nodes of a project."""
    nodes = cli.xml(ntp_file).iter("Node")
    return cli.listed(ntp_file, "nodes", [{"name": n.findtext("Plugin_script_name"), "plugin": n.findtext("Plugin_id")} for n in nodes])


if __name__ == "__main__":
    cli.main(get_project_info, export_project, get_nodes)
