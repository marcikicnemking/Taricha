"""FreeCAD adapter: thin Python bridge to the Rust core over local IPC.

Runs inside FreeCAD (FreeCAD module available). Reads real document/object
data via the FreeCAD Python API and forwards it to studio-core's bridge-hub.
No logic lives here — it is an adapter, not an engine.

License: LGPL-2.1-or-later (FreeCAD is LGPL-2.1-or-later).
"""

import array
import base64
import math
import os
import re
import tempfile
import time

try:
    import taricha_code  # beside this file in the add-on
except ImportError:
    taricha_code = None


def get_scene_info() -> dict:
    """Basic document metadata: active document name and object count."""
    try:
        import FreeCAD  # noqa: PLC0415 — only available inside FreeCAD
    except ImportError:
        return {"error": "FreeCAD not available (run inside FreeCAD)"}

    doc = FreeCAD.ActiveDocument
    if doc is None:
        return {"error": "no active document"}

    return {
        "document": doc.Name,
        "object_count": len(doc.Objects),
    }


def get_active_part() -> dict:
    """The active object's name and type."""
    try:
        import FreeCAD  # noqa: PLC0415
    except ImportError:
        return {"error": "FreeCAD not available (run inside FreeCAD)"}

    doc = FreeCAD.ActiveDocument
    if doc is None:
        return {"error": "no active document"}

    obj = doc.ActiveObject
    if obj is None:
        return {"error": "no active object"}

    return {
        "name": obj.Name,
        "type": obj.TypeId,
    }


def get_selection() -> dict:
    """Names of the currently selected objects."""
    try:
        import FreeCAD  # noqa: F401, PLC0415
    except ImportError:
        return {"error": "FreeCAD not available (run inside FreeCAD)"}

    import FreeCADGui  # noqa: PLC0415

    selection = FreeCADGui.Selection.getSelection()
    return {"objects": [obj.Name for obj in selection]}


def get_state() -> dict:
    """What Taricha shows for a linked FreeCAD."""
    import FreeCAD  # noqa: PLC0415

    doc = FreeCAD.ActiveDocument
    if doc is None:
        return {"document": None}
    return {
        "document": doc.Label,
        "file": doc.FileName or None,
        "objects": len(doc.Objects),
        "parts": [o.Label for o in doc.Objects][:50],
        "selected": get_selection()["objects"][:50],
    }


def get_view() -> dict:
    """A picture of the 3D view (Viewer mode)."""
    import FreeCADGui  # noqa: PLC0415

    doc = FreeCADGui.ActiveDocument
    view = doc.ActiveView if doc else None
    if not hasattr(view, "saveImage"):
        return {"error": "No 3D view is open in FreeCAD"}
    width, height = view.getSize()
    scale = min(1.0, 960 / max(width, 1))
    handle, path = tempfile.mkstemp(suffix=".png")
    os.close(handle)
    try:
        view.saveImage(path, max(1, int(width * scale)), max(1, int(height * scale)), "Current")
        with open(path, "rb") as f:
            image = f.read()
    finally:
        os.remove(path)
    return {"image": base64.b64encode(image).decode("ascii"), "type": "image/png", "title": doc.Document.Label}


COMMANDS = {
    "get_state": get_state,
    "get_view": get_view,
    "get_scene_info": get_scene_info,
    "get_active_part": get_active_part,
    "get_selection": get_selection,
}


class FreeCadHost(taricha_code.Host if taricha_code else object):
    """How a connection's code, models and files get into FreeCAD.

    Each part carries a hidden tag "<connection>:<its name>", so a copy the
    user makes (it has another name) is the user's own and stays.
    """

    MADE = "StudioCode"
    FROM = "StudioFrom"

    def __init__(self):
        self._documents = {}  # connection -> documents its code opened
        self._shapes = {}     # (document, object) -> (stamp, points, triangles, shape)
        self._exact = {}      # connection -> (sign, shapes) as last asked, for model_step
        self._works_in = {}   # connection -> the document it follows or fills
        self._places = {}     # (connection, label) -> where the file put the part

    @staticmethod
    def _document():
        import FreeCAD  # noqa: PLC0415

        return FreeCAD.ActiveDocument or FreeCAD.newDocument("Taricha")

    def _own_document(self, key):
        """The document the connection began with, also when another is in front."""
        import FreeCAD  # noqa: PLC0415

        d = FreeCAD.listDocuments().get(self._works_in.get(key))
        if d is None and key in self._works_in:
            raise ValueError("The document this connection works in was closed. Stop it and start it again")
        return d

    def look(self):
        import FreeCAD  # noqa: PLC0415

        if not FreeCAD.listDocuments():
            self._document()
        return {(d.Name, o.Name) for d in FreeCAD.listDocuments().values() for o in d.Objects}, set(FreeCAD.listDocuments())

    def _tag(self, o, tag, key, name=None):
        if tag not in o.PropertiesList:
            o.addProperty("App::PropertyString", tag, "Taricha", "Made by a Taricha connection", 4)
        setattr(o, tag, "%s:%s" % (key, name or o.Name))

    def keep(self, key, before, tag=MADE):
        import FreeCAD  # noqa: PLC0415

        objects, documents = before
        new = []
        for d in FreeCAD.listDocuments().values():
            if d.Name not in documents and d.FileName:
                continue  # the code opened a saved file: what is in it is the user's
            for o in d.Objects:
                if (d.Name, o.Name) not in objects:
                    self._tag(o, tag, key)
                    new.append(o)
        opened = [name for name in FreeCAD.listDocuments() if name not in documents]
        if opened:
            self._documents.setdefault(key, []).extend(opened)
        return new

    def _remove(self, key, tag):
        import FreeCAD  # noqa: PLC0415

        for d in FreeCAD.listDocuments().values():
            names = [o.Name for o in d.Objects if getattr(o, tag, None) == "%s:%s" % (key, o.Name)]
            # Last made first: later parts are built on earlier ones.
            for name in reversed(names):
                if d.getObject(name) is not None:
                    d.removeObject(name)

    def clean(self, key):
        import FreeCAD  # noqa: PLC0415

        self._remove(key, self.MADE)
        for name in self._documents.pop(key, []):
            d = FreeCAD.listDocuments().get(name)
            # A document the user added to or saved is theirs now.
            if d is not None and not d.Objects and not d.FileName:
                FreeCAD.closeDocument(name)

    def done(self, first):
        import FreeCAD  # noqa: PLC0415

        for d in FreeCAD.listDocuments().values():
            if first or d.isTouched():
                d.recompute()

    @staticmethod
    def _fit():
        import FreeCADGui  # noqa: PLC0415

        FreeCADGui.SendMsgToActiveView("ViewFit")

    @staticmethod
    def _triangles(o, place):
        """(points, triangles) of a part in the document's own place."""
        shape = (o.Mesh if hasattr(o, "Mesh") else o.Shape).copy()
        shape.Placement = place
        return shape.Topology if hasattr(o, "Mesh") else shape.tessellate(0.1)

    def _followed(self, request):
        """The document, the names of the parts to follow (None: all of them) and the parts."""
        import FreeCAD  # noqa: PLC0415
        import FreeCADGui  # noqa: PLC0415

        key = str(request.get("key"))
        if request.get("first"):
            self._works_in.pop(key, None)  # it was started just now
        d = self._own_document(key) or FreeCAD.ActiveDocument
        if d is None:
            raise ValueError("Open a document in FreeCAD")
        self._works_in[key] = d.Name

        def solid(o):
            if self.FROM in o.PropertiesList or getattr(o, "TypeId", "") in ("App::Plane", "Part::DatumPlane"):
                return False  # not the endless planes to draw on, which each group has
            if hasattr(o, "Mesh"):
                return True
            shape = getattr(o, "Shape", None)
            if shape is None or shape.isNull() or not shape.Faces:
                return False
            # A Body shows its last step: the steps themselves would double it.
            parent = o.getParentGeoFeatureGroup() if hasattr(o, "getParentGeoFeatureGroup") else None
            return parent is None or parent.TypeId != "PartDesign::Body"

        names = request.get("names")
        if request.get("all"):
            # Not a group: the parts in it are in the list themselves.
            chosen, names = [o for o in d.Objects if o.ViewObject and o.ViewObject.Visibility and not self._group(o) and solid(o)], None
        else:
            if not names:
                def whole(o):
                    body = o.getParentGeoFeatureGroup() if hasattr(o, "getParentGeoFeatureGroup") else None
                    return body if body is not None and body.TypeId == "PartDesign::Body" else o

                names = list(dict.fromkeys(o.Name for o in map(whole, FreeCADGui.Selection.getSelection()) if solid(o)))
                if not names:
                    raise ValueError("Select the part to send in FreeCAD")
            chosen = [o for o in (d.getObject(n) for n in names) if o is not None and solid(o)]
            if not chosen:
                raise ValueError("The parts this connection follows aren't in this document. Stop it, or edit it to follow others")
        return d, names, chosen

    @staticmethod
    def _group(o):
        return hasattr(o, "isDerivedFrom") and o.isDerivedFrom("App::Part")

    def _made_of(self, o):
        """The shapes behind a part, each with its place. FreeCAD makes the one of a link or a group again at each look."""
        how = str([getattr(o, name, None) for name in ("ScaleVector", "ElementCount", "PlacementList")])  # a link can be larger, or several
        o = o.getLinkedObject(True) if hasattr(o, "getLinkedObject") else o
        if self._group(o):
            inside = [c for c in o.Group if c.ViewObject and c.ViewObject.Visibility and hasattr(c, "Placement")]
            return [(shape, how + str(c.Placement.toMatrix()) + spot) for c in inside for shape, spot in self._made_of(c)]
        return [(o.Shape, how)] if hasattr(o, "Shape") else []

    def model_step(self, request):
        """Write the parts to follow into a STEP file, with their exact shapes. "wait" while they still change, unless they are quick to write."""
        import Import  # noqa: PLC0415
        import Part  # noqa: PLC0415

        d, names, chosen = self._followed(request)
        if not d.FileName:
            raise ValueError("Save the document in FreeCAD first. The STEP file goes beside it")
        chosen = [o for o in chosen if not hasattr(o, "Mesh")]
        if not chosen:
            raise ValueError("These parts are meshes, which have no exact shape. Choose solid parts")
        places = [self._place(o) for o in chosen]
        shapes = [self._made_of(o) for o in chosen]
        sig = str(hash(tuple((o.Label, tuple((s.hashCode(), spot) for s, spot in made), str(p.toMatrix())) for o, made, p in zip(chosen, shapes, places))))
        head = {"names": names, "sig": sig, "file": d.FileName}
        if sig == request.get("sig"):
            return dict(head, same=True)
        # The shapes are kept too: a hash is an address, which must not be used again.
        before, self._exact[request["key"]] = self._exact.get(request["key"]), (sig, shapes)
        moved = before is None or before[0] != sig
        if not request.get("path") or (moved and not request.get("quick")):
            return dict(head, sig=request.get("sig"), wait=True)
        path = taricha_code.local_path(request)
        # Written beside it first, so that nobody reads half a file.
        handle, half = tempfile.mkstemp(suffix=".step", dir=os.path.dirname(path))
        os.close(handle)
        try:
            if all(not self._group(o) and str(o.Placement.toMatrix()) == str(p.toMatrix()) for o, p in zip(chosen, places)):
                Import.export(chosen, half)
            else:
                # shortcut: parts in a group that was moved lose their names, because Import.export leaves them where the group was.
                placed = [o.Shape.copy() for o in chosen]
                for s, p in zip(placed, places):
                    s.Placement = p
                Part.makeCompound(placed).exportStep(half)
            if request.get("new") and os.path.lexists(path):
                raise ValueError("%s is there already" % os.path.basename(path))
            os.replace(half, path)
        finally:
            if os.path.exists(half):
                os.remove(half)
        return head

    def model_out(self, request):
        """The parts to follow as triangles, or "same" when nothing changed."""
        d, names, chosen = self._followed(request)
        objects, points = [], 0
        for o in chosen:
            place = self._place(o)
            made = self._made_of(o)
            stamp = ([(s.hashCode(), spot) for s, spot in made], str(place.toMatrix()))
            kept = self._shapes.get((d.Name, o.Name))
            if kept is None or not made or kept[0] != stamp:
                corners, triangles = self._triangles(o, place)
                # The shape is kept too: its hash is an address, which must not be used again.
                kept = self._shapes[(d.Name, o.Name)] = (stamp, array.array("f", [n for p in corners for n in (p[0], p[1], p[2])]),
                                                         array.array("i", [i for t in triangles for i in t]), made)
            points += len(kept[1]) // 3
            if points > 400000:
                raise ValueError("this is over 400,000 points, too much to send live")
            if kept[1]:
                objects.append((o.Label, kept[1], kept[2]))
        sig = taricha_code.signature(objects)
        head = {"names": names, "sig": sig, "unit": "mm", "per_unit": 1}
        return dict(head, same=True) if sig == request.get("sig") else dict(head, objects=taricha_code.packed(objects))

    def model_in(self, request):
        """Show the other app's parts; ones already here only change shape."""
        import FreeCAD  # noqa: PLC0415
        import Mesh  # noqa: PLC0415 - FreeCAD's own

        key = str(request["key"])
        if not request["objects"] and FreeCAD.ActiveDocument is None:
            return {"parts": 0}  # nothing to take out: don't open a document for that
        if request.get("first"):
            self._works_in.pop(key, None)
        d = self._own_document(key) or self._document()
        self._works_in[key] = d.Name
        there = {}
        for o in d.Objects:
            tag = getattr(o, self.FROM, None)
            if isinstance(tag, str) and tag.startswith(key + ":"):
                there.setdefault(tag[len(key) + 1:], o)
        first = not there
        used = {}
        for part in request["objects"]:
            used[part["name"]] = n = used.get(part["name"], 0) + 1
            name = part["name"] if n == 1 else "%s #%d" % (part["name"], n)
            points = [FreeCAD.Vector(*p) for p in taricha_code.unpack(part["vertices"], "f", request["scale"])]
            mesh = Mesh.Mesh((points, taricha_code.unpack(part["triangles"], "i")))
            o = there.pop(name, None)
            if o is None:
                o = d.addObject("Mesh::Feature", "FromStudio")
                o.Label = part["name"]
                self._tag(o, self.FROM, key, name)
            place = o.Placement
            o.Mesh = mesh
            o.Placement = place
        for o in there.values():
            d.removeObject(o.Name)
        d.recompute()
        if first:
            self._fit()
        return {"parts": len(request["objects"])}

    def file_in(self, request):
        """Read a file again with FreeCAD's own reader for it."""
        import importlib  # noqa: PLC0415

        import FreeCAD  # noqa: PLC0415

        path, key = taricha_code.local_path(request), str(request["key"])
        ending = path.rsplit(".", 1)[-1].lower()
        readers = FreeCAD.getImportType(ending)
        if not readers:
            raise ValueError("This FreeCAD can't read .%s files" % ending)
        d = FreeCAD.listDocuments().get(self._works_in.get(key)) or self._document()
        self._works_in[key] = d.Name
        earlier = [o.Name for o in d.Objects if getattr(o, self.FROM, "").startswith(key + ":")]
        labels = {n: d.getObject(n).Label for n in earlier}
        places = {labels[n]: d.getObject(n).Placement.copy() for n in earlier if hasattr(d.getObject(n), "Placement")}
        # Out of the way, so the new parts get the same labels.
        for n in earlier:
            d.getObject(n).Label = labels[n] + "_old"
        before = self.look()
        try:
            importlib.import_module(readers[0]).insert(path, d.Name)
        except Exception:
            for n in earlier:
                d.getObject(n).Label = labels[n]
            raise
        new = self.keep(key, before, self.FROM)
        for name in reversed(earlier):
            if d.getObject(name) is not None:
                d.removeObject(name)
        if len(new) == len(earlier):
            for n, o in zip(earlier, new):
                if o.Label not in places:
                    o.Label = labels[n]
        for o in new:
            if hasattr(o, "Mesh") and (request["scale"] != 1 or request.get("up") == "y"):
                mesh, matrix = o.Mesh.copy(), FreeCAD.Matrix()
                matrix.scale(request["scale"], request["scale"], request["scale"])
                if request.get("up") == "y":
                    matrix.rotateX(1.5707963267948966)
                mesh.transform(matrix)
                o.Mesh = mesh
            if hasattr(o, "Placement"):
                read, was = o.Placement.copy(), self._places.get((key, o.Label))
                self._places[(key, o.Label)] = read
                # Only when the user moved it: else it goes where the file says.
                if o.Label in places and not (was is not None and places[o.Label].isSame(was, 1e-6)):
                    o.Placement = places[o.Label]
        d.recompute()
        if not earlier:
            self._fit()
        return {"parts": len(new)}

    # Formulas: a spreadsheet called Formulas, name beside value. FreeCAD works it out.

    @staticmethod
    def _sheet():
        import FreeCAD  # noqa: PLC0415

        d = FreeCAD.ActiveDocument
        return next((o for o in d.Objects if o.TypeId == "Spreadsheet::Sheet" and hasattr(o, "taricha_formulas")), None) if d else None

    def model_formulas_in(self, request):
        s = self._sheet()
        if s is None:
            s = self._document().addObject("Spreadsheet::Sheet", "Formulas")
            s.addProperty("App::PropertyString", "taricha_formulas", "Taricha", "Made by Taricha")
        s.clearAll()
        for i, r in enumerate(request["rows"], 1):
            s.set("A%d" % i, r["name"])
            s.set("B%d" % i, "=" + (r["formula"] or ("%r %s" % (r["value"], r["unit"])).strip()))
            s.setAlias("B%d" % i, r["alias"])
        s.taricha_formulas = "\n".join("%s\t%s" % (r["alias"], r["unit"]) for r in request["rows"])
        s.Document.recompute()
        return {"where": s.Name}

    def model_example(self, request):
        """A box whose sides follow the formulas box_length, box_width and box_height."""
        import FreeCAD  # noqa: PLC0415
        import FreeCADGui  # noqa: PLC0415

        s = self._sheet()
        if s is None or any(s.getCellFromAlias(n) is None for n in ("box_length", "box_width", "box_height")):
            raise ValueError("The formulas of the example aren't in FreeCAD")
        d = s.Document
        box = next((o for o in d.Objects if hasattr(o, "taricha_example")), None)
        if box is None:
            right = [o.Shape.BoundBox.XMax for o in d.Objects if hasattr(o, "Shape") and not o.Shape.isNull() and o.Shape.Faces]
            box = d.addObject("Part::Box", "ExampleBox")
            box.Label = "Example box"
            box.addProperty("App::PropertyString", "taricha_example", "Taricha", "Made by Taricha")
            box.Placement.Base = FreeCAD.Vector(max(right) + 100 if right else 0, 0, 0)  # beside what is there, not in it
            for side, name in (("Length", "box_length"), ("Width", "box_width"), ("Height", "box_height")):
                box.setExpression(side, "%s.%s" % (s.Name, name))
        d.recompute()
        FreeCADGui.Selection.clearSelection()
        FreeCADGui.Selection.addSelection(box)  # ready for Measure the part
        FreeCADGui.SendMsgToActiveView("ViewAxo")  # from above a box is only a rectangle
        self._fit()
        return {"name": box.Label}

    def model_formulas_out(self, request):
        s = self._sheet()
        if s is None:
            return {"gone": True}
        values = {}
        for line in s.taricha_formulas.splitlines():
            alias, unit = line.split("\t")
            value = s.get(alias)
            values[alias] = float(value.getValueAs(unit)) if unit and hasattr(value, "getValueAs") else float(value)
        return {"values": values}

    # The user's own formulas: spreadsheet cells with an alias, variable sets,
    # and the formulas in the parts themselves.

    def _own(self, d=None):
        """Name -> (object, alias or property, what is written there or None)."""
        import FreeCAD  # noqa: PLC0415

        d, found = d or FreeCAD.ActiveDocument, []
        for o in d.Objects if d else ():
            if hasattr(o, "taricha_formulas"):
                continue
            if o.TypeId == "Spreadsheet::Sheet":
                for cell in o.getUsedCells():
                    alias = o.getAlias(cell)
                    if alias:
                        found.append((o, alias, o.getContents(cell).lstrip("'=").strip(), alias))
            written = {path.lstrip("."): text for path, text, *_ in o.ExpressionEngine}
            mine = o.PropertiesList if o.TypeId == "App::VarSet" else []
            for path in [*mine, *(p for p in written if p not in mine)]:
                found.append((o, path, written.get(path), path if path in mine else "%s_%s" % (o.Name, path)))
        plain = [re.sub(r"\W+", "_", f[3], flags=re.ASCII).strip("_") for f in found]
        names = {}
        for (o, path, text, _), name in zip(found, plain):
            names.setdefault("%s_%s" % (o.Name, name) if plain.count(name) > 1 else name, (o, path, text))
        return names

    @staticmethod
    def _at(o, path):
        value = o.get(path) if o.TypeId == "Spreadsheet::Sheet" else o.evalExpression(path)
        # Kept in mm, kg, s, A, K and degrees.
        if not hasattr(value, "Unit"):
            return (float(value), "") if isinstance(value, (int, float)) and not isinstance(value, bool) else None
        powers = [int(n) for n in value.Unit.Signature]
        length, mass, time, current, heat, amount, light, angle = powers
        if amount or light:
            return None
        up = [(u, n) for u, n in (("m", length), ("kg", mass), ("s", time), ("K", heat), ("A", current)) if n]
        unit = "*".join("%s^%d" % (u, n) for u, n in up if n > 0) + "".join("/%s^%d" % (u, -n) for u, n in up if n < 0)
        unit = "1" + unit if unit.startswith("/") else unit
        return float(value.Value) / 1000 ** length * math.radians(1) ** angle, unit or ("rad" if angle else "")

    def model_formulas_own(self, request):
        own = self._own()
        where = {}
        for name, (o, path, _) in own.items():
            for whose in (o.Name, "<<%s>>" % o.Label, o.Label):
                where["%s.%s" % (whose, path)] = name
        rows = []
        for name, (o, path, text) in own.items():
            try:
                got = self._at(o, path)
            except Exception:  # noqa: BLE001 - FreeCAD raises its own kinds for a cell with a mistake
                continue
            if got is None:
                continue
            if text is not None:
                here = {p: n for n, (other, p, _) in own.items() if other == o}
                text = re.sub(r"<<[^>]*>>\.[\w.]+|(?<![\w.])[A-Za-z_][\w.]*", lambda m: where.get(m[0]) or here.get(m[0].lstrip(".")) or m[0], text)
                text = text.replace("\u00b0", " deg").replace("\u00b5", "u")
            elif got[1] in ("m^1", "rad"):  # as FreeCAD shows it
                text = "%.12g mm" % (got[0] * 1000) if got[1] == "m^1" else "%.12g deg" % math.degrees(got[0])
            rows.append({"name": name, "text": text, "value": got[0], "unit": got[1]})
        return {"rows": rows}

    def _number(self, o, path, text):
        """(number, unit) as the user wrote it, or None for a formula and what isn't a number."""
        import FreeCAD  # noqa: PLC0415

        number = re.fullmatch(r"([-+]?[\d.]+(?:[eE][-+]?\d+)?)\s*(.*)", text or "")
        try:
            value, base = self._at(o, path)
            if not base:
                return (value, "") if text is None or number and not number[2] else None
            unit = (number[2] if number else "") or {"m^1": "mm", "rad": "deg"}.get(base, base)
            value = float(FreeCAD.Units.Quantity("%r %s" % (value, base)).getValueAs(unit))
            # "5 mm + 3 mm" starts with a number too, but isn't one.
            return (value, unit) if text is None or number and math.isclose(value, float(number[1]), rel_tol=1e-6, abs_tol=1e-9) else None
        except Exception:  # noqa: BLE001 - FreeCAD raises its own kinds for what isn't a unit
            return None

    @staticmethod
    def _write(o, path, text, value, unit):
        new = "%r %s" % (value, unit) if unit else "%r" % value
        if o.TypeId == "Spreadsheet::Sheet":
            o.set(path, "=" + new)
        elif text is None:
            setattr(o, path, new if unit else type(getattr(o, path))(value))
        else:
            o.setExpression(path, new)

    def model_formulas_set(self, request):
        import FreeCAD  # noqa: PLC0415

        own = self._own()
        for name, value in request["values"].items():
            o, path, text = own.get(name, (None, "", None))
            number = o and self._number(o, path, text)
            if not number:  # a formula isn't the user's number
                continue
            _, base = self._at(o, path)
            if base:
                value = float(FreeCAD.Units.Quantity("%r %s" % (value, base)).getValueAs(number[1]))
            self._write(o, path, text, value, number[1])
        if own:
            FreeCAD.ActiveDocument.recompute()
        return {}

    # Which number gives the shape the user made of a copy in the other app.
    # Tried on a hidden copy of the part, so the user's document never changes.

    TRY_FOR = 3.0  # seconds: FreeCAD stands still meanwhile

    def _sent(self, request):
        """The connection's document and the part of that name in it."""
        d = self._own_document(str(request["key"]))
        parts = [o for o in d.getObjectsByLabel(request["part"]) if self.FROM not in o.PropertiesList] if d else []
        if len(parts) != 1:
            raise ValueError("%s parts in FreeCAD are called %s" % (len(parts) or "No", request["part"]))
        return d, parts[0]

    def model_size_find(self, request):
        import FreeCAD  # noqa: PLC0415
        import numpy as np  # noqa: PLC0415 - comes with FreeCAD

        d, o = self._sent(request)
        want = np.array(taricha_code.unpack(request["vertices"], "f", request["scale"]))
        front = FreeCAD.ActiveDocument or d
        trial = FreeCAD.newDocument("TarichaTrial", "TarichaTrial", True, True)  # hidden, and never saved
        try:
            FreeCAD.setActiveDocument(front.Name)
            part = trial.copyObject(o, True)
            carries = self._place(o).multiply(o.Placement.inverse())  # what it is in stays behind
            numbers = []
            for name, (whose, path, text) in self._own(d).items():
                there, number = trial.getObject(whose.Name), self._number(whose, path, text)
                named = whose.TypeId in ("App::VarSet", "Spreadsheet::Sheet")
                if named and number and there is not None and there.Label == whose.Label:
                    numbers.append((name, (there, path, text), *number))
            until = time.monotonic() + self.TRY_FOR

            def shown(it, place):
                points, triangles = self._triangles(it, place)
                return np.array([tuple(p) for p in points]).reshape(-1, 3), triangles

            def build():
                if time.monotonic() > until:
                    raise ValueError("%s takes FreeCAD too long to build, so its sizes can't be tried" % o.Label)
                old = part.Shape
                trial.recompute()
                if not part.isValid() or part.Shape.isNull() or part.Shape.isSame(old):
                    return None
                return shown(part, carries.multiply(part.Placement))[0]

            def paired(points, built):
                """`built` in the order of `points`: FreeCAD lists the corners anew each time. None when they aren't the same ones."""
                if built is None or built.shape != points.shape:
                    return None
                near = []
                for some in np.array_split(points, len(points) // 1000 + 1):
                    near.append(((built ** 2).sum(axis=1) - 2 * some @ built.T).argmin(axis=1))
                near = np.concatenate(near)
                return built[near] if len(np.unique(near)) == len(near) else None

            def exact(it, place):
                box = it.Shape.copy()
                box.Placement = place
                box = box.BoundBox
                return np.array([box.XLength, box.YLength, box.ZLength, it.Shape.Area, it.Shape.Volume])

            was, triangles = shown(o, self._place(o))
            cut = np.array(taricha_code.unpack(request["triangles"], "i"))
            if was.shape != want.shape or set(map(frozenset, cut.tolist())) != set(map(frozenset, triangles)):
                raise ValueError("Points were added or taken away on %s. Only moved points and a new scale can be found" % o.Label)

            def measured(points):
                a, b, c = (points[cut[:, i]] for i in range(3))
                cross = np.cross(b - a, c - a)
                return np.array([*np.ptp(points, axis=0), np.linalg.norm(cross, axis=1).sum() / 2, (a * cross).sum() / 6])

            least = 1e-6 * np.abs(want).max() + 1e-4  # mm: what Blender's own numbers round off
            if not numbers or np.abs(want - was).max() <= least:
                return {"fits": []}
            sizes, goal = measured(was), measured(want)
            rough = np.abs(exact(o, self._place(o)) - sizes)

            def moves(at, value, unit):
                """How far each point goes when the number grows by 1."""
                step = max(abs(value) * 1e-4, 1e-4)
                for step in (step, -step):
                    self._write(*at, value + step, unit)
                    points = paired(was, build())
                    self._write(*at, value, unit)
                    if points is not None:
                        return (points - was) / step
                return None

            def solve(at, value, unit, pace, free):
                x, points, whole = value, was, np.abs(free(want - was)).max()
                near = 0.01 * whole + least
                for _ in range(5):
                    left, w = free(want - points), free(pace)
                    if whole <= least or (w * w).sum() < 1e-12:
                        return None
                    new = x + float((w * left).sum() / (w * w).sum())
                    # 70, not 69.99987; and a hand that wasn't steady makes it less exact.
                    loose = min(max(2e-4 * abs(new - value), np.abs(left - w * (new - x)).max() / np.abs(w).max()), 2e-3 * abs(new - value))
                    new = next((r for r in (round(new, n) for n in range(9)) if abs(r - new) <= loose), new)
                    off = np.abs(left - w * (new - x)).max()
                    if off > 0.6 * whole or new == x:
                        return None
                    self._write(*at, new, unit)
                    built = build()
                    if built is None:
                        return None
                    if built.shape != was.shape:  # a bigger circle gets more corners: compare what doesn't depend on them
                        slack = 0.01 * np.abs(goal - sizes) + 2 * max(1, abs(new / value) if value else 1) ** 2 * rough + 1e-5 * np.abs(sizes) + least
                        fits = np.abs(exact(part, carries.multiply(part.Placement)) - goal) <= slack
                        return new if off <= near and fits.all() else None
                    built = paired(points + pace * (new - x), built)
                    if built is None:
                        return None
                    if np.abs(free(want - built)).max() <= near:
                        return new
                    pace, x, points = (built - points) / (new - x), new, built
                return None

            paces = [moves(*n[1:]) for n in numbers]
            # Where it is first. Else the same shape elsewhere: pulled at its other side.
            for free in (lambda a: a), (lambda a: a - a.mean(axis=0)):
                fits = []
                for (name, at, value, unit), pace in zip(numbers, paces):
                    if pace is not None:
                        new = solve(at, value, unit, pace, free)
                        self._write(*at, value, unit)
                        if new is not None:
                            fits.append({"name": name, "was": value, "value": new, "unit": unit})
                if fits:
                    break
            return {"fits": fits}
        finally:
            FreeCAD.closeDocument(trial.Name)
            FreeCAD.setActiveDocument(front.Name)

    def model_size_set(self, request):
        """Change the number the user said yes to. One undo step; all goes back when the part can't be built."""
        d, o = self._sent(request)
        whose, path, text = self._own(d).get(request["name"], (None, "", None))
        number = whose and self._number(whose, path, text)
        if not number or number[1] != request["unit"] or not math.isclose(number[0], request["was"], rel_tol=1e-6, abs_tol=1e-9):
            raise ValueError("%s was changed in FreeCAD meanwhile. Look for the size again" % request["name"])
        d.openTransaction("Taricha")
        try:
            self._write(whose, path, text, request["value"], number[1])
            d.recompute()
            if not o.isValid():
                raise ValueError("FreeCAD can't build %s with that size" % o.Label)
        except Exception:
            d.abortTransaction()
            d.recompute()
            raise
        d.commitTransaction()
        return {}

    @staticmethod
    def _picked():
        import FreeCADGui  # noqa: PLC0415

        picked = [o for o in FreeCADGui.Selection.getSelection() if hasattr(o, "Shape") or hasattr(o, "Mesh")]
        if not picked:
            raise ValueError("Select a part in FreeCAD")
        return picked

    def model_measure(self, request):
        """Size, surface and volume of the picked part in metres."""
        o = self._picked()[0]
        shape = o.Mesh if hasattr(o, "Mesh") else o.Shape
        box = shape.BoundBox
        closed = shape.isSolid() if hasattr(o, "Mesh") else bool(shape.Solids)
        return {"name": o.Label, "x": box.XLength / 1e3, "y": box.YLength / 1e3, "z": box.ZLength / 1e3,
                "area": shape.Area / 1e6, "volume": shape.Volume / 1e9 if closed else None}

    def model_material(self, request):
        picked = self._picked()
        for o in picked:
            o.ViewObject.ShapeColor = tuple(request["color"])
        return {"parts": len(picked)}

    # What the AI assistant sees and does, after the user allowed it. A part is called by its label

    # The numbers that make each kind of part, and the axis each one goes along.
    SIDES = {"Part::Box": {"Length": 0, "Width": 1, "Height": 2}, "Part::Sphere": {"Radius": 0}, "Part::Cylinder": {"Radius": 0, "Height": 2},
             "Part::Cone": {"Radius1": 0, "Radius2": 0, "Height": 2}, "Part::Torus": {"Radius1": 0, "Radius2": 0}}
    MADE_AS = {"box": "Part::Box", "ball": "Part::Sphere", "cylinder": "Part::Cylinder", "cone": "Part::Cone", "ring": "Part::Torus"}

    @staticmethod
    def _body(o):
        up = o.getParentGeoFeatureGroup() if hasattr(o, "getParentGeoFeatureGroup") else None
        return up if up is not None and up.TypeId == "PartDesign::Body" else None

    @staticmethod
    def _parts(d):
        # By kind: asking each one for its shape takes long in a big document.
        kinds = "Part::Feature", "Mesh::Feature"
        return [o for o in d.Objects if any(map(o.isDerivedFrom, kinds)) and not o.isDerivedFrom("Part::Part2DObject")] if d else []

    @staticmethod
    def _box(o):
        """Centre and size along the part's own axes, in mm."""
        import FreeCAD  # noqa: PLC0415

        if not hasattr(o, "Mesh") and o.Shape.isNull():
            return FreeCAD.Vector(), (0, 0, 0)  # FreeCAD couldn't make it
        shape = (o.Mesh if hasattr(o, "Mesh") else o.Shape).copy()
        shape.Placement = FreeCAD.Placement()
        box = shape.BoundBox
        return box.Center, (box.XLength, box.YLength, box.ZLength)

    @staticmethod
    def _place(o):
        return o.getGlobalPlacement() if hasattr(o, "getGlobalPlacement") else o.Placement

    def _measured(self, o):
        """`size` is along the part's own axes: `turn` says how it stands."""
        (middle, size), place = self._box(o), self._place(o)
        out = {"name": o.Label, "size": [round(s / 1e3, 6) for s in size], "at": [round(n / 1e3, 6) for n in tuple(place.multVec(middle))]}
        turn = [round(math.radians(n), 4) + 0.0 for n in reversed(place.Rotation.toEuler())]
        return dict(out, turn=turn) if any(turn) else out

    def model_see(self, request):
        import FreeCAD  # noqa: PLC0415
        import FreeCADGui  # noqa: PLC0415

        picked = {o.Name for o in FreeCADGui.Selection.getSelection()}
        parts = [o for o in self._parts(FreeCAD.ActiveDocument) if o.Name in picked or (o.ViewObject and o.ViewObject.Visibility)]
        return taricha_code.seen([o for o in parts if not self._body(o)], lambda o: o.Name in picked, self._measured)

    @staticmethod
    def called(o):
        return o.Label

    def _may(self, o, step):
        if self._twice[o.Label] > 1:
            raise ValueError("%d parts are called %s. Give them names of their own first" % (self._twice[o.Label], o.Label))
        if self._body(o):
            raise ValueError("%s is a step of the body %s. Change it in FreeCAD" % (o.Label, self._body(o).Label))
        change = taricha_code.PLACING & set(step)
        if change or step["do"] == "delete":
            if o.ExpressionEngine:
                raise ValueError("a formula drives %s. Change the formula instead" % o.Label)
        if change and getattr(o, "MapMode", "Deactivated") != "Deactivated":
            raise ValueError("%s is attached to another part and goes where that is" % o.Label)
        if {"size", "scale"} & change and o.TypeId not in (*self.SIDES, "Part::Feature", "Mesh::Feature"):
            raise ValueError("%s is made from other parts, so its size is theirs. Change those" % o.Label)

    def model_act(self, request):
        import collections  # noqa: PLC0415

        import FreeCAD  # noqa: PLC0415

        d = FreeCAD.ActiveDocument
        parts = {o.Label: o for o in self._parts(d)}
        self._twice = collections.Counter(o.Label for o in self._parts(d))
        steps = taricha_code.checked(request.get("steps"), parts, 0.1, self._may)
        new, d = d is None, self._document()
        undo, d.UndoMode = d.UndoMode, 1  # also when the user switched it off: it takes back what fails
        d.openTransaction("Taricha")
        try:
            names = taricha_code.carry_out(steps, parts, self)
            d.recompute()
        except Exception:
            d.abortTransaction()
            if new:
                FreeCAD.closeDocument(d.Name)
            else:
                d.recompute()
                d.UndoMode = undo
            raise
        d.commitTransaction()
        d.UndoMode = undo
        return {"names": names}

    @staticmethod
    def _work_out(o):
        o.recompute()
        if not o.isValid():
            raise ValueError("FreeCAD can't make %s with these numbers" % o.Label)

    def step_add(self, step):
        import FreeCAD  # noqa: PLC0415

        kind, r, h = step["kind"], step.get("r", 0) * 1e3, step.get("h", 0) * 1e3
        o = self._document().addObject(self.MADE_AS[kind], kind.capitalize())
        o.Label = step["name"]
        middle = FreeCAD.Vector(0, 0, h / 2)
        if kind == "box":
            o.Length, o.Width, o.Height = size = [n * 1e3 for n in step["size"]]
            middle = FreeCAD.Vector(*size) * 0.5
        elif kind == "ball":
            o.Radius = r
        elif kind == "ring":
            o.Radius1, o.Radius2 = r, step["thick"] * 1e3
        elif kind == "cylinder":
            o.Radius, o.Height = r, h
        else:
            o.Radius1, o.Radius2, o.Height = r, 0, h
        self._put(o, middle, FreeCAD.Vector(*step["at"]) * 1e3, self._turn(step))
        self._work_out(o)
        if "color" in step and o.ViewObject:
            o.ViewObject.ShapeColor = tuple(step["color"])
        return o

    @staticmethod
    def _turn(step):
        import FreeCAD  # noqa: PLC0415

        return FreeCAD.Rotation(*(math.degrees(n) for n in reversed(step.get("turn", (0, 0, 0)))))  # about z, y, x

    def _put(self, o, middle, at, turn):
        """Turn a part so, with its centre (on its own axes) at this place in the document."""
        import FreeCAD  # noqa: PLC0415

        carries = self._place(o).multiply(o.Placement.inverse())  # what it is in, such as an assembly
        o.Placement = carries.inverse().multiply(FreeCAD.Placement(at - turn.multVec(middle), turn))

    def step_change(self, o, step):
        import FreeCAD  # noqa: PLC0415

        if taricha_code.PLACING & set(step):
            (middle, size), place = self._box(o), self._place(o)
            at = FreeCAD.Vector(*step["at"]) * 1e3 if "at" in step else place.multVec(middle)
            at = at + FreeCAD.Vector(*step.get("move", (0, 0, 0))) * 1e3
            by = [step.get("scale", 1.0)] * 3
            if "size" in step:  # a flat part stays flat
                by = [b * n * 1e3 / s if s > 1e-6 else b for b, n, s in zip(by, step["size"], size)]
            if {"size", "scale"} & set(step):
                self._stretch(o, by)
            # Everything grows from the part's own zero point, so its centre does too.
            self._put(o, FreeCAD.Vector(*(m * b for m, b in zip(tuple(middle), by))), at, self._turn(step).multiply(place.Rotation))
            self._work_out(o)
        if "color" in step and o.ViewObject:
            o.ViewObject.ShapeColor = tuple(step["color"])
        if "rename" in step:
            o.Label = step["rename"]

    def _stretch(self, o, by):
        import FreeCAD  # noqa: PLC0415

        sides = self.SIDES.get(o.TypeId)
        if sides:
            alike = by if len(set(sides.values())) == 1 else by[:2] if o.TypeId != "Part::Box" else by[:1]
            if max(alike) > min(alike) * 1.0001:
                raise ValueError("%s is round: its %s must change by the same factor" % (o.Label, "sizes" if len(alike) == 3 else "width and depth"))
            for name, axis in sides.items():
                setattr(o, name, getattr(o, name).Value * by[axis])
            return
        matrix, place = FreeCAD.Matrix(), o.Placement
        matrix.scale(*by)
        shape = (o.Mesh if hasattr(o, "Mesh") else o.Shape).copy()
        shape.Placement = FreeCAD.Placement()
        if hasattr(o, "Mesh"):
            shape.transform(matrix)
            o.Mesh = shape
        else:
            if by[0] == by[1] == by[2]:
                shape.scale(by[0])
            else:  # this makes free-form faces of round ones, so only when it must
                shape = shape.transformGeometry(matrix)
            o.Shape = shape
        o.Placement = place

    def step_delete(self, o):
        for other in o.InList:
            if o not in getattr(other, "Group", []):  # a folder doesn't need it
                raise ValueError("%s is made from %s. Delete that first" % (other.Label, o.Label))
        if hasattr(o, "removeObjectsFromDocument"):
            o.removeObjectsFromDocument()  # the steps of a body
        o.Document.removeObject(o.Name)


_live = None


def start_link(taricha_live):
    """Called by the add-on (InitGui.py) when FreeCAD starts."""
    global _live
    if _live:
        return
    import FreeCAD  # noqa: PLC0415
    from PySide import QtCore  # noqa: PLC0415 - FreeCAD's own alias for its PySide

    link = taricha_live.LiveLink("freecad", "FreeCAD", ".".join(FreeCAD.Version()[:2]), COMMANDS, FreeCadHost()).start()
    _live = (link, taricha_live.qt_timer(QtCore.QTimer, QtCore.Qt, link))
