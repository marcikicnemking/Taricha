"""Blender adapter: thin Python bridge to the Rust core over local IPC.

Runs inside Blender (bpy available). Reads real mesh/scene data via the
Blender Python API and forwards it to studio-core's bridge-hub. No logic
lives here — it is an adapter, not an engine.

As a Blender add-on it holds a live link: while it is enabled it connects
to Taricha on 127.0.0.1:8765 (retrying every few seconds while the
Taricha is closed) and answers Taricha's requests. Requests run on
Blender's main thread through bpy.app.timers, since bpy is not thread-safe.
License: GPL-3.0-or-later (Blender is GPL-3.0-or-later).
"""

# Blender reads bl_info before anything else in the file, so it stays above the imports.
# ruff: noqa: E402

bl_info = {
    "name": "Taricha link",
    "author": "Taricha",
    "version": (0, 4, 0),
    "blender": (3, 0, 0),
    "location": "Connects by itself while enabled",
    "description": "Links Blender to Taricha and runs the connections you start there",
    "category": "System",
}

import array
import base64
import contextlib
import itertools
import json
import math
import os
import queue
import re
import socket
import struct
import sys
import threading
import time
import zlib

try:
    import taricha_link_code as taricha_code  # beside this file in Blender's add-ons folder
except ImportError:
    taricha_code = None

HUB_HOST = "127.0.0.1"
HUB_PORT = 8765
SOCKET_TIMEOUT = 10  # seconds
BRIDGE_VERSION = "1"
TOOL_VERSION = "unknown"


def get_active_mesh() -> dict:
    """Export the active Blender mesh as a simple data dict."""
    try:
        import bpy  # noqa: PLC0415 — only available inside Blender
    except ImportError:
        return {"error": "bpy not available (run inside Blender)"}

    obj = bpy.context.active_object
    if obj is None or obj.type != "MESH":
        return {"error": "no active mesh object"}

    mesh = obj.data
    if mesh is None:
        return {"error": "mesh data is None"}
    verts = [[round(v.co.x, 6), round(v.co.y, 6), round(v.co.z, 6)] for v in mesh.vertices]
    faces = [[v for v in poly.vertices] for poly in mesh.polygons]
    return {
        "object": obj.name,
        "vertices": verts,
        "faces": faces,
        "vertex_count": len(verts),
        "face_count": len(faces),
    }


def get_scene_info() -> dict:
    """Basic scene metadata."""
    try:
        import bpy  # noqa: PLC0415 — only available inside Blender
    except ImportError:
        return {"error": "bpy not available (run inside Blender)"}

    scene = bpy.context.scene
    return {
        "scene": scene.name,
        "frame_start": scene.frame_start,
        "frame_end": scene.frame_end,
        "fps": scene.render.fps,
    }


def get_state() -> dict:
    """What Taricha shows for a linked Blender: the scene and the selection."""
    info = get_scene_info()
    if "error" in info:
        return info
    import bpy  # noqa: PLC0415

    ctx = bpy.context
    info["file"] = bpy.data.filepath or None
    info["objects"] = len(ctx.scene.objects)
    info["selected"] = [o.name for o in getattr(ctx, "selected_objects", None) or []][:50]
    active = getattr(ctx, "active_object", None)
    info["active"] = active.name if active else None
    return info


VIEW_WIDTH = 960  # pixels; the height follows the shape of the 3D view


def _png(width: int, height: int, rgba: bytes) -> bytes:
    """Pack bottom-up RGBA pixels as a PNG (top-down, without alpha)."""
    rgb = bytearray(width * height * 3)
    for channel in range(3):
        rgb[channel::3] = rgba[channel::4]
    stride = width * 3
    rows = b"".join(b"\0" + bytes(rgb[y * stride:(y + 1) * stride]) for y in range(height - 1, -1, -1))

    def chunk(kind: bytes, data: bytes) -> bytes:
        return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))

    head = struct.pack(">IIBBBBB", width, height, 8, 2, 0, 0, 0)
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", head) + chunk(b"IDAT", zlib.compress(rows, 1)) + chunk(b"IEND", b"")


def get_view() -> dict:
    """A picture of the biggest 3D view, drawn off screen (Viewer mode)."""
    import bpy  # noqa: PLC0415
    import gpu  # noqa: PLC0415

    views = [(w, a) for w in bpy.context.window_manager.windows for a in w.screen.areas if a.type == "VIEW_3D"]
    if not views:
        return {"error": "No 3D view is open in Blender"}
    window, area = max(views, key=lambda v: v[1].width * v[1].height)
    region = next(r for r in area.regions if r.type == "WINDOW")
    space = area.spaces.active
    width = min(VIEW_WIDTH, region.width)
    height = max(1, round(width * region.height / region.width))
    offscreen = gpu.types.GPUOffScreen(width, height)
    try:
        offscreen.draw_view3d(window.scene, window.view_layer, space, region, space.region_3d.view_matrix,
                              space.region_3d.window_matrix, do_color_management=True)
        with offscreen.bind():
            pixels = gpu.state.active_framebuffer_get().read_color(0, 0, width, height, 4, 0, "UBYTE")
        pixels.dimensions = width * height * 4
        png = _png(width, height, bytes(pixels))
    finally:
        offscreen.free()
    return {"image": base64.b64encode(png).decode("ascii"), "type": "image/png", "title": window.scene.name}


COMMANDS = {
    "get_state": get_state,
    "get_view": get_view,
    "get_scene_info": get_scene_info,
    "get_active_mesh": get_active_mesh,
}

RETRY_SECONDS = 3


class BlenderHost(taricha_code.Host if taricha_code else object):
    """How a connection's code, models and files get into Blender.

    Each part carries a tag "<connection>:<its name>". A part the user renames
    or copies no longer fits its tag, so it is the user's own and stays.
    """

    MADE = "taricha_code"
    FROM = "taricha_from"
    READERS = {
        "stl": ("wm.stl_import", True), "obj": ("wm.obj_import", True), "ply": ("wm.ply_import", True),
        "gltf": ("import_scene.gltf", False), "glb": ("import_scene.gltf", False), "fbx": ("wm.fbx_import", False),
        "usd": ("wm.usd_import", False), "usda": ("wm.usd_import", False), "usdc": ("wm.usd_import", False),
        "usdz": ("wm.usd_import", False), "abc": ("wm.alembic_import", False), "svg": ("import_curve.svg", False),
    }

    def __init__(self):
        self._put = {}  # (connection, part) -> what its copy looked like when it came

    @contextlib.contextmanager
    def working(self):
        """Blender's tools (bpy.ops) need a window to work in; a timer has none."""
        import bpy  # noqa: PLC0415

        for window in bpy.context.window_manager.windows:
            for area in window.screen.areas:
                if area.type == "VIEW_3D":
                    region = next(r for r in area.regions if r.type == "WINDOW")
                    with bpy.context.temp_override(window=window, area=area, region=region):
                        yield
                    return
        yield

    def look(self):
        import bpy  # noqa: PLC0415

        return set(bpy.data.objects.keys()), bpy.data.filepath

    def keep(self, key, before, tag=MADE):
        import bpy  # noqa: PLC0415

        before, opened = before
        if bpy.data.filepath != opened:
            return []  # the code opened another file: what is in it is the user's
        if len(bpy.data.objects) == len(before) and before.issuperset(bpy.data.objects.keys()):
            return []
        new = [o for o in bpy.data.objects if o.name not in before]
        for o in new:
            o[tag] = "%s:%s" % (key, o.name)
        return new

    def _tagged(self, key, tag):
        import bpy  # noqa: PLC0415

        return [o for o in bpy.data.objects if o.get(tag) == "%s:%s" % (key, o.name)]

    @staticmethod
    def _remove(objects):
        import bpy  # noqa: PLC0415

        # Only the data they leave unused, never other unused data of the user.
        data = {o.data for o in objects if o.data is not None}
        if objects:
            bpy.data.batch_remove(objects)  # one by one takes ten times as long in a big scene
        gone = [d for d in data if d.users == 0]
        if gone:
            bpy.data.batch_remove(gone)

    def clean(self, key):
        import bpy  # noqa: PLC0415

        if bpy.context.mode != "OBJECT" and bpy.ops.object.mode_set.poll():
            bpy.ops.object.mode_set(mode="OBJECT")
        self._remove(self._tagged(key, self.MADE))

    def done(self, first):
        import bpy  # noqa: PLC0415

        if first and bpy.ops.ed.undo_push.poll():
            bpy.ops.ed.undo_push(message="Taricha")
        for window in bpy.context.window_manager.windows:
            for area in window.screen.areas:
                if area.type == "VIEW_3D":
                    area.tag_redraw()

    @staticmethod
    def _unit():
        """Metres in one Blender unit."""
        import bpy  # noqa: PLC0415

        units = bpy.context.scene.unit_settings
        return 1.0 if units.system == "NONE" else units.scale_length

    def model_out(self, request):
        """The parts to follow as triangles, or "same" when nothing changed."""
        import bpy  # noqa: PLC0415
        import numpy as np  # noqa: PLC0415 - comes with Blender

        layer = bpy.context.view_layer
        shapes = ("MESH", "CURVE", "SURFACE", "META", "FONT")
        ours = [o for o in layer.objects if o.type in shapes and self.FROM not in o]
        names = request.get("names")
        if request.get("all"):
            chosen, names = [o for o in ours if o.visible_get()], None
        else:
            if not names:
                picked = [o for o in ours if o.select_get()] or [o for o in ours if o == layer.objects.active]
                if not picked:
                    raise ValueError("Select the part to send in Blender")
                names = [o.name for o in picked]
            chosen = [o for o in ours if o.name in names]
            if not chosen:
                raise ValueError("The parts this connection follows aren't in the open file. Stop it, or edit it to follow others")
        depsgraph = bpy.context.evaluated_depsgraph_get()
        objects, points = [], 0
        for o in chosen:
            if o.mode == "EDIT":
                o.update_from_editmode()
            seen = o.evaluated_get(depsgraph)
            mesh = seen.to_mesh()
            if mesh is None:
                continue
            try:
                mesh.calc_loop_triangles()
                points += len(mesh.vertices)
                if points > 400000:
                    raise ValueError("this is over 400,000 points, too much to send live")
                co = np.empty(len(mesh.vertices) * 3, "f")
                mesh.vertices.foreach_get("co", co)
                tris = np.empty(len(mesh.loop_triangles) * 3, "i")
                mesh.loop_triangles.foreach_get("vertices", tris)
            finally:
                seen.to_mesh_clear()
            if not len(tris):
                continue
            place = np.array(seen.matrix_world)
            co = co.reshape(-1, 3) @ place[:3, :3].T + place[:3, 3]
            if np.linalg.det(place[:3, :3]) < 0:
                tris = tris.reshape(-1, 3)[:, ::-1]
            objects.append((o.name, np.ascontiguousarray(co, "<f4"), np.ascontiguousarray(tris, "<i4")))
        sig = taricha_code.signature(objects)
        head = {"names": names, "sig": sig, "unit": "m", "per_unit": self._unit()}
        return dict(head, same=True) if sig == request.get("sig") else dict(head, objects=taricha_code.packed(objects))

    def model_in(self, request):
        """Show the other app's parts; ones already here only change shape."""
        import bpy  # noqa: PLC0415

        key, title = str(request["key"]), "From %s" % request["from"]
        scale = request["scale"] / self._unit()
        there = self._copies(key)
        folder = bpy.data.collections.get(title)
        if folder is None:
            folder = bpy.data.collections.new(title)
        if folder.name not in bpy.context.scene.collection.children:
            bpy.context.scene.collection.children.link(folder)
        used = {}
        for part in request["objects"]:
            used[part["name"]] = n = used.get(part["name"], 0) + 1
            name = part["name"] if n == 1 else "%s #%d" % (part["name"], n)
            points = taricha_code.unpack(part["vertices"], "f", scale)
            triangles = taricha_code.unpack(part["triangles"], "i")
            o = there.pop(name, None)
            if o is None or o.type != "MESH":
                o = bpy.data.objects.new(part["name"], bpy.data.meshes.new(part["name"]))
                o[self.FROM] = "%s:%s" % (key, name)
                folder.objects.link(o)
            if o.mode == "EDIT":
                raise ValueError("Leave Edit Mode on %s so it can change" % o.name)
            o.data.clear_geometry()
            o.data.from_pydata(points, [], triangles)
            o.data.update()
            self._put[key, name] = zlib.crc32(self._corners(o))
        self._remove(list(there.values()))
        self.done(False)
        return {"parts": len(request["objects"])}

    def _copies(self, key):
        """Name -> the copy that connection put here."""
        import bpy  # noqa: PLC0415

        there = {}
        for o in bpy.data.objects:
            tag = o.get(self.FROM)
            if isinstance(tag, str) and tag.startswith(key + ":"):
                there.setdefault(tag[len(key) + 1:], o)
        return there

    @staticmethod
    def _corners(o):
        co = array.array("f", bytes(len(o.data.vertices) * 12))
        o.data.vertices.foreach_get("co", co)
        return co

    def model_size_out(self, request):
        """The copy whose shape the user changed, with its scale. Where it stands and how it is turned isn't its shape."""
        key, changed = str(request["key"]), {}
        for name, o in self._copies(key).items():
            if o.type != "MESH":
                continue
            if o.mode == "EDIT":
                o.update_from_editmode()
            if any(abs(s - 1) > 1e-6 for s in o.scale) or zlib.crc32(self._corners(o)) != self._put.get((key, name)):
                changed[name] = o
        if not changed:
            raise ValueError("No copy has another shape yet. Move points of one in Edit Mode or scale it, then try again")
        picked = changed if len(changed) == 1 else {n: o for n, o in changed.items() if o.select_get()}
        if len(picked) != 1:
            raise ValueError("%d copies have another shape. Select one of them in Blender" % len(changed))
        (name, o), = picked.items()
        o.data.calc_loop_triangles()
        cut = array.array("i", bytes(len(o.data.loop_triangles) * 12))
        o.data.loop_triangles.foreach_get("vertices", cut)
        corners = array.array("f", [n * s for n, s in zip(self._corners(o), itertools.cycle(o.scale))])
        return {"part": name, "unit": "m", "per_unit": self._unit(),
                "vertices": base64.b64encode(corners).decode("ascii"), "triangles": base64.b64encode(cut).decode("ascii")}

    def model_size_done(self, request):
        """FreeCAD took the size: the exact shape is on its way, and would be scaled again."""
        import bpy  # noqa: PLC0415

        o = self._copies(str(request["key"])).get(request["part"])
        if o is not None:
            if o.mode == "EDIT" and bpy.ops.object.mode_set.poll():
                bpy.ops.object.mode_set(mode="OBJECT")
            o.scale = (1, 1, 1)
        return {}

    def file_in(self, request):
        """Read a file again; a part the user moved stays where it was put."""
        import bpy  # noqa: PLC0415

        path = taricha_code.local_path(request)
        ending = path.rsplit(".", 1)[-1].lower()
        name, scales = self.READERS[ending]
        group, tool = name.split(".")
        reader = getattr(getattr(bpy.ops, group), tool)
        key = str(request["key"])
        with self.working():
            if bpy.context.mode != "OBJECT" and bpy.ops.object.mode_set.poll():
                bpy.ops.object.mode_set(mode="OBJECT")
            earlier = self._tagged(key, self.FROM)
            places = {o.name: (o.matrix_basis.copy(), list(o.data.materials) if hasattr(o.data, "materials") else []) for o in earlier}
            names = {o.name for o in earlier}
            put = {o.name: list(o.get("taricha_place", [])) for o in earlier}
            # Out of the way, so the new parts get the same names.
            for o in earlier:
                o.name = o.name + ".old"
            before, opened = self.look()
            try:
                scale = request["scale"] / self._unit()
                options = {"global_scale": scale} if scales else {}
                if scales and request.get("up"):
                    options.update({"z": {"up_axis": "Z", "forward_axis": "Y"}, "y": {"up_axis": "Y", "forward_axis": "NEGATIVE_Z"}}[request["up"]])
                reader(filepath=path, **options)
            except Exception:
                for o, old in zip(earlier, places):
                    o.name = old
                raise
            self._remove(earlier)
            new = self.keep(key, (before - {n + ".old" for n in names}, opened), self.FROM)
            for o in new:
                read = [n for row in o.matrix_basis for n in row]
                o["taricha_place"] = read
                if o.name in places:
                    # Only when the user moved it: else it goes where the file says.
                    now, was = [n for row in places[o.name][0] for n in row], put[o.name]
                    if len(was) != 16 or any(abs(a - b) > 1e-5 for a, b in zip(now, was)):
                        o.matrix_basis = places[o.name][0]
                    if hasattr(o.data, "materials") and not len(o.data.materials):
                        for m in places[o.name][1]:
                            o.data.materials.append(m)
            self.done(True)
        return {"parts": len(new)}

    # Formulas: an empty called Formulas carries them as custom properties. The
    # numbers are the user's to change; the rest are drivers Blender works out.

    @staticmethod
    def _formulas():
        import bpy  # noqa: PLC0415

        return next((o for o in bpy.data.objects if o.get("taricha_formulas")), None)

    def model_formulas_in(self, request):
        import bpy  # noqa: PLC0415

        o = self._formulas()
        if o is None:
            o = bpy.data.objects.new("Formulas", None)
            o["taricha_formulas"] = 1
            o.empty_display_size = 0.2
        if not o.users_scene:  # new, or taken out of the scene: Blender keeps it in the file then
            bpy.context.scene.collection.objects.link(o)
        rows = request["rows"]
        names = {r["alias"] for r in rows}
        for name in [k for k in o.keys() if k not in names and k in o.get("taricha_names", "").split()]:
            o.driver_remove('["%s"]' % name)
            del o[name]
        metres = self._unit() == 1.0
        for r in rows:
            name, path = r["alias"], '["%s"]' % r["alias"]
            if r["formula"] is None:
                o.driver_remove(path)
            if o.get(name) is None or r["formula"] is None:
                o[name] = float(r["value"])
            kind = "ANGLE" if r["angle"] else "DISTANCE" if r["length"] and metres else "NONE"
            o.id_properties_ui(name).update(subtype=kind, description=r["formula"] or "Change it here or in Taricha" + (": %s" % r["unit"] if r["unit"] else ""))
        for r in rows:
            if r["formula"] is None:
                continue
            path = '["%s"]' % r["alias"]
            driver = o.driver_add(path).driver
            words = set(re.findall(r"[A-Za-z_]\w*", r["formula"]))
            if driver.expression == r["formula"] and {v.name for v in driver.variables} == words & (names | {"fps"}):
                continue
            for v in list(driver.variables):
                driver.variables.remove(v)
            driver.type = "SCRIPTED"
            for word in sorted(words & (names | {"fps"})):
                v = driver.variables.new()
                v.name = word
                if word == "fps" and word not in names:
                    v.targets[0].id_type = "SCENE"
                    v.targets[0].id, v.targets[0].data_path = bpy.context.scene, "render.fps"
                else:
                    v.targets[0].id, v.targets[0].data_path = o, '["%s"]' % word
            driver.expression = r["formula"]
        o["taricha_names"] = " ".join(sorted(names))
        o.update_tag()
        self.done(True)
        return {"where": o.name}

    def model_example(self, request):
        """A box whose sides follow the formulas box_length, box_width and box_height."""
        import bpy  # noqa: PLC0415
        import mathutils  # noqa: PLC0415

        ours, scene = self._formulas(), bpy.context.scene
        sides = ("box_length", "box_width", "box_height")
        if ours is None or any(n not in ours for n in sides):
            raise ValueError("The formulas of the example aren't in Blender")
        box = next((o for o in scene.objects if o.get("taricha_example")), None)
        if box is None:
            unit = self._unit()
            corners = [(x, y, z) for z in (0, 1) for x, y in ((0, 0), (1, 0), (1, 1), (0, 1))]
            mesh = bpy.data.meshes.new("Example box")
            mesh.from_pydata(corners, [], [(3, 2, 1, 0), (4, 5, 6, 7), (0, 1, 5, 4), (1, 2, 6, 5), (2, 3, 7, 6), (3, 0, 4, 7)])
            # Beside what is there, not in it.
            right = [(o.matrix_world @ mathutils.Vector(c)).x for o in scene.objects if o.type == "MESH" for c in o.bound_box]
            box = bpy.data.objects.new("Example box", mesh)
            box["taricha_example"] = 1
            box.location.x = max(right) + 0.1 / unit if right else 0.0
            scene.collection.objects.link(box)
            for i, name in enumerate(sides):
                driver = box.driver_add("scale", i).driver
                driver.type = "SCRIPTED"
                v = driver.variables.new()
                v.name = name
                v.targets[0].id, v.targets[0].data_path = ours, '["%s"]' % name
                driver.expression = name if unit == 1.0 else "%s / %r" % (name, unit)
        bpy.context.view_layer.update()
        if bpy.context.mode == "OBJECT" and box.name in bpy.context.view_layer.objects:
            for o in bpy.context.selected_objects:
                o.select_set(False)
            box.select_set(True)
            bpy.context.view_layer.objects.active = box
            for window in bpy.context.window_manager.windows:
                for area in window.screen.areas:
                    region = next((r for r in area.regions if r.type == "WINDOW"), None)
                    if area.type == "VIEW_3D" and region:
                        with bpy.context.temp_override(window=window, area=area, region=region):
                            bpy.ops.view3d.view_selected()
        self.done(True)
        return {"name": box.name}

    def model_formulas_out(self, request):
        import bpy  # noqa: PLC0415

        o = self._formulas()
        if o is None or not o.users_scene:
            return {"gone": True}
        scene = bpy.context.scene
        seen = o.evaluated_get(bpy.context.evaluated_depsgraph_get())
        worked = {d.data_path for d in o.animation_data.drivers} if o.animation_data else set()
        # Blender doesn't work it out again by itself when a script sets a number.
        if any(o.get(n) != seen.get(n) for n in o.get("taricha_names", "").split() if '["%s"]' % n not in worked):
            o.update_tag()
            seen = o.evaluated_get(bpy.context.evaluated_depsgraph_get())
        return {"values": {n: float(seen[n]) for n in o.get("taricha_names", "").split() if isinstance(seen.get(n), (int, float))},
                "t": scene.frame_current / scene.render.fps}

    # The user's own formulas: numbers in custom properties, and drivers.

    def _own(self):
        """Name -> (whose it is, its path, its driver), the same name for the same place each time."""
        import bpy  # noqa: PLC0415

        ours, found = self._formulas(), []
        for o in [bpy.context.scene, *bpy.context.scene.objects]:
            if o == ours:
                continue
            drivers = {(d.data_path, d.array_index): d.driver for d in o.animation_data.drivers} if o.animation_data else {}
            for key in o.keys():
                path = '["%s"]' % key
                if not key.startswith(("taricha_", "_")) and isinstance(o.get(key), (int, float)):
                    found.append((o, path, drivers.pop((path, 0), None), key))
            for (path, at), d in drivers.items():
                try:
                    value = o.path_resolve(path)
                except ValueError:
                    continue
                many = not isinstance(value, (int, float)) and hasattr(value, "__len__")
                if isinstance(value[at] if many else value, (int, float)):
                    found.append((o, "%s[%d]" % (path, at) if many else path, d, path.split(".")[-1] + ("_" + "xyzw"[at] if many and at < 4 else "")))
        plain = [re.sub(r"\W+", "_", f[3], flags=re.ASCII).strip("_") for f in found]
        names = {}
        for (o, path, driver, _), name in zip(found, plain):
            if plain.count(name) > 1 or not path.startswith("["):  # width stays width, but whose location?
                name = re.sub(r"\W+", "_", "%s_%s" % (o.name, name), flags=re.ASCII).strip("_")
            names.setdefault("n" + name if name[:1].isdigit() else name, (o, path, driver))
        return names

    def model_formulas_own(self, request):
        import bpy  # noqa: PLC0415

        scene = bpy.context.scene
        fps = scene.render.fps / scene.render.fps_base
        graph = bpy.context.evaluated_depsgraph_get()
        own = self._own()
        # Blender doesn't work it out again by itself when a script sets a number.
        old = [o for o, path, driver in own.values() if driver is None and o.path_resolve(path) != o.evaluated_get(graph).path_resolve(path)]
        for o in old:
            o.update_tag()
        if old:
            graph = bpy.context.evaluated_depsgraph_get()
        where = {(o.name, path): name for name, (o, path, _) in own.items()}
        rows = {}

        def add(name, o, path, text=None):
            # As it is now: Blender works a driver out in a copy of the object.
            value = (o if text is None else o.evaluated_get(graph)).path_resolve(path)
            unit = ""
            if text is None and path.startswith("["):
                kind = o.id_properties_ui(path[2:-2]).as_dict().get("subtype")
                unit = {"DISTANCE": "m", "ANGLE": "rad"}.get(kind, "")
            rows[name] = {"name": name, "text": text, "value": float(value), "unit": unit}

        for name, (o, path, driver) in own.items():
            text = None
            if driver is not None:
                text, words = "?", {}
                for v in driver.variables:
                    to = v.targets[0]
                    if v.type != "SINGLE_PROP" or to.id is None:
                        break
                    if to.id == scene and to.data_path in ("render.fps", "frame_current"):
                        words[v.name] = "%r" % fps if to.data_path == "render.fps" else "(t * %r / 1 s)" % fps
                        continue
                    key = (to.id.name, to.data_path)
                    if key not in where:  # moved by hand, for one: it goes along as a number
                        extra = re.sub(r"\W+", "_", "%s_%s" % (to.id.name, re.sub(r"\[([0-3])\]$", lambda m: "_" + "xyzw"[int(m[1])], to.data_path)), flags=re.ASCII).strip("_")
                        if extra in own or not to.id.name[:1].isalpha():
                            break
                        try:
                            add(extra, to.id, to.data_path)
                        except (TypeError, ValueError):
                            break
                        where[key] = extra
                    words[v.name] = where[key]
                else:
                    words.setdefault("frame", "(t * %r / 1 s)" % fps)
                    if driver.type == "SCRIPTED":
                        text = re.sub(r"(?<![\w.])[A-Za-z_]\w*", lambda m: words.get(m[0], m[0]), driver.expression)
                    elif driver.type in ("SUM", "AVERAGE") and driver.variables:
                        text = "(%s)" % " + ".join(words[v.name] for v in driver.variables)
                        text += " / %d" % len(driver.variables) if driver.type == "AVERAGE" else ""
            add(name, o, path, text)
        return {"rows": list(rows.values()), "t": scene.frame_current / fps}

    def model_formulas_set(self, request):
        own = self._own()
        for name, value in request["values"].items():
            o, path, driver = own.get(name, (None, "", None))
            if o is not None and driver is None:  # what a driver works out isn't the user's to set
                key = path[2:-2]
                o[key] = int(value) if isinstance(o[key], int) and value == int(value) else float(value)
                o.update_tag()
        self.done(True)
        return {}

    @staticmethod
    def _picked():
        import bpy  # noqa: PLC0415

        layer = bpy.context.view_layer
        picked = [o for o in layer.objects if o.select_get()] or [o for o in layer.objects if o == layer.objects.active]
        picked = [o for o in picked if o.type in ("MESH", "CURVE", "SURFACE", "META", "FONT")]
        if not picked:
            raise ValueError("Select a part in Blender")
        return picked

    def model_measure(self, request):
        """Size, surface and volume of the picked part in metres, as it is with its modifiers."""
        import bmesh  # noqa: PLC0415
        import bpy  # noqa: PLC0415

        o = self._picked()[0]
        seen = o.evaluated_get(bpy.context.evaluated_depsgraph_get())
        mesh, shape = seen.to_mesh(), bmesh.new()
        try:
            shape.from_mesh(mesh)
            shape.transform(seen.matrix_world)
            if not shape.faces:
                raise ValueError("%s has no surface to measure" % o.name)
            unit = self._unit()
            sides = [max(v.co[i] for v in shape.verts) - min(v.co[i] for v in shape.verts) for i in range(3)]
            closed = all(e.is_manifold for e in shape.edges)
            return {"name": o.name, "x": sides[0] * unit, "y": sides[1] * unit, "z": sides[2] * unit,
                    "area": sum(f.calc_area() for f in shape.faces) * unit ** 2,
                    # Only a closed shape holds something.
                    "volume": abs(shape.calc_volume(signed=True)) * unit ** 3 if closed else None}
        finally:
            shape.free()
            seen.to_mesh_clear()

    def model_material(self, request):
        import bpy  # noqa: PLC0415

        picked = [o for o in self._picked() if hasattr(o.data, "materials")]
        look = bpy.data.materials.get(request["name"]) or self._look(request["name"], request["color"], float(request["metal"]), request["roughness"])
        for o in picked:
            o.active_material = look
        self.done(True)
        return {"parts": len(picked)}

    @staticmethod
    def _look(name, color, metal, roughness):
        import bpy  # noqa: PLC0415

        look = bpy.data.materials.new(name)
        look.use_nodes = True
        color = (*color, 1.0)
        look.diffuse_color, look.metallic, look.roughness = color, metal, roughness
        shader = next((n for n in look.node_tree.nodes if n.type == "BSDF_PRINCIPLED"), None)
        for what, value in (("Base Color", color), ("Metallic", metal), ("Roughness", roughness)):
            if shader and what in shader.inputs:
                shader.inputs[what].default_value = value
        return look

    # What the AI assistant sees and does, after the user allowed it

    @staticmethod
    def _parts():
        import bpy  # noqa: PLC0415

        return [o for o in bpy.context.view_layer.objects if o.type in ("MESH", "CURVE", "SURFACE", "META", "FONT")]

    @staticmethod
    def _box(o):
        """Centre and size along the part's own axes, before its scale."""
        sides = [(min(c), max(c)) for c in zip(*o.bound_box)]
        return [(a + b) / 2 for a, b in sides], [b - a for a, b in sides]

    def _measured(self, o):
        """`size` is along the part's own axes, as Blender's Dimensions: `turn` says how it stands."""
        from mathutils import Vector  # noqa: PLC0415

        unit, place = self._unit(), o.matrix_world
        middle, size = self._box(o)
        out = {"name": o.name, "size": [round(s * place.col[i].to_3d().length * unit, 6) for i, s in enumerate(size)],
               "at": [round(n * unit, 6) for n in place @ Vector(middle)]}
        turn = [round(n, 4) + 0.0 for n in place.to_euler("XYZ")]
        return dict(out, turn=turn) if any(turn) else out

    def model_see(self, request):
        return taricha_code.seen([o for o in self._parts() if o.visible_get()], lambda o: o.select_get(), self._measured)

    @staticmethod
    def called(o):
        return o.name

    @staticmethod
    def _may(o, step):
        if o.library:
            raise ValueError("%s comes from another file, so it can't change here" % o.name)
        if o.mode != "OBJECT":
            raise ValueError("Leave %s Mode on %s so it can change" % (o.mode.replace("_", " ").title(), o.name))
        moves = o.animation_data and any(d.data_path.startswith(("location", "rotation", "scale", "delta_")) for d in o.animation_data.drivers)
        if moves and (step["do"] == "delete" or taricha_code.PLACING & set(step)):
            raise ValueError("a formula drives %s. Change the formula instead" % o.name)

    def model_act(self, request):
        import bpy  # noqa: PLC0415

        layer = bpy.context.view_layer
        layer.update()
        # The user's own part when one from a linked file has the same name.
        parts = {o.name: o for o in sorted(self._parts(), key=lambda o: o.library is None)}
        steps = taricha_code.checked(request.get("steps"), parts, 1.0, self._may)
        self._back, self._gone = [], []  # how to take each change back; what goes at the end
        try:
            names = taricha_code.carry_out(steps, parts, self)
        except Exception:
            for back in reversed(self._back):
                back()
            raise
        if self._gone:
            layer.update()
            # What hung on a deleted part stays where it is.
            left = [(o, o.matrix_world.copy()) for o in bpy.data.objects if o.parent and o.parent in self._gone and o not in self._gone]
            self._remove(self._gone)
            for o, place in left:
                o.matrix_world = place
        self._back, self._gone = [], []
        self.done(True)
        return {"names": names}

    def step_add(self, step):
        import bmesh  # noqa: PLC0415
        import bpy  # noqa: PLC0415
        from mathutils import Euler, Matrix, Vector  # noqa: PLC0415

        unit, kind = self._unit(), step["kind"]
        r, h, thick = (step.get(n, 0) / unit for n in ("r", "h", "thick"))
        mesh = bpy.data.meshes.new(step["name"])
        o = bpy.data.objects.new(step["name"], mesh)
        self._back.append(lambda: self._remove([o]))
        shape = bmesh.new()  # not bpy.ops: those need the right mode and window
        try:
            if kind == "box":
                bmesh.ops.create_cube(shape, size=1, matrix=Matrix.Diagonal([n / unit for n in step["size"]]).to_4x4())
            elif kind == "ball":
                bmesh.ops.create_uvsphere(shape, u_segments=32, v_segments=16, radius=r)
            elif kind == "ring":
                around, tube = 64, 24
                turns = [Matrix.Rotation(math.tau * i / around, 3, "Z") for i in range(around)]
                dots = [Vector((r + thick * math.cos(math.tau * i / tube), 0, thick * math.sin(math.tau * i / tube))) for i in range(tube)]
                rows = [[shape.verts.new(turn @ dot) for dot in dots] for turn in turns]
                for i, row in enumerate(rows):
                    after = rows[(i + 1) % around]
                    for j in range(tube):
                        k = (j + 1) % tube
                        shape.faces.new((row[j], after[j], after[k], row[k]))
            else:
                bmesh.ops.create_cone(shape, cap_ends=True, segments=64, radius1=r, radius2=r if kind == "cylinder" else 0, depth=h)
            for face in shape.faces:
                face.smooth = kind != "box" and len(face.verts) < 5  # not the flat ends
            shape.to_mesh(mesh)
        finally:
            shape.free()
        bpy.context.scene.collection.objects.link(o)
        o.matrix_world = Matrix.Translation([n / unit for n in step["at"]]) @ Euler(step.get("turn", (0, 0, 0))).to_matrix().to_4x4()
        if "color" in step:
            self._paint(o, step["color"])
        return o

    def step_change(self, o, step):
        import bpy  # noqa: PLC0415
        from mathutils import Euler, Matrix, Vector  # noqa: PLC0415

        if taricha_code.PLACING & set(step):
            if o.parent:
                bpy.context.view_layer.update()  # an earlier step may have moved what carries it
            ways = "location", "rotation_euler", "rotation_quaternion", "rotation_axis_angle", "scale"
            was = [(way, getattr(o, way)[:]) for way in ways]
            self._back.append(lambda: [setattr(o, way, value) for way, value in was])
            unit, place = self._unit(), o.matrix_world.copy()
            middle, size = self._box(o)
            by = [step.get("scale", 1.0)] * 3
            if "size" in step:  # a flat part stays flat
                by = [b * n / unit / (s * place.col[i].to_3d().length) if s else b for i, (b, n, s) in enumerate(zip(by, step["size"], size))]
            to = Vector(step["at"]) / unit if "at" in step else place @ Vector(middle)
            to += Vector(step.get("move", (0, 0, 0))) / unit
            shape = Euler(step.get("turn", (0, 0, 0))).to_matrix() @ place.to_3x3() @ Matrix.Diagonal(by)
            o.matrix_world = Matrix.Translation(to - shape @ Vector(middle)) @ shape.to_4x4()
        if "color" in step:
            self._paint(o, step["color"])
        if "rename" in step:
            self._rename(o, step["rename"])

    def step_delete(self, o):
        self._gone.append(o)
        self._rename(o, "taricha-gone")  # its name is free for a later step

    def _rename(self, o, name):
        was = o.name
        self._back.append(lambda: setattr(o, "name", was))
        o.name = name

    def _paint(self, o, color):
        """A material of its own, on the part and not on its mesh, which others may share."""
        if not o.material_slots:
            o.data.materials.append(None)
            self._back.append(lambda: o.data.materials.clear())  # pop() leaves the part its place
        # Blender counts colours by light, not as the screen shows them.
        look = self._look(o.name, [c / 12.92 if c <= 0.04045 else ((c + 0.055) / 1.055) ** 2.4 for c in color], 0.0, 0.5)
        was = []
        for slot in o.material_slots:
            link, slot.link = slot.link, "OBJECT"
            was.append((link, slot.material))
            slot.material = look

        def back():
            import bpy  # noqa: PLC0415

            for slot, (link, material) in zip(o.material_slots, was):
                slot.material = material
                slot.link = link
            bpy.data.materials.remove(look)

        self._back.append(back)

    # Saving a motion

    def motion_start(self, key):
        self._frames, self._motion_key = [], key

    def motion_frame(self):
        import bpy  # noqa: PLC0415

        layer = bpy.context.view_layer
        layer.update()
        self._frames.append({o.name: (o.matrix_local.copy(), o.matrix_world.copy()) for o in layer.objects})

    def motion_save(self, fps, request):
        import csv  # noqa: PLC0415
        import math  # noqa: PLC0415

        import bpy  # noqa: PLC0415

        frames, self._frames = self._frames, []
        steady = [n for n in frames[0] if all(n in f for f in frames)]

        def moves(name, which):
            first = frames[0][name][which]
            return any(abs(a - b) > 1e-6 for f in frames for r, s in zip(f[name][which], first) for a, b in zip(r, s))

        moved = [n for n in steady if moves(n, 0)]
        if not moved:
            raise ValueError("Nothing moved in this time")
        # The whole machine: what moved, what the script made, and what carries them.
        names = {n for n in steady if moves(n, 1)} | {o.name for o in self._tagged(self._motion_key, self.MADE)} & set(steady)
        for name in list(names):
            up = bpy.data.objects[name].parent
            while up is not None and up.name in steady:
                names.add(up.name)
                up = up.parent
        self._motion_table(fps, frames, moved, request["table_windows_path"] if os.name == "nt" else request["table_path"], csv, math)

        scene, layer = bpy.context.scene, bpy.context.view_layer
        kept = scene.frame_start, scene.frame_end, scene.frame_current, scene.render.fps, scene.render.fps_base
        picked, active = [o for o in layer.objects if o.select_get()], layer.objects.active
        folder = bpy.data.collections.new("Taricha motion")
        scene.collection.children.link(folder)
        copies, actions = {}, []
        try:
            for o in picked:
                o.select_set(False)
            for name in names:
                o = bpy.data.objects[name]
                c = copies[name] = o.copy()
                c.animation_data_clear()
                c.constraints.clear()
                folder.objects.link(c)
            for name, c in copies.items():
                o = bpy.data.objects[name]
                c.parent = copies.get(o.parent.name) if o.parent else None
            for name, c in copies.items():
                o = bpy.data.objects[name]
                c.matrix_parent_inverse.identity()
                c.rotation_mode = "QUATERNION"
                o.name = name + ".taricha-motion"  # the file gets the real names
                c.name = name
            for i, f in enumerate(frames):
                for name, c in copies.items():
                    if i and name not in moved:
                        continue
                    place, turn, size = f[name][0].decompose()
                    if i and turn.dot(c.rotation_quaternion) < 0:
                        turn.negate()  # the short way round
                    c.location, c.rotation_quaternion, c.scale = place, turn, size
                    if name in moved:
                        for path in ("location", "rotation_quaternion", "scale"):
                            c.keyframe_insert(path, frame=i)
            actions = [c.animation_data.action for c in copies.values() if c.animation_data]
            for c in copies.values():
                c.hide_set(False)
                c.select_set(True)
            scene.frame_start, scene.frame_end = 0, len(frames) - 1
            scene.render.fps, scene.render.fps_base = fps, 1
            bpy.ops.export_scene.gltf(filepath=taricha_code.local_path(request), export_format="GLB", use_selection=True,
                                      export_animations=True, export_animation_mode="SCENE")
        finally:
            for name, c in copies.items():
                old = bpy.data.objects.get(name + ".taricha-motion")
                bpy.data.objects.remove(c, do_unlink=True)
                if old is not None:
                    old.name = name
            for a in actions:
                if a is not None and a.users == 0:
                    bpy.data.actions.remove(a)
            bpy.data.collections.remove(folder)
            for o in picked:
                o.select_set(True)
            layer.objects.active = active
            scene.frame_start, scene.frame_end, current, scene.render.fps, scene.render.fps_base = kept
            if scene.frame_current != current:
                scene.frame_set(current)
        return {"parts": len(moved)}

    def _motion_table(self, fps, frames, moved, path, csv, math):
        """Each moving part against what carries it: metres and degrees, as a robot's joints count."""
        unit, columns = self._unit(), [("time (s)", [round(i / fps, 6) for i in range(len(frames))])]
        for name in moved:
            turns, values = None, [[] for _ in range(6)]
            for f in frames:
                m = f[name][0]
                turns = m.to_euler("XYZ", turns) if turns else m.to_euler("XYZ")
                for i in range(3):
                    values[i].append(round(m.translation[i] * unit, 6))
                    values[i + 3].append(round(math.degrees(turns[i]), 4))
            for what, column in zip(("x (m)", "y (m)", "z (m)", "turn x (deg)", "turn y (deg)", "turn z (deg)"), values):
                if max(column) - min(column) > 1e-5:
                    columns.append(("%s %s" % (name, what), column))
        with open(path, "w", newline="", encoding="utf-8") as f:
            out = csv.writer(f)
            out.writerow([c[0] for c in columns])
            out.writerows(zip(*(c[1] for c in columns)))


_code = taricha_code.Code(BlenderHost()) if taricha_code else None
ACTIONS = _code.commands() if _code else {}  # these take the request's payload


def _note_graphics():
    """Blender wants Vulkan first; where the graphics driver can't, it starts
    with OpenGL and an error box each time. Leave a note beside the add-on, so
    Taricha asks for OpenGL at once (`start_args` in addons.rs)."""
    if "--gpu-backend" in sys.argv:
        return
    with contextlib.suppress(Exception):
        import bpy
        import gpu

        note = os.path.join(os.path.dirname(os.path.abspath(__file__)), "taricha_link_opengl.txt")
        failed = bpy.context.preferences.system.gpu_backend == "VULKAN" and gpu.platform.backend_type_get() == "OPENGL"
        if failed:
            with open(note, "w", encoding="utf-8") as f:
                f.write("Vulkan did not start here\n")
        elif os.path.exists(note):
            os.remove(note)


class LiveLink:
    """Keeps one connection to the hub open and answers its requests."""

    def __init__(self):
        self._stop = threading.Event()
        self._sock = None
        self._version = TOOL_VERSION
        self._busy_until = 0.0
        self._jobs = queue.Queue()  # (request, trusted, reply queue) to run on the main thread
        self._nonce = ""
        self._trusted = False  # the hub proved it is Taricha

    def start(self):
        try:
            import bpy  # noqa: PLC0415

            self._version = bpy.app.version_string
            bpy.app.timers.register(self._pump, persistent=True)
        except ImportError:
            pass
        threading.Thread(target=self._run, name="taricha-link", daemon=True).start()

    def stop(self):
        self._stop.set()
        sock, self._sock = self._sock, None
        if sock is not None:
            try:
                sock.shutdown(socket.SHUT_RDWR)
            except OSError:
                pass
            sock.close()
        try:
            import bpy  # noqa: PLC0415

            if bpy.app.timers.is_registered(self._pump):
                bpy.app.timers.unregister(self._pump)
        except ImportError:
            pass

    def _pump(self):
        """Main-thread timer: run queued requests, then come back soon."""
        while True:
            try:
                req, trusted, reply = self._jobs.get_nowait()
            except queue.Empty:
                break
            reply.put(self.answer(req, trusted))
            self._busy_until = time.monotonic() + 2.0
        if _code:
            _code.tick()
        if self._stop.is_set():
            return None
        # Quick while something moves or Taricha is asking.
        if _code and _code.moving():
            return _code.wait()
        return 0.03 if time.monotonic() < self._busy_until else 0.1

    @staticmethod
    def answer(req: dict, trusted: bool = False) -> dict:
        rid = req.get("id", "")
        action = ACTIONS.get(req.get("command"))
        if not trusted:
            return {"id": rid, "ok": False, "result": None, "error": "Blender has no command for this yet"}
        fn = (lambda: action(req.get("payload") or {})) if action else COMMANDS.get(req.get("command"))
        if fn is None:
            return {"id": rid, "ok": False, "result": None, "error": f"Blender has no command {req.get('command')!r}"}
        try:
            result = fn()
        except Exception as e:  # noqa: BLE001 — report it, never crash Blender
            return {"id": rid, "ok": False, "result": None, "error": str(e)}
        if action is None and isinstance(result, dict) and "error" in result:
            return {"id": rid, "ok": False, "result": None, "error": result["error"]}
        return {"id": rid, "ok": True, "result": result, "error": None}

    def _run(self):
        while taricha_code and not self._stop.is_set():  # without it there is nobody to trust
            try:
                self._serve()
            except (OSError, ValueError, TypeError):
                pass  # Taricha isn't open yet, it closed, or another program has the port
            self._stop.wait(RETRY_SECONDS)

    def _serve(self):
        with socket.create_connection((HUB_HOST, HUB_PORT), timeout=SOCKET_TIMEOUT) as s:
            self._sock = s
            self._trusted, self._nonce = False, taricha_code.new_nonce() if taricha_code else ""
            hello = {"tool": "blender", "tool_version": self._version, "bridge_version": BRIDGE_VERSION,
                     "session_token": None, "listen": True, "nonce": self._nonce}
            s.sendall((json.dumps(hello) + "\n").encode("utf-8"))
            s.settimeout(None)  # a live link waits for requests as long as it is open
            with s.makefile("rb") as lines:
                for message in taricha_code.messages(lines, lambda: self._trusted):
                    if self._stop.is_set():
                        return
                    self._handle(s, message)

    def _handle(self, s, msg):
        if "command" not in msg:
            # The handshake reply.
            key_file = os.path.join(os.path.dirname(os.path.abspath(__file__)), "taricha_link.key")
            self._trusted = bool(taricha_code) and taricha_code.is_studio(key_file, self._nonce, msg)
            if self._trusted:
                s.sendall(taricha_code.own_proof(key_file, "blender", msg))
            return
        reply = queue.Queue(maxsize=1)
        self._jobs.put((msg, self._trusted, reply))  # trusted as it is now: Blender may answer after another hub linked
        try:
            answer = reply.get(timeout=60)
        except queue.Empty:
            answer = {"id": msg.get("id", ""), "ok": False, "result": None, "error": "Blender is busy; try again"}
        try:
            text = json.dumps(answer, allow_nan=False)
        except (TypeError, ValueError) as e:  # Blender gave something JSON has no word for
            text = json.dumps({"id": answer["id"], "ok": False, "result": None, "error": str(e)})
        s.sendall((text + "\n").encode("utf-8"))


_link = None


def register():
    global _link
    if _link is None:
        _link = LiveLink()
        _link.start()
        import bpy

        if not bpy.app.background:
            bpy.app.timers.register(_note_graphics, first_interval=1.0, persistent=True)


def unregister():
    global _link
    if _link is not None:
        _link.stop()
        _link = None
