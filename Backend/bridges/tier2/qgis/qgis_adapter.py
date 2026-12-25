"""QGIS adapter: thin Python bridge to the Rust core over local IPC.

Runs inside QGIS (Python console). Reads real project/layer data via the
QGIS Python API and forwards it to studio-core's bridge-hub. No logic lives
here — it is an adapter, not an engine.
License: GPL-2.0-or-later (QGIS is GPL-2.0-or-later).
"""

LAYER_TYPE_NAMES = {
    0: "vector",
    1: "raster",
    2: "plugin",
    3: "mesh",
}


def get_project_info() -> dict:
    """Basic QGIS project metadata: name, CRS, layer count."""
    try:
        from qgis.core import QgsProject  # noqa: PLC0415 — only available inside QGIS
    except ImportError:
        return {"error": "qgis.core not available (run inside QGIS)"}

    project = QgsProject.instance()
    return {
        "project": project.title(),
        "crs": project.crs().authid(),
        "layer_count": project.layerCount(),
    }


def get_layers() -> dict:
    """List all map layers: name and type."""
    try:
        from qgis.core import QgsProject  # noqa: PLC0415 — only available inside QGIS
    except ImportError:
        return {"error": "qgis.core not available (run inside QGIS)"}

    project = QgsProject.instance()
    layers = []
    for layer_id, layer in project.mapLayers().items():
        layers.append({
            "id": layer_id,
            "name": layer.name(),
            "type": LAYER_TYPE_NAMES.get(layer.type(), str(layer.type())),
        })
    return {"layers": layers, "count": len(layers)}


def get_selected_features() -> dict:
    """Selected feature IDs on the first layer in the project."""
    try:
        from qgis.core import QgsProject  # noqa: PLC0415 — only available inside QGIS
    except ImportError:
        return {"error": "qgis.core not available (run inside QGIS)"}

    project = QgsProject.instance()
    layers = project.mapLayers().values()
    if not layers:
        return {"error": "no layers in project"}

    layer = list(layers)[0]
    ids = list(layer.selectedFeatureIds())
    return {
        "layer": layer.name(),
        "selected_feature_ids": ids,
        "count": len(ids),
    }


def get_state() -> dict:
    """What Taricha shows for a linked QGIS."""
    from qgis.core import QgsProject  # noqa: PLC0415

    project = QgsProject.instance()
    return {
        "project": project.title() or project.baseName() or None,
        "file": project.fileName() or None,
        "crs": project.crs().authid(),
        "layers": [layer.name() for layer in project.mapLayers().values()][:50],
    }


def get_view(taricha_live) -> dict:
    """A picture of the map (Viewer mode)."""
    from qgis.PyQt.QtCore import QBuffer, QByteArray  # noqa: PLC0415
    from qgis.utils import iface  # noqa: PLC0415

    return taricha_live.qt_picture(iface.mapCanvas().grab(), QBuffer, QByteArray, get_state()["project"])


COMMANDS = {
    "get_state": get_state,
    "get_project_info": get_project_info,
    "get_layers": get_layers,
    "get_selected_features": get_selected_features,
}


def _host(taricha_code):
    class QgisHost(taricha_code.Host):
        """Layers a connection's code or file adds are replaced at each run."""

        def __init__(self):
            self._made = {}  # connection -> layer ids

        def look(self):
            from qgis.core import QgsProject  # noqa: PLC0415

            return set(QgsProject.instance().mapLayers()), QgsProject.instance().fileName()

        def keep(self, key, before):
            now, project = self.look()
            if project != before[1]:
                return  # the code opened another project: its layers are the user's
            new = now - before[0]
            if new:
                self._made.setdefault(key, set()).update(new)

        def clean(self, key):
            from qgis.core import QgsProject  # noqa: PLC0415

            project = QgsProject.instance()
            for layer in self._made.pop(key, set()):
                if project.mapLayer(layer) is not None:
                    project.removeMapLayer(layer)

        def done(self, first):
            from qgis.utils import iface  # noqa: PLC0415

            if first:  # 60 times a second would never let a big map finish
                iface.mapCanvas().refresh()

        # Formulas: their results as project variables, for any expression in QGIS.

        def model_formulas_in(self, request):
            from qgis.core import QgsExpressionContextUtils, QgsProject  # noqa: PLC0415

            for r in request["rows"]:
                QgsExpressionContextUtils.setProjectVariable(QgsProject.instance(), r["alias"], r["value"])
            self._formulas = [r["alias"] for r in request["rows"]]
            return {}

        def model_formulas_out(self, request):
            from qgis.core import QgsExpressionContextUtils, QgsProject  # noqa: PLC0415

            there = QgsExpressionContextUtils.projectScope(QgsProject.instance())
            values = {n: float(there.variable(n)) for n in getattr(self, "_formulas", ()) if there.hasVariable(n)}
            return {"values": values} if values else {"gone": True}

        # The user's own numbers among the project's variables.

        def model_formulas_own(self, request):
            from qgis.core import QgsProject  # noqa: PLC0415

            rows = []
            for name, value in QgsProject.instance().customVariables().items():
                try:
                    if name not in getattr(self, "_formulas", ()):
                        rows.append({"name": name, "text": None, "value": float(value)})
                except (TypeError, ValueError):
                    pass  # a text
            return {"rows": rows}

        def model_formulas_set(self, request):
            from qgis.core import QgsExpressionContextUtils, QgsProject  # noqa: PLC0415

            project = QgsProject.instance()
            for name, value in request["values"].items():
                if name in project.customVariables():
                    QgsExpressionContextUtils.setProjectVariable(project, name, value)
            return {}

        def file_in(self, request):
            """Add the file as a layer once, then read it again when it changes."""
            import os  # noqa: PLC0415

            from qgis.core import QgsProject  # noqa: PLC0415
            from qgis.utils import iface  # noqa: PLC0415

            key, path = "file-%s" % request["key"], taricha_code.local_path(request)
            project = QgsProject.instance()
            here = [layer for layer in (project.mapLayer(i) for i in self._made.get(key, ())) if layer is not None]
            for layer in here:
                layer.dataProvider().reloadData()
                layer.triggerRepaint()
            if not here:
                self._made.pop(key, None)
                before = self.look()
                name = os.path.splitext(os.path.basename(path))[0]
                add = iface.addRasterLayer if path.lower().endswith((".tif", ".tiff")) else None
                layer = add(path, name) if add else iface.addVectorLayer(path, name, "ogr")
                if not layer:
                    raise ValueError("QGIS couldn't read this file")
                self.keep(key, before)
            return {"parts": len(self._made[key])}

    return QgisHost()


class Plugin:
    """The object QGIS loads (see classFactory in __init__.py)."""

    def __init__(self, taricha_live):
        self._taricha_live = taricha_live
        self._link = self._timer = None

    def initGui(self):  # noqa: N802 - the name QGIS calls
        from qgis.core import Qgis  # noqa: PLC0415
        from qgis.PyQt.QtCore import Qt, QTimer  # noqa: PLC0415

        commands = dict(COMMANDS, get_view=lambda: get_view(self._taricha_live))
        self._link = self._taricha_live.LiveLink("qgis", "QGIS", Qgis.version(), commands, _host(self._taricha_live.taricha_code)).start()
        self._timer = self._taricha_live.qt_timer(QTimer, Qt, self._link)

    def unload(self):
        if self._link:
            self._timer.stop()
            self._link.stop()
