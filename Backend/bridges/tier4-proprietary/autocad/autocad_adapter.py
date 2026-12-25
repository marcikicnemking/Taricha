"""AutoCAD drawings as DXF files. Files only: no API of the program is used.

License: MIT. AutoCAD is paid software of its maker; nothing of it is in here.
"""

import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "shared"))
import taricha_cli as cli  # noqa: E402


def get_drawing_info(dxf_file: str) -> dict:
    """The layers of a text DXF file and how much is on each."""
    lines = [line.strip() for line in cli.text(dxf_file).splitlines()]
    layers, inside = {}, False
    for code, value in zip(lines[::2], lines[1::2]):  # a DXF file is pairs of lines
        if code == "2" and value in ("ENTITIES", "BLOCKS", "OBJECTS", "TABLES"):
            inside = value == "ENTITIES"
        elif inside and code == "8":
            layers[value] = layers.get(value, 0) + 1
    return cli.about(dxf_file, layers=layers)


if __name__ == "__main__":
    cli.main(get_drawing_info)
