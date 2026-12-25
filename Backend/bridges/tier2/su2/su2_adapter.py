"""SU2 (`SU2_CFD`): run a case, read its settings, list its results.

License: Apache-2.0 (SU2 is Apache-2.0 or LGPL).
"""

import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "shared"))
import taricha_cli as cli  # noqa: E402


def run_simulation(cfg_file: str) -> dict:
    """Run a .cfg file."""
    cfg = cli.here(cfg_file).resolve()
    return cli.run(["SU2_CFD", str(cfg)], cfg.parent)


def get_config_info(cfg_file: str) -> dict:
    """The settings in a .cfg file."""
    lines = (line.split("%")[0].partition("=") for line in cli.text(cfg_file).splitlines())
    return cli.about(cfg_file, settings={k.strip(): v.strip() for k, eq, v in lines if eq})


def get_results(case_dir: str) -> dict:
    """The files a run left."""
    return cli.outputs(case_dir, ".vtu", ".csv", ".dat", ".szplt")


if __name__ == "__main__":
    cli.main(run_simulation, get_config_info, get_results)
