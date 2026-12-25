"""Krita add-on: answers Taricha's requests from inside Krita.

License: GPL-3.0-or-later (Krita is GPL-3.0-or-later).
"""


def get_state() -> dict:
    """What Taricha shows for a linked Krita: the open document."""
    from krita import Krita  # noqa: PLC0415 - only available inside Krita

    doc = Krita.instance().activeDocument()
    if doc is None:
        return {"document": None}
    active = doc.activeNode()
    return {
        "document": doc.name() or None,
        "file": doc.fileName() or None,
        "width": doc.width(),
        "height": doc.height(),
        "resolution": doc.resolution(),
        "color": "%s %s" % (doc.colorModel(), doc.colorDepth()),
        "layers": [n.name() for n in doc.topLevelNodes()][:50],
        "active": active.name() if active else None,
    }


def get_view(taricha_live, QBuffer, QByteArray) -> dict:  # noqa: N803 - Qt's names
    """A picture of the open document (Viewer mode)."""
    from krita import Krita  # noqa: PLC0415

    doc = Krita.instance().activeDocument()
    if doc is None:
        return {"error": "No document is open in Krita"}
    scale = min(1.0, 1200 / max(doc.width(), doc.height(), 1))
    picture = doc.thumbnail(max(1, int(doc.width() * scale)), max(1, int(doc.height() * scale)))
    return taricha_live.qt_picture(picture, QBuffer, QByteArray, doc.name() or None)


COMMANDS = {"get_state": get_state}


def _host(taricha_code):
    class KritaHost(taricha_code.Host):
        """A file goes into the open document as a file layer, which Krita keeps up to date."""

        def __init__(self):
            self._layers = {}  # connection -> the layer's id
            self._made = {}    # connection -> ids of the layers its code added

        @staticmethod
        def _open():
            from krita import Krita  # noqa: PLC0415

            return Krita.instance().activeDocument()

        def _all(self, node):
            for n in node.childNodes():
                yield n
                yield from self._all(n)

        def look(self):
            doc = self._open()
            if doc is None:
                return None, set()
            root = doc.rootNode()
            return root.uniqueId().toString(), {n.uniqueId().toString() for n in self._all(root)}

        def keep(self, key, before):
            root, now = self.look()
            if root is not None and root == before[0]:
                self._made.setdefault(key, set()).update(now - before[1])

        def clean(self, key):
            made, doc = self._made.pop(key, set()), self._open()
            if made and doc is not None:
                for n in list(self._all(doc.rootNode())):
                    if n.uniqueId().toString() in made:
                        n.remove()

        def done(self, first):
            doc = self._open()
            if doc is not None:
                doc.refreshProjection()

        def file_in(self, request):
            import os  # noqa: PLC0415

            doc = self._open()
            if doc is None:
                raise ValueError("Open or create a document in Krita")
            key, path = str(request["key"]), taricha_code.local_path(request)
            key = (key, doc.rootNode().uniqueId().toString())
            layer = doc.nodeByUniqueID(self._layers[key]) if key in self._layers else None
            if layer is None:
                layer = doc.createFileLayer(os.path.splitext(os.path.basename(path))[0], path, "None")
                doc.rootNode().addChildNode(layer, None)
                self._layers[key] = layer.uniqueId()
            else:
                layer.resetCache()
            doc.refreshProjection()
            return {"parts": 1}

    return KritaHost()


_live = None


def start_link(taricha_live):
    """Called by the add-on (__init__.py) when Krita starts."""
    global _live
    if _live:
        return
    from krita import Krita  # noqa: PLC0415

    try:
        from PyQt6.QtCore import QBuffer, QByteArray, Qt, QTimer  # noqa: PLC0415
    except ImportError:
        from PyQt5.QtCore import QBuffer, QByteArray, Qt, QTimer  # noqa: PLC0415

    commands = dict(COMMANDS, get_view=lambda: get_view(taricha_live, QBuffer, QByteArray))
    link = taricha_live.LiveLink("krita", "Krita", Krita.instance().version(), commands, _host(taricha_live.taricha_code)).start()
    _live = (link, taricha_live.qt_timer(QTimer, Qt, link))
