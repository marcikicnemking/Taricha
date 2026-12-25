"""Bevy projects: the manifest and the assets folder.

License: MIT (Bevy is MIT).
"""

import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "shared"))
import taricha_cli as cli  # noqa: E402


def get_project_info(cargo_toml_file: str) -> dict:
    """The package and its Bevy version."""
    import tomllib  # noqa: PLC0415 - from Python 3.11

    data = tomllib.loads(cli.text(cargo_toml_file))
    package, bevy = data.get("package", {}), data.get("dependencies", {}).get("bevy")
    return cli.about(cargo_toml_file, name=package.get("name"), version=package.get("version"), bevy=bevy)


def get_assets(project_dir: str) -> dict:
    """The files in the assets folder."""
    assets = cli.here(Path(project_dir) / "assets", folder=True)
    return cli.listed(assets, "assets", [f.relative_to(assets).as_posix() for f in sorted(assets.rglob("*")) if f.is_file()])


if __name__ == "__main__":
    cli.main(get_project_info, get_assets)
