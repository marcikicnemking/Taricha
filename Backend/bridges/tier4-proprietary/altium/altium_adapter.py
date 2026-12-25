"""Altium boards as Gerber files. Files only: no API of the program is used.

License: MIT. Altium is paid software of its maker; nothing of it is in here.
"""

import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "shared"))
import taricha_cli as cli  # noqa: E402


def get_board_info(gerber_file: str) -> dict:
    """The unit and the tools (apertures) of a Gerber file."""
    text = cli.text(gerber_file)
    unit = {"%MOMM*%": "mm", "%MOIN*%": "inch"}
    return cli.about(gerber_file, unit=next((u for code, u in unit.items() if code in text), None),
                     apertures=len(re.findall(r"%ADD\d+", text)))


if __name__ == "__main__":
    cli.main(get_board_info)
