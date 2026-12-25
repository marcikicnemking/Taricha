# Copyright (c) 2026 The Taricha authors. SPDX-License-Identifier: MIT
"""Every bridge script, run the way a person would, on a small file of its kind.

    python test_taricha_cli.py
"""

import json
import re
import subprocess
import sys
import tempfile
import unittest
import zipfile
import zlib
from pathlib import Path

BRIDGES = Path(__file__).resolve().parents[1]
CASES = [
    ("godot", "get_nodes", "a.tscn", '[gd_scene]\n[node name="Player" type="Node2D"]\n[node name="Gun" parent="."]', '"nodes": [["Player", "Node2D"], ["Gun", null]]'),
    ("inkscape", "get_layers", "a.svg", '<svg xmlns="http://www.w3.org/2000/svg"><g id="g1"/></svg>', '"g1"'),
    ("kdenlive-otio", "get_clips", "a.otio", json.dumps({"OTIO_SCHEMA": "Timeline.1", "tracks": {"OTIO_SCHEMA": "Stack.1", "children": [
        {"OTIO_SCHEMA": "Track.1", "children": [{"OTIO_SCHEMA": "Clip.2", "name": "one"}, {"OTIO_SCHEMA": "Gap.1"}, {"OTIO_SCHEMA": "Clip.2", "name": "two"}]}]}}), '"clips": ["one", "two"]'),
    ("ardour", "get_tracks", "a.ardour", '<Session name="s"><Routes><Route name="Voice" default-type="audio"/></Routes></Session>', '"Voice"'),
    ("calculix", "get_input_file", "a.inp", "*NODE", "*NODE"),
    ("ngspice", "get_results", "a.raw", "Title: rc\nNo. Points: 5\nBinary:\nxx", "No. Points: 5"),
    ("scribus", "get_text_frames", "a.sla", '<SCRIBUSUTF8NEW><DOCUMENT><PAGEOBJECT PTYPE="4" ANNAME="T"><StoryText><ITEXT CH="Hi "/><ITEXT CH="you"/></StoryText></PAGEOBJECT></DOCUMENT></SCRIBUSUTF8NEW>', "Hi you"),
    ("seamly2d", "get_measurements", "a.vit", '<vit><body-measurements><m name="height" value="170"/></body-measurements></vit>', '"170"'),
    ("su2", "get_config_info", "a.cfg", "% note\nMACH_NUMBER= 0.8 % fast\n", '"MACH_NUMBER": "0.8"'),
    ("bevy", "get_project_info", "Cargo.toml", '[package]\nname="game"\nversion="1.0.0"\n[dependencies]\nbevy="0.15"', '"bevy": "0.15"'),
    ("lammps", "get_input_info", "a.in", "units lj", "units lj"),
    ("lmms", "get_tracks", "a.mmpz", b"\0\0\0\x40" + zlib.compress(b'<lmms-project><song><track type="0" name="Bass"/></song></lmms-project>'), '"Bass"'),
    ("natron", "get_nodes", "a.ntp", "<p><Node><Plugin_script_name>Blur1</Plugin_script_name></Node></p>", '"Blur1"'),
    ("o3de", "get_gems", "project.json", '{"project_name": "g", "gem_names": ["PhysX"]}', '"PhysX"'),
    ("openmc", "get_model_info", "geometry.xml", "<geometry/>", "<geometry/>"),
    ("openmodelica", "get_model_info", "a.mo", "model A end A;", "model A"),
    ("altium", "get_board_info", "a.gbr", "%MOMM*%\n%ADD10C,0.1*%\n%ADD11C,0.2*%", '"apertures": 2'),
    ("autocad", "get_drawing_info", "a.dxf", "0\nSECTION\n2\nENTITIES\n0\nLINE\n8\nWalls\n0\nLINE\n8\nWalls\n0\nENDSEC", '"Walls": 2'),
    ("fusion360", "get_design_info", "a.step", "ISO-10303-21;\n#5=PRODUCT('Bracket','',$,(#6));", '"Bracket"'),
    ("solidworks", "get_part_info", "a.step", "ISO-10303-21;\n#5=PRODUCT('Bracket','',$,(#6));", '"Bracket"'),
    ("illustrator", "get_layers", "a.ai", "%PDF-1.5\n<</Type/OCG/Name(Ink)>>", '"Ink"'),
    ("matlab", "get_workspace_info", "a.csv", "t,v\n0,1\n1,2\n", '"rows": 2'),
    ("maya", "get_nodes", "a.ma", 'createNode transform -n "pCube1";', '"pCube1"'),
    ("figma", "get_components", "a.json", '{"components": {"1:2": {"name": "Button"}}}', '"Button"'),
    ("revit", "get_project_info", "a.rvt", "Format: 2025".encode("utf-16-le"), '"2025"'),
]


def script(tool):
    return next(BRIDGES.glob(f"tier*/{tool}/*_adapter.py"))


def run(tool, *args):
    done = subprocess.run([sys.executable, str(script(tool)), *args], capture_output=True, text=True, check=False)
    return done.returncode, done.stdout, done.stderr


class Scripts(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.dir = Path(folder.name)

    def test_reading(self):
        for tool, command, name, content, wanted in CASES:
            if tool == "bevy" and sys.version_info < (3, 11):
                continue
            with self.subTest(tool):
                path = self.dir / name
                path.write_bytes(content if isinstance(content, bytes) else content.encode())
                code, out, err = run(tool, command, str(path))
                self.assertEqual(code, 0, out + err)
                answer = json.loads(out)
                if tool == "godot":
                    answer["nodes"] = [list(n.values()) for n in answer["nodes"]]
                self.assertIn(wanted, json.dumps(answer))

    def test_zips(self):
        with zipfile.ZipFile(self.dir / "a.penpot", "w") as z:
            z.writestr("manifest.json", '{"files": [{"name": "Site"}]}')
            z.writestr("files/1/components/2.json", '{"name": "Card"}')
        self.assertIn("Site", run("penpot", "get_project_info", str(self.dir / "a.penpot"))[1])
        self.assertIn("Card", run("penpot", "get_components", str(self.dir / "a.penpot"))[1])
        for tool, command in (("resolve", "get_timeline_info"), ("clo3d", "get_garment_info")):
            self.assertIn("manifest.json", run(tool, command, str(self.dir / "a.penpot"))[1])

    def test_writing_never_replaces(self):
        path = self.dir / "new.csv"
        self.assertEqual(run("matlab", "export_csv", str(path), '{"t": [0, 1], "v": [2, 3]}')[0], 0)
        self.assertEqual(path.read_text(), "t,v\n0,2\n1,3\n")
        self.assertEqual(run("matlab", "export_csv", str(path), '{"t": [9]}')[0], 1)
        self.assertEqual(path.read_text(), "t,v\n0,2\n1,3\n")

    def test_every_script_lists_its_commands_and_says_what_is_missing(self):
        inside = {"blender", "freecad", "kicad", "qgis", "krita"}  # these run only in their app
        for path in BRIDGES.glob("tier*/*/*_adapter.py"):
            tool = path.parent.name
            if tool in inside:
                continue
            with self.subTest(tool):
                code, out, err = run(tool)
                self.assertEqual((code, err), (0, ""))
                for name, first in re.findall(r"^(\w+) (\w+_(?:file|dir)|netlist|rawfile)\b", out, re.M):
                    code, out2, err = run(tool, name, str(self.dir / "nothing.x"))
                    self.assertTrue(code == 1 and "error" in json.loads(out2) and not err, f"{name}: {out2}{err}")


if __name__ == "__main__":
    unittest.main()
