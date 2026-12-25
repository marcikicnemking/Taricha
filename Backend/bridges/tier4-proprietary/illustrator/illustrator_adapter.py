"""Adobe Illustrator documents (.ai). Files only: no API of the program is used.

License: MIT. Adobe Illustrator is paid software of its maker; nothing of it is in here.
"""

import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "shared"))
import taricha_cli as cli  # noqa: E402


def get_document_info(ai_file: str) -> dict:
    """Whether the file has a PDF in it (then other programs can open it)."""
    return cli.about(ai_file, pdf_compatible=cli.here(ai_file).read_bytes()[:5] == b"%PDF-")


def get_layers(ai_file: str) -> dict:
    """The layers named in the PDF part."""
    data = cli.here(ai_file).read_bytes().decode("latin-1")
    names = re.findall(r"/Type\s*/OCG[^>]*?/Name\s*\(([^)]*)\)|/Name\s*\(([^)]*)\)[^>]*?/Type\s*/OCG", data)
    return cli.listed(ai_file, "layers", [first or second for first, second in names])


if __name__ == "__main__":
    cli.main(get_document_info, get_layers)
