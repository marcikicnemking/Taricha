"""PyPSA networks, through PyPSA itself.

License: MIT (PyPSA is MIT).
"""

import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "shared"))
import taricha_cli as cli  # noqa: E402


PARTS = ("buses", "generators", "loads", "lines", "storage_units")


def _open(network_file):
    import pypsa  # noqa: PLC0415 - only there when it is installed

    return pypsa.Network(str(cli.here(network_file)))


def get_network_info(network_file: str) -> dict:
    """How many of each part a network has."""
    network = _open(network_file)
    return cli.about(network_file, **{part: len(getattr(network, part)) for part in PARTS})


def run_optimization(network_file: str) -> dict:
    """Optimize a network and say what it costs. The file isn't changed."""
    network = _open(network_file)
    status, condition = network.optimize()
    return {"file": network_file, "status": status, "condition": condition, "objective": network.objective}


def get_results(network_file: str) -> dict:
    """The cost kept in a network that was optimized and saved."""
    return {"file": network_file, "objective": getattr(_open(network_file), "objective", None)}


if __name__ == "__main__":
    cli.main(get_network_info, run_optimization, get_results)
