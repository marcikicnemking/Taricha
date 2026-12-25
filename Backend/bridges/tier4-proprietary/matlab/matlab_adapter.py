"""MATLAB data as CSV files. Files only: no API of the program is used.

License: MIT. MATLAB is paid software of its maker; nothing of it is in here.
"""

import csv
import io
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "shared"))
import taricha_cli as cli  # noqa: E402


def get_workspace_info(data_file: str) -> dict:
    """The columns and rows of a CSV file."""
    rows = list(csv.reader(cli.text(data_file).splitlines()))
    return cli.about(data_file, columns=rows[0] if rows else [], rows=max(0, len(rows) - 1))


def export_csv(output_file: str, columns: dict) -> dict:
    """Write a new CSV file from {"name": [values]}."""
    out = io.StringIO()
    csv.writer(out, lineterminator="\n").writerows([columns, *zip(*columns.values())])
    return cli.written(output_file, out.getvalue())


if __name__ == "__main__":
    cli.main(get_workspace_info, export_csv)
