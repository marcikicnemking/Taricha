"""SVG files, read from outside Inkscape.

License: GPL-3.0-or-later (Inkscape is GPL-3.0-or-later).
"""

import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "shared"))
import taricha_cli as cli  # noqa: E402


SVG = "{http://www.w3.org/2000/svg}"
INKSCAPE = "{http://www.inkscape.org/namespaces/inkscape}"


def get_document_info(svg_file: str) -> dict:
    """The size of a drawing."""
    root = cli.xml(svg_file)
    return cli.about(svg_file, **{k: root.get(k) for k in ("width", "height", "viewBox")})


def export_svg(output_file: str, svg_content: str) -> dict:
    """Write a new SVG file."""
    return cli.written(output_file, svg_content)


def get_layers(svg_file: str) -> dict:
    """The groups and layers at the top of a drawing."""
    groups = cli.xml(svg_file).findall(SVG + "g")
    return cli.listed(svg_file, "layers", [{"id": g.get("id"), "label": g.get(INKSCAPE + "label")} for g in groups])


if __name__ == "__main__":
    cli.main(get_document_info, export_svg, get_layers)
