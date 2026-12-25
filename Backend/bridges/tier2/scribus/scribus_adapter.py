"""Scribus documents (.sla), read from outside Scribus.

License: GPL-3.0-or-later (Scribus is GPL-3.0-or-later).
"""

import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "shared"))
import taricha_cli as cli  # noqa: E402


def get_document_info(sla_file: str) -> dict:
    """The page size and number of pages."""
    doc = cli.xml(sla_file).find("DOCUMENT")
    return cli.about(sla_file, page_width=doc.get("PAGEWIDTH"), page_height=doc.get("PAGEHEIGHT"), pages=doc.get("ANZPAGES"))


def export_document(output_file: str, sla_content: str) -> dict:
    """Write a new document."""
    return cli.written(output_file, sla_content)


def get_text_frames(sla_file: str) -> dict:
    """The text frames and what they say."""
    frames = [o for o in cli.xml(sla_file).iter("PAGEOBJECT") if o.get("PTYPE") == "4"]
    return cli.listed(sla_file, "text_frames", [
        {"name": f.get("ANNAME"), "text": "".join(t.get("CH", "") for t in f.iter("ITEXT"))} for f in frames])


if __name__ == "__main__":
    cli.main(get_document_info, export_document, get_text_frames)
