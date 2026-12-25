"""LAMMPS (`lmp`): run an input script, read it, list its results.

License: GPL-2.0-or-later (LAMMPS is GPL-2.0-or-later).
"""

import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "shared"))
import taricha_cli as cli  # noqa: E402


def get_input_info(input_file: str) -> dict:
    """An input script's text."""
    return cli.about(input_file, content=cli.text(input_file)[:10000])


def run_simulation(input_file: str) -> dict:
    """Run an input script."""
    path = cli.here(input_file).resolve()
    return cli.run(["lmp", "-in", str(path)], path.parent)


def get_results(case_dir: str) -> dict:
    """The files a run left."""
    return cli.outputs(case_dir, ".lammps", ".log", ".dump", ".lammpstrj", ".restart")


if __name__ == "__main__":
    cli.main(get_input_info, run_simulation, get_results)
