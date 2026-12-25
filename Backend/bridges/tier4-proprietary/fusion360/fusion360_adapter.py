"""Fusion 360 designs as STEP files. Files only: no API of the program is used.

License: MIT. Fusion 360 is paid software of its maker; nothing of it is in here.
"""

import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "shared"))
import taricha_cli as cli  # noqa: E402


def get_design_info(step_file: str) -> dict:
    """The parts named in a STEP file and the program that made it."""
    text = cli.text(step_file)
    maker = re.search(r"FILE_NAME\s*\((?:[^']*'[^']*'){4,5}", text)
    return cli.about(step_file, parts=re.findall(r"=\s*PRODUCT\s*\(\s*'([^']*)'", text),
                     header=maker.group(0)[:500] if maker else None)


if __name__ == "__main__":
    cli.main(get_design_info)
