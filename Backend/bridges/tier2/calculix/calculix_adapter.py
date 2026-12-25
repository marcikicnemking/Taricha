"""CalculiX (`ccx`): run a job, read its input, list its results.

License: GPL-2.0-or-later (CalculiX is GPL-2.0-or-later).
"""

import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "shared"))
import taricha_cli as cli  # noqa: E402


def run_solver(input_file: str) -> dict:
    """Run a job; ccx wants its name without .inp."""
    job = cli.here(input_file)
    return cli.run(["ccx", job.stem], job.parent)


def get_input_file(input_file: str) -> dict:
    """The input of a job."""
    return cli.about(input_file, content=cli.text(input_file)[:10000])


def get_results(case_dir: str) -> dict:
    """The files a job left."""
    return cli.outputs(case_dir, ".frd", ".dat", ".sta", ".cvg")


if __name__ == "__main__":
    cli.main(run_solver, get_input_file, get_results)
