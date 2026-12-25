"""ngspice: run a netlist, read it, look at its results.

License: MIT (this adapter); ngspice itself is BSD-licensed — see ngspice's
COPYING file.
"""

import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "shared"))
import taricha_cli as cli  # noqa: E402


def run_simulation(netlist: str) -> dict:
    """Run a netlist in batch mode; the results go beside it as .raw."""
    path = cli.here(netlist).resolve()
    return cli.run(["ngspice", "-b", "-r", str(path.with_suffix(".raw")), str(path)], path.parent)


def get_netlist(netlist: str) -> dict:
    """A netlist's text."""
    return cli.about(netlist, content=cli.text(netlist)[:10000])


def get_results(rawfile: str) -> dict:
    """The head of a .raw file: which variables it has, and how many points."""
    head = cli.text(rawfile).split("Binary:")[0].split("Values:")[0]
    return cli.about(rawfile, content=head[:10000])


if __name__ == "__main__":
    cli.main(run_simulation, get_netlist, get_results)
