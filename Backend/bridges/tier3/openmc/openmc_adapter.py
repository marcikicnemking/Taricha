"""OpenMC (`openmc`): run a model, read its files, list its results.

License: MIT (OpenMC is MIT).
"""

import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "shared"))
import taricha_cli as cli  # noqa: E402


def get_model_info(model_file: str) -> dict:
    """One of a model's XML files."""
    return cli.about(model_file, content=cli.text(model_file)[:10000])


def run_simulation(model_dir: str) -> dict:
    """Run the model in a folder."""
    return cli.run(["openmc"], cli.here(model_dir, folder=True))


def get_results(case_dir: str) -> dict:
    """The files a run left."""
    return cli.outputs(case_dir, ".h5", ".out")


if __name__ == "__main__":
    cli.main(get_model_info, run_simulation, get_results)
