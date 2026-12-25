"""DWSIM flowsheets, through DWSIM's own automation library (needs `pythonnet`).

Set DWSIM_PATH when DWSIM isn't in its usual folder.

License: GPL-3.0-or-later (DWSIM is GPL-3.0).
"""

import os
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "shared"))
import taricha_cli as cli  # noqa: E402


def _open(flowsheet_file):
    import clr  # noqa: PLC0415 - from pythonnet

    folder = os.environ.get("DWSIM_PATH") or os.path.join(os.environ.get("LOCALAPPDATA", ""), "DWSIM")
    clr.AddReference(os.path.join(folder, "DWSIM.Automation.dll"))
    from DWSIM.Automation import Automation3  # noqa: PLC0415

    dwsim = Automation3()
    return dwsim, dwsim.LoadFlowsheet(str(cli.here(flowsheet_file).resolve()))


def _objects(sheet):
    return [{"name": o.GraphicObject.Tag, "type": o.GetDisplayName()} for o in sheet.SimulationObjects.Values]


def get_flowsheet_info(flowsheet_file: str) -> dict:
    """The streams and units of a flowsheet."""
    return cli.listed(flowsheet_file, "objects", _objects(_open(flowsheet_file)[1]))


def run_simulation(flowsheet_file: str) -> dict:
    """Solve a flowsheet. The file isn't changed."""
    dwsim, sheet = _open(flowsheet_file)
    problems = [str(e.Message) for e in dwsim.CalculateFlowsheet4(sheet) or []]
    return {"file": flowsheet_file, "solved": not problems, "problems": problems}


if __name__ == "__main__":
    cli.main(get_flowsheet_info, run_simulation)
