"""OpenFOAM: run a case, list its files and results.

License: GPL-3.0-or-later (OpenFOAM is GPL-3.0-or-later).
"""

import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "shared"))
import taricha_cli as cli  # noqa: E402


def run_case(case_dir: str, solver: str = "foamRun") -> dict:
    """Run a solver in a case folder."""
    return cli.run([solver], cli.here(case_dir, folder=True))


def get_case_info(case_dir: str) -> dict:
    """The files and folders of a case."""
    files = sorted(cli.here(case_dir, folder=True).iterdir())
    return cli.listed(case_dir, "files", [{"name": f.name, "is_dir": f.is_dir()} for f in files])


def get_results(case_dir: str) -> dict:
    """What a run left in postProcessing."""
    post = cli.here(Path(case_dir) / "postProcessing", folder=True)
    return cli.listed(post, "results", [f.relative_to(post).as_posix() for f in sorted(post.rglob("*")) if f.is_file()])


if __name__ == "__main__":
    cli.main(run_case, get_case_info, get_results)
