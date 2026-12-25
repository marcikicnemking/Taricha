# Copyright (c) 2026 The Taricha authors. SPDX-License-Identifier: MIT
"""The live link and the code of connections, with stand-ins for the apps.

    python test_taricha_link.py
"""

import fractions
import json
import math
import socket
import subprocess
import sys
import tempfile
import threading
import time
import types
import unittest
from pathlib import Path

SHARED = Path(__file__).resolve().parent
sys.path[:0] = [str(SHARED), str(SHARED.parent / "tier1/blender"), str(SHARED.parent / "tier1/freecad"), str(SHARED.parent / "tier1/kicad")]
import taricha_code  # noqa: E402

sys.modules["taricha_link_code"] = taricha_code  # its name beside Blender's add-on
import blender_adapter  # noqa: E402
import freecad_adapter  # noqa: E402
import kicad_adapter  # noqa: E402
import taricha_live  # noqa: E402

blender_adapter.RETRY_SECONDS = taricha_live.RETRY_SECONDS = 0.05
KEY = {"key": "k", "path": "/nowhere/a.py", "windows_path": "C:\\nowhere\\a.py"}


class Hub:
    """Plays Taricha for one add-on, whose timer it calls too."""

    def __init__(self, test, link, module):
        self.listener = socket.create_server(("127.0.0.1", 0))
        port = self.listener.getsockname()[1]
        blender_adapter.HUB_PORT, taricha_live.HUB = port, ("127.0.0.1", port)
        self.listener.settimeout(5)
        self.link, self.pump = link, getattr(link, "pump", None) or link._pump
        module.COMMANDS["get_odd"] = lambda: {"odd": object()}
        module.COMMANDS["get_big"] = lambda: "x" * 3000000
        test.addCleanup(self.listener.close)
        test.addCleanup(lambda: self.close())
        test.addCleanup(link.stop)
        link.start()
        self.accept()

    def accept(self):
        self.s = self.listener.accept()[0]
        self.s.settimeout(5)
        self.lines = self.s.makefile("rb")
        self.hello = json.loads(self.lines.readline())
        self.link._trusted = True  # as after Taricha's answer

    def close(self):
        self.lines.close()
        self.s.close()

    def ask(self, command, payload=None):
        self.s.sendall(json.dumps({"id": "1", "command": command, "payload": payload}).encode() + b"\n")
        got = []
        reader = threading.Thread(target=lambda: got.append(json.loads(self.lines.readline())))
        reader.start()
        while reader.is_alive():
            self.pump()
            time.sleep(0.005)
        return got[0]


class Link(unittest.TestCase):
    def each(self):
        for name in ("shared", "blender"):
            with self.subTest(name):
                commands = {}
                if name == "shared":
                    yield Hub(self, taricha_live.LiveLink("krita", "Krita", "1", commands), types.SimpleNamespace(COMMANDS=commands))
                else:
                    yield Hub(self, blender_adapter.LiveLink(), blender_adapter)

    def test_a_link_that_breaks_twenty_times_keeps_one_thread(self):
        """Taricha closing and opening again must not leave a thread each time:
        one thread reconnects by itself, so the count may not grow with the breaks."""
        for hub in self.each():
            def mine():
                return [t for t in threading.enumerate() if t.name == "taricha-link"]
            before = len(mine())
            for _ in range(20):
                hub.close()
                hub.accept()
            self.assertEqual(len(mine()), before, "a broken link left its thread behind")
            # And after all of that the link still answers.
            self.assertEqual(hub.ask("get_big")["result"], "x" * 3000000)

    def test_an_answer_that_is_no_json_leaves_the_link_open(self):
        for hub in self.each():
            answer = hub.ask("get_odd")
            self.assertFalse(answer["ok"])
            self.assertIn("not JSON serializable", answer["error"])
            self.assertEqual(hub.ask("get_big")["result"], "x" * 3000000)

    def test_links_again_after_another_program_had_the_port(self):
        for hub in self.each():
            for said in (b"\xff\xfe\xfa\n", b"400\n", b"HTTP/1.1 400 Bad Request\n"):
                hub.s.sendall(said)
                hub.close()
                hub.accept()
            self.assertTrue(hub.ask("get_big")["ok"])

    def test_a_stranger_cant_break_the_app_or_fill_it(self):
        for hub in self.each():
            for said in (b'["command"]\n', b'"command"\n', b'{"command": ["a"]}\n', b'{"command": {}}\n', b"a" * 200000):
                hub.link._trusted = False
                hub.s.sendall(said)
                try:
                    self.assertEqual(hub.s.recv(1), b"", said[:20])  # it hangs up
                except ConnectionResetError:
                    pass  # the same, with some of it unread
                hub.pump()
                hub.close()
                hub.accept()
            self.assertTrue(hub.ask("get_big")["ok"])

    def test_a_request_keeps_the_trust_it_came_with(self):
        for hub in self.each():
            hub.link._trusted = False
            hub.s.sendall(json.dumps({"id": "1", "command": "code_run", "payload": dict(KEY, source="")}).encode() + b"\n")
            while hub.link._jobs.empty():
                time.sleep(0.005)
            hub.link._trusted = True  # the app was busy; meanwhile Taricha itself linked
            hub.pump()
            self.assertFalse(json.loads(hub.lines.readline())["ok"])

    def test_another_program_on_the_port_reads_nothing(self):
        for hub in self.each():
            for hello in ({}, {"proof": None}, {"proof": "0" * 64}):
                hub.s.sendall(json.dumps({"id": "", "ok": True, "result": hello}).encode() + b"\n")
                answer = hub.ask("get_big")
                self.assertEqual((answer["ok"], answer["result"]), (False, None))

    def test_the_assistants_commands_need_the_proof(self):
        self.assertTrue({"model_see", "model_act"} <= set(blender_adapter.ACTIONS) & set(taricha_code.Code(freecad_adapter.FreeCadHost()).commands()))
        for command in ("model_see", "model_act"):
            self.assertEqual(blender_adapter.LiveLink.answer({"id": "1", "command": command, "payload": {}}, False)["error"], "Blender has no command for this yet")

    def test_a_slow_update_leaves_the_app_time(self):
        now = [0.0]

        class Timer:  # repeats from its last start, as Qt's does
            def __init__(self):
                self.every = 0
                self.timeout = types.SimpleNamespace(connect=lambda f: setattr(self, "f", f))

            def setTimerType(self, kind): pass  # noqa: N802
            def interval(self): return self.every

            def start(self, ms):
                self.every, self.at = ms, now[0] + ms

            setInterval = start  # noqa: N815

            def fire(self):
                now[0] = max(now[0], self.at)
                self.at += self.every
                self.f()

        class Busy:
            due = 0

            def pump(self):
                begun, now[0] = now[0], now[0] + 8
                self.due = begun + 1000 / 60

            def wait_ms(self): return max(1, round(self.due - now[0]))

        timer = taricha_live.qt_timer(Timer, types.SimpleNamespace(PreciseTimer=0), Busy())
        begun = now[0]
        for _ in range(60):
            timer.fire()
        self.assertGreater(now[0] - begun, 950)


class Code(unittest.TestCase):
    def test_a_slider_with_a_number_of_another_kind(self):
        code = taricha_code.Code(taricha_code.Host())
        number = fractions.Fraction(5, 2)
        sys.modules["odd_number"] = types.SimpleNamespace(N=number)
        self.addCleanup(sys.modules.pop, "odd_number")
        state = code.run(dict(KEY, source="from odd_number import N\ncontrol('Size', N)"))
        self.assertIsNone(state["error"])
        self.assertEqual(json.loads(json.dumps(state))["controls"][0]["value"], 2.5)

    def test_kicad_takes_a_slider(self):
        def from_mm(value):
            if type(value) not in (int, float):
                raise TypeError(type(value))
            return int(value * 1000000)

        pcbnew = types.SimpleNamespace(FromMM=from_mm)
        kicad_adapter.takes_sliders(pcbnew, taricha_code.plain)
        slider = taricha_code._Int(20)._with(None, "Length", 1)
        self.assertEqual((pcbnew.FromMM(slider), pcbnew.FromMM(1.5)), (20000000, 1500000))

    def test_a_module_that_fails_when_looked_at(self):
        class Lazy:
            def __getattr__(self, name):
                raise ImportError(name)

        sys.modules["taricha_test_lazy"] = Lazy()
        self.addCleanup(sys.modules.pop, "taricha_test_lazy")
        self.assertIsNone(taricha_code.Code(taricha_code.Host()).run(dict(KEY, source="x = 1"))["error"])

    def test_plain_python_takes_an_apps_types(self):
        with tempfile.TemporaryDirectory() as folder:
            script = Path(folder, "a.py")
            script.write_text("import bpy\ndef f(o: bpy.types.Object | None = None): pass\n"
                              "print(isinstance(bpy.data.objects.new('a', None), bpy.types.Object), isinstance(1, bpy.types.Object))")
            r = subprocess.run([sys.executable, "-B", "-c", (SHARED / "taricha_plain.py").read_text(), str(script)], capture_output=True, text=True, check=False)
        self.assertTrue(r.returncode == 0 and r.stdout.endswith("True False\n"), r.stdout + r.stderr)


class Thing(dict):
    """An object of Blender's: a name, a mesh and tags."""

    def __init__(self, name, data):
        self.name, self.data, self.type, self.mode = name, data, "MESH", "OBJECT"

    __hash__ = object.__hash__


class Models(unittest.TestCase):
    parts = [("Box", bytes(36), bytes(12)), ("Box", b"\0\0\x80\x3f" * 9, bytes(12))]  # FreeCAD allows a name twice

    def test_two_parts_with_one_name_stay_two_in_blender(self):
        class Things(list):
            def new(self, name, data):
                self.append(Thing(name, data))
                return self[-1]

            def remove(self, o, do_unlink): super().remove(o)
            def get(self, name): return folder

        class Mesh:
            users = 1
            def clear_geometry(self): pass
            def update(self): pass
            def from_pydata(self, points, edges, triangles): self.points = points

        folder = types.SimpleNamespace(name="From FreeCAD", objects=types.SimpleNamespace(link=lambda o: None))
        objects = Things()
        scene = types.SimpleNamespace(unit_settings=types.SimpleNamespace(system="METRIC", scale_length=1.0),
                                      collection=types.SimpleNamespace(children=[folder.name]))
        sys.modules["bpy"] = types.SimpleNamespace(
            data=types.SimpleNamespace(objects=objects, collections=Things(), meshes=types.SimpleNamespace(new=lambda name: Mesh())),
            context=types.SimpleNamespace(scene=scene, window_manager=types.SimpleNamespace(windows=[])))
        self.addCleanup(sys.modules.pop, "bpy")
        ask = {"key": "k", "from": "FreeCAD", "scale": 2, "objects": taricha_code.packed(self.parts)}
        for _ in range(3):
            blender_adapter.BlenderHost().model_in(ask)
        self.assertEqual([o.data.points[0][0] for o in objects], [0, 2])

    def test_formulas_taken_out_of_the_scene_are_gone_and_come_back(self):
        class Empty(dict):
            name, users_scene, animation_data = "Formulas", (), None
            def id_properties_ui(self, name): return types.SimpleNamespace(update=lambda **k: None)
            def driver_remove(self, path): pass
            def update_tag(self): pass
            def evaluated_get(self, graph): return self

        o = Empty(taricha_formulas=1)
        linked = types.SimpleNamespace(link=lambda o: setattr(o, "users_scene", (scene,)))
        scene = types.SimpleNamespace(unit_settings=types.SimpleNamespace(system="METRIC", scale_length=1.0), frame_current=48,
                                      render=types.SimpleNamespace(fps=24), collection=types.SimpleNamespace(objects=linked))
        ops = types.SimpleNamespace(ed=types.SimpleNamespace(undo_push=types.SimpleNamespace(poll=lambda: False)))
        sys.modules["bpy"] = types.SimpleNamespace(data=types.SimpleNamespace(objects=[o]), ops=ops, context=types.SimpleNamespace(
            scene=scene, window_manager=types.SimpleNamespace(windows=[]), evaluated_depsgraph_get=lambda: None))
        self.addCleanup(sys.modules.pop, "bpy")
        host = blender_adapter.BlenderHost()
        self.assertEqual(host.model_formulas_out({}), {"gone": True})
        host.model_formulas_in({"rows": [{"alias": "arm", "value": 0.5, "formula": None, "angle": False, "length": True, "unit": "m"}]})
        self.assertEqual(host.model_formulas_out({}), {"values": {"arm": 0.5}, "t": 2.0})

    def test_freecad_sends_a_part_once(self):
        shape = types.SimpleNamespace(isNull=lambda: False, Faces=[1], hashCode=lambda: 7)
        shape.copy = lambda: types.SimpleNamespace(tessellate=lambda size: ([(0, 0, 0), (1, 0, 0), (0, 1, 0)], [(0, 1, 2)]))
        box = types.SimpleNamespace(Name="Box", Label="A box", PropertiesList=[], Shape=shape, Placement=types.SimpleNamespace(toMatrix=lambda: "m"),
                                    ViewObject=types.SimpleNamespace(Visibility=True))
        document = types.SimpleNamespace(Name="D", Objects=[box])
        sys.modules["FreeCAD"] = types.SimpleNamespace(ActiveDocument=document, listDocuments=lambda: {"D": document})
        sys.modules["FreeCADGui"] = types.SimpleNamespace()
        self.addCleanup(sys.modules.pop, "FreeCAD")
        self.addCleanup(sys.modules.pop, "FreeCADGui")
        host = freecad_adapter.FreeCadHost()
        got = host.model_out({"key": "k", "all": True, "first": True})
        part = got["objects"][0]
        self.assertEqual((part["name"], taricha_code.unpack(part["vertices"], "f", 2)[1], taricha_code.unpack(part["triangles"], "i")), ("A box", (2, 0, 0), [(0, 1, 2)]))
        self.assertTrue(host.model_out({"key": "k", "all": True, "sig": got["sig"]})["same"])

    def test_freecad_formulas_of_the_user(self):
        def amount(value, *powers):
            return types.SimpleNamespace(Value=value, Unit=types.SimpleNamespace(Signature=(*powers, *[0] * (8 - len(powers)))), getValueAs=lambda unit: value)

        class Sheet:
            TypeId, Name, Label, ExpressionEngine, PropertiesList = "Spreadsheet::Sheet", "Spreadsheet", "Sizes", [], []
            cells = {"B1": ("width", "=500 mm", amount(500.0, 1)), "B2": ("half", "=width / 2", amount(250.0, 1)), "B3": (None, "7", 7.0),
                     "B4": ("lean", "=30 \u00b0", amount(30.0, 0, 0, 0, 0, 0, 0, 0, 1)), "B5": ("count", "3", 3)}
            put = {}

            def getUsedCells(self):
                return list(self.cells)

            def getAlias(self, cell):
                return self.cells[cell][0]

            def getContents(self, cell):
                return self.cells[cell][1]

            def get(self, alias):
                return next(c[2] for c in self.cells.values() if c[0] == alias)

            def set(self, alias, text):
                self.put[alias] = text

        box = types.SimpleNamespace(TypeId="Part::Box", Name="Box", Label="My box", PropertiesList=["Length"], ExpressionEngine=[("Length", "<<Sizes>>.half + 1 mm"), ("Height", "Box.Length * 2")],
                                    evalExpression=lambda path: amount({"Length": 251.0, "Height": 502.0}[path], 1))
        sheet, was = Sheet(), sys.modules.get("FreeCAD")
        doc = types.SimpleNamespace(Objects=[sheet, box], recompute=lambda: None)
        sys.modules["FreeCAD"] = types.SimpleNamespace(ActiveDocument=doc, Units=types.SimpleNamespace(Quantity=lambda text: amount(float(text.split()[0]) * 1000, 1)))
        try:
            host = freecad_adapter.FreeCadHost()
            rows = {r["name"]: (r["text"], round(r["value"], 6), r["unit"]) for r in host.model_formulas_own({})["rows"]}
            self.assertEqual(rows, {"width": ("500 mm", 0.5, "m^1"), "half": ("width / 2", 0.25, "m^1"), "lean": ("30  deg", 0.523599, "rad"), "count": ("3", 3.0, ""),
                                    "Box_Length": ("half + 1 mm", 0.251, "m^1"), "Box_Height": ("Box_Length * 2", 0.502, "m^1")})
            host.model_formulas_set({"values": {"width": 0.75, "half": 9.0, "count": 4.0, "gone": 1.0}})
            self.assertEqual(sheet.put, {"width": "=750.0 mm", "count": "=4.0"})  # a formula stays a formula
        finally:
            sys.modules.pop("FreeCAD") if was is None else sys.modules.update(FreeCAD=was)

    def test_two_scripts_each_get_their_own_module(self):
        import os
        import tempfile

        code = taricha_code.Code(taricha_code.Host())
        said = []
        with tempfile.TemporaryDirectory() as home:
            before = list(sys.path)
            self.addCleanup(sys.path.__setitem__, slice(None), before)
            for name in ("one", "two", "one"):
                folder = os.path.join(home, name)
                os.makedirs(folder, exist_ok=True)
                with open(os.path.join(folder, "tarichatest_config.py"), "w") as f:
                    f.write("NAME = %r\n" % name)
                path = os.path.join(folder, "main.py")
                said.append(code.run({"key": name, "path": path, "windows_path": path, "source": "import tarichatest_config\nprint(tarichatest_config.NAME)"})["out"].strip())
            self.assertEqual((said, sum(p.startswith(home) for p in sys.path)), (["one", "two", "one"], 2))

    def test_a_busy_app_is_not_a_quiet_studio(self):
        code = taricha_code.Code(taricha_code.Host())
        path = "/nowhere/main.py"
        code.run({"key": "k", "path": path, "windows_path": path, "source": "def update(t):\n    pass"})
        program = code.programs["k"]
        program.asked -= 20
        code._ticked -= 20  # no tick either: a file kept the app busy
        code.tick()
        self.assertIsNotNone(program.update)
        program.asked -= 20
        code.tick()
        self.assertIsNone(program.update)


class Parts(list):
    """A host of model_act that writes down what it is told. A part is a list with its name."""

    def step_add(self, step):
        self.append([step["name"]])
        return self[-1]

    def step_change(self, part, step):
        part[0] = step.get("rename", part[0])
        part.append(step)

    def step_delete(self, part):
        self.remove(part)

    @staticmethod
    def called(part): return part[0]

    def act(self, *steps, may=lambda part, step: None):
        parts = {p[0]: p for p in self}
        return taricha_code.carry_out(taricha_code.checked(list(steps), parts, 0.1, may), parts, self)


def add(name, kind="box", **more): return dict(more, do="add", kind=kind, name=name)
def change(name, **more): return dict(more, do="change", name=name)
def delete(name): return {"do": "delete", "name": name}


class Assistant(unittest.TestCase):
    def test_a_wrong_step_changes_nothing(self):
        def locked(part, step):
            raise ValueError("a formula drives it")

        wrong = [(change("Leg", scale=2), "Step 2: there is no part called Leg. There are: Table leg, Top"), (delete("a"), "no part called a"),
                 (add("a", "__import__('os')"), "kind must be one of box, ball"), (add("a", ["box"]), "kind must"), ({"do": "run", "name": "Top"}, "do must be"), ("add", "must be an object"), (change("Top"), "something to change"),
                 (change("Top", position=[0, 0, 0]), "doesn't take position"), (change("Top", at=[0, 0]), "at must be three"), (change("Top", at="abc"), "at must be three"), (change("Top", color=[255, 0, 0]), "from 0 to 1"),
                 (add("a", "ring", r=1, thick=1), "thick must be smaller"), (add(""), "name must"), (add(5), "name must"), (add("a" * 201), "name must"), (change("Top", rename=" "), "rename must")]
        wrong += [(add("a", size=[1, n, 1]), "size must be a number from 0.000001") for n in (0, -1, float("nan"), float("inf"), 10**400, True, "1", None)]
        for step, why in wrong:
            parts = Parts([["Top"], ["Table leg"]])
            with self.assertRaises(ValueError) as e:
                parts.act(add("Seat"), step)
            self.assertIn(why, str(e.exception))
            self.assertEqual(parts, [["Top"], ["Table leg"]])
        for steps in (None, {}, [], [add("a")] * 101):
            with self.assertRaisesRegex(ValueError, "1 to 100"):
                taricha_code.checked(steps, {}, 1, None)
        with self.assertRaisesRegex(ValueError, "Step 1: a formula"):
            Parts([["Top"]]).act(change("Top", scale=2), may=locked)

    def test_a_name_means_what_an_earlier_step_made_of_it(self):
        parts = Parts([["Top"], ["Leg"]])
        self.assertEqual(parts.act(add("Leg"), change("Leg", rename="Foot"), change("Foot", scale=2), change("Top", rename="Board"), delete("Board"), add("Board")), ["Foot", "Foot", "Foot", "Board", "Board", "Board"])
        self.assertEqual([p[0] for p in parts], ["Leg", "Foot", "Board"])
        for steps in ([delete("Leg"), change("Leg", scale=2)], [change("Leg", rename="B"), delete("Leg")]):
            with self.assertRaisesRegex(ValueError, "Step 2: there is no part called Leg"):
                parts.act(*steps)

    def test_missing_sizes(self):
        steps = taricha_code.checked([add("a"), add("b", "ring", thick=None, r=2), add("c", "cone")], {}, 0.1, None)
        self.assertEqual((steps[0]["size"], steps[1]["thick"], steps[2]["r"], steps[2]["h"], steps[2]["at"]), ([0.1] * 3, 0.5, 0.1, 0.1, [0, 0, 0]))

    def test_only_what_is_shown_is_measured(self):
        measured = []
        answer = taricha_code.seen(range(10000), lambda p: p == 5000, lambda p: measured.append(p) or {"name": str(p)})
        self.assertEqual((answer["parts"][0], len(answer["parts"]), answer["more"], len(measured)), ({"name": "5000", "selected": True}, 30, 9970, 30))

    def test_freecad_places_sizes_and_takes_back(self):
        doc = freecad()
        self.addCleanup(sys.modules.pop, "FreeCAD")
        self.addCleanup(sys.modules.pop, "FreeCADGui")
        host = freecad_adapter.FreeCadHost()

        def act(*steps):
            return host.model_act({"steps": list(steps)})["names"]

        def at(name):
            o = next(o for o in doc.Objects if o.Label == name)
            (middle, size), place = host._box(o), o.Placement
            return [round(n, 6) for n in place.multVec(middle)], [round(n, 6) for n in size]

        right = math.pi / 2
        self.assertEqual(act(add("Top", size=[1, 2, 3], at=[4, 5, 6], color=[1, 0.5, 0]), add("Rod", "cylinder", r=0.5, h=2, turn=[right, 0, 0]), add("Ball", "ball"), add("Ring", "ring", r=2)), ["Top", "Rod", "Ball", "Ring"])
        self.assertEqual((at("Top"), at("Rod"), at("Ring")), (([4000, 5000, 6000], [1000, 2000, 3000]), ([0, 0, 0], [1000, 1000, 2000]), ([0, 0, 0], [5000, 5000, 1000])))
        self.assertEqual([round(n, 6) for n in doc.Objects[1].Placement.multVec(Vector(0, 0, 0))], [0, 1000, 0])  # it lies along y
        self.assertEqual(doc.Objects[0].ViewObject.ShapeColor, (1, 0.5, 0))
        act(change("Top", turn=[0, 0, right], size=[2, 2, 2], move=[1, 0, 0], rename="Seat"), change("Rod", scale=2, at=[0, 0, 1]))
        self.assertEqual((at("Seat"), at("Rod")), (([5000, 5000, 6000], [2000, 2000, 2000]), ([0, 0, 1000], [2000, 2000, 4000])))
        seen = {p["name"]: p for p in host.model_see({})["parts"]}
        self.assertEqual(seen["Seat"], {"name": "Seat", "size": [2, 2, 2], "at": [5, 5, 6], "turn": [0, 0, 1.5708], "selected": False})

        doc.Objects[1].ExpressionEngine = [("Radius", "a")]
        doc.Objects[2].up = types.SimpleNamespace(TypeId="PartDesign::Body", Label="Body")
        doc.Objects[3].InList = [types.SimpleNamespace(Label="Cut")]
        labels = [o.Label for o in doc.Objects]
        for steps, why in (([change("Rod", scale=2)], "a formula drives Rod"), ([delete("Ball")], "a step of the body Body"), ([add("New"), delete("Ring")], "Cut is made from Ring"),
                           ([add("New"), change("Ring", size=[1, 2, 1])], "is round")):
            with self.assertRaisesRegex(ValueError, why):
                act(*steps)
            self.assertEqual([o.Label for o in doc.Objects], labels)
        self.assertEqual((doc.open, doc.UndoMode), (None, 0))
        self.assertEqual((act(delete("Seat")), len(doc.Objects)), (["Seat"], 3))
        doc.Objects[0].Label = doc.Objects[1].Label = "Twin"
        with self.assertRaisesRegex(ValueError, "2 parts are called Twin"):
            act(delete("Twin"))


class Vector(tuple):
    def __new__(cls, *n): return super().__new__(cls, n or (0, 0, 0))
    def __add__(self, o): return Vector(*(a + b for a, b in zip(self, o)))
    def __sub__(self, o): return Vector(*(a - b for a, b in zip(self, o)))
    def __mul__(self, by): return Vector(*(a * by for a in self))


class Rotation:
    """Degrees about z, y and x, as FreeCAD takes them."""

    def __init__(self, *turns, rows=None):
        self.rows = rows or [[1, 0, 0], [0, 1, 0], [0, 0, 1]]
        for turn, (a, b) in zip(turns, ((0, 1), (2, 0), (1, 2))):
            c, s, m = math.cos(math.radians(turn)), math.sin(math.radians(turn)), [[int(i == j) for j in range(3)] for i in range(3)]
            m[a][a], m[a][b], m[b][a], m[b][b] = c, -s, s, c
            self.rows = self.multiply(Rotation(rows=m)).rows

    def multVec(self, v): return Vector(*(sum(a * b for a, b in zip(row, v)) for row in self.rows))  # noqa: N802
    def multiply(self, o): return Rotation(rows=[[sum(self.rows[i][k] * o.rows[k][j] for k in range(3)) for j in range(3)] for i in range(3)])
    def inverted(self): return Rotation(rows=[list(c) for c in zip(*self.rows)])

    def toEuler(self):  # noqa: N802
        r = self.rows
        return tuple(math.degrees(n) for n in (math.atan2(r[1][0], r[0][0]), math.asin(-r[2][0]), math.atan2(r[2][1], r[2][2])))


class Placement:
    def __init__(self, base=Vector(), turn=None): self.Base, self.Rotation = base, turn or Rotation()
    def multVec(self, v): return self.Rotation.multVec(v) + self.Base  # noqa: N802
    def multiply(self, o): return Placement(self.multVec(o.Base), self.Rotation.multiply(o.Rotation))
    def inverse(self): return Placement(self.Rotation.inverted().multVec(self.Base) * -1, self.Rotation.inverted())


def freecad():
    """As much of FreeCAD as model_act needs, with its undo off, as in FreeCADCmd."""

    class Length(float):
        Value = property(float)

    class Part:
        TypeId, ExpressionEngine, InList, up = "", (), (), None
        SIZES = {"Part::Box": lambda o: ((0, 0, 0), (o.Length, o.Width, o.Height)), "Part::Sphere": lambda o: ((-o.Radius,) * 3, (o.Radius,) * 3),
                 "Part::Cylinder": lambda o: ((-o.Radius, -o.Radius, 0), (o.Radius, o.Radius, o.Height)),
                 "Part::Torus": lambda o: ((-o.Radius1 - o.Radius2, -o.Radius1 - o.Radius2, -o.Radius2), (o.Radius1 + o.Radius2, o.Radius1 + o.Radius2, o.Radius2))}

        def __setattr__(self, name, value): self.__dict__[name] = Length(value) if isinstance(value, (int, float)) else value
        def isDerivedFrom(self, kind): return kind == "Part::Feature"  # noqa: N802
        def getParentGeoFeatureGroup(self): return self.up  # noqa: N802
        def recompute(self): pass
        def isValid(self): return True  # noqa: N802

        @property
        def Shape(self):  # noqa: N802
            low, high = self.SIZES[self.TypeId](self)
            sides = [b - a for a, b in zip(low, high)]
            box = types.SimpleNamespace(Center=Vector(*((a + b) / 2 for a, b in zip(low, high))), XLength=sides[0], YLength=sides[1], ZLength=sides[2])
            return types.SimpleNamespace(isNull=lambda: False, copy=lambda: types.SimpleNamespace(BoundBox=box))

    class Document:
        Name, UndoMode, open = "D", 0, None

        def __init__(self): self.Objects = []

        def addObject(self, kind, name):  # noqa: N802
            o = Part()
            o.TypeId, o.Name, o.Document, o.Placement, o.ViewObject = kind, "%s%d" % (name, len(self.Objects)), self, Placement(), types.SimpleNamespace(Visibility=True)
            self.Objects.append(o)
            return o

        def removeObject(self, name): self.Objects = [o for o in self.Objects if o.Name != name]  # noqa: N802
        def recompute(self): pass
        def openTransaction(self, name): self.open = list(self.Objects) if self.UndoMode else None  # noqa: N802
        def commitTransaction(self): self.open = None  # noqa: N802
        def abortTransaction(self): self.Objects, self.open = self.open, None  # noqa: N802

    doc = Document()
    sys.modules["FreeCAD"] = types.SimpleNamespace(ActiveDocument=doc, Vector=Vector, Rotation=Rotation, Placement=Placement, Matrix=None)
    sys.modules["FreeCADGui"] = types.SimpleNamespace(Selection=types.SimpleNamespace(getSelection=lambda: []))
    return doc


if __name__ == "__main__":
    unittest.main()
