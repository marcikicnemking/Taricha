"""OpenModelica (`omc`): simulate a model, read it, list its results.

License: GPL-2.0-or-later (OpenModelica is GPL-2.0-or-later).
"""

import json
import re
import sys
import tempfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "shared"))
import taricha_cli as cli  # noqa: E402


def get_model_info(model_file: str) -> dict:
    """A model's text."""
    return cli.about(model_file, content=cli.text(model_file)[:10000])


def simulate(model_file: str) -> dict:
    """Simulate the last model in a .mo file; the results go beside it."""
    path = cli.here(model_file).resolve()
    names = re.findall(r"^\s*model\s+(\w+)", cli.text(path), re.M)
    if not names:
        raise ValueError(f"no model in {model_file}")
    with tempfile.TemporaryDirectory() as folder:
        script = Path(folder) / "run.mos"  # omc given only the .mo checks it and stops
        script.write_text(f"loadFile({json.dumps(path.as_posix())});\nsimulate({names[-1]});\ngetErrorString();\n", encoding="utf-8")
        return cli.run(["omc", str(script)], path.parent)


def get_results(case_dir: str) -> dict:
    """The files a simulation left."""
    return cli.outputs(case_dir, ".mat", ".csv", ".plt")


if __name__ == "__main__":
    cli.main(get_model_info, simulate, get_results)
