"""KiCad adapter: thin Python bridge to the Rust core over local IPC.

Runs inside KiCad (Python scripting console). Reads real board/project data
via the KiCad Python API (pcbnew) and forwards it to studio-core's bridge-hub.
No logic lives here — it is an adapter, not an engine.
License: GPL-3.0-or-later (KiCad is GPL-3.0-or-later).
"""

import base64
import os
import tempfile


def get_board_info() -> dict:
    """Export basic KiCad board info."""
    try:
        import pcbnew  # noqa: PLC0415 — only available inside KiCad
    except ImportError:
        return {"error": "pcbnew not available (run inside KiCad)"}

    board = pcbnew.GetBoard()
    if board is None:
        return {"error": "no board open"}

    return {
        "board": board.GetFileName(),
        "layer_count": board.GetCopperLayerCount(),
        "origin_x": pcbnew.ToMM(board.GetDesignSettings().GetAuxOrigin().x),
        "origin_y": pcbnew.ToMM(board.GetDesignSettings().GetAuxOrigin().y),
    }


def get_footprints() -> dict:
    """List all footprints on the board."""
    try:
        import pcbnew  # noqa: PLC0415
    except ImportError:
        return {"error": "pcbnew not available (run inside KiCad)"}

    board = pcbnew.GetBoard()
    if board is None:
        return {"error": "no board open"}

    footprints = []
    for fp in board.GetFootprints():
        footprints.append({
            "name": str(fp.GetReference()),
            "value": str(fp.GetValue()),
            "x": pcbnew.ToMM(fp.GetPosition().x),
            "y": pcbnew.ToMM(fp.GetPosition().y),
        })
    return {"footprints": footprints, "count": len(footprints)}


def get_nets() -> dict:
    """List all nets on the board."""
    try:
        import pcbnew  # noqa: PLC0415
    except ImportError:
        return {"error": "pcbnew not available (run inside KiCad)"}

    board = pcbnew.GetBoard()
    if board is None:
        return {"error": "no board open"}

    nets = []
    for name, net in board.GetNetsByName().items():
        nets.append({
            "name": str(name),
            "code": net.GetNetCode(),
        })
    return {"nets": nets, "count": len(nets)}


def get_state() -> dict:
    """What Taricha shows for a linked KiCad: the board that is open."""
    import pcbnew  # noqa: PLC0415

    board = pcbnew.GetBoard()
    if board is None:
        return {"board": None}
    return {
        "board": str(board.GetFileName()) or None,
        "file": str(board.GetFileName()) or None,
        "copper_layers": board.GetCopperLayerCount(),
        "footprints": len(board.GetFootprints()),
        "tracks": len(board.GetTracks()),
        "nets": board.GetNetCount(),
        "selected": [str(f.GetReference()) for f in board.GetFootprints() if f.IsSelected()][:50],
    }


def get_view() -> dict:
    """A drawing of the open board: copper, silkscreen and outline (Viewer mode)."""
    import pcbnew  # noqa: PLC0415

    board = pcbnew.GetBoard()
    if board is None or not board.GetFileName():
        return {"error": "No saved board is open in KiCad"}
    with tempfile.TemporaryDirectory() as folder:
        plot = pcbnew.PLOT_CONTROLLER(board)
        options = plot.GetPlotOptions()
        options.SetOutputDirectory(folder)
        options.SetPlotFrameRef(False)
        plot.SetColorMode(True)
        plot.OpenPlotfile("view", pcbnew.PLOT_FORMAT_SVG, "Board")
        for layer in (pcbnew.B_Cu, pcbnew.F_Cu, pcbnew.F_SilkS, pcbnew.Edge_Cuts):
            plot.SetLayer(layer)
            plot.PlotLayer()
        plot.ClosePlot()
        files = [f for f in os.listdir(folder) if f.endswith(".svg")]
        if not files:
            return {"error": "KiCad couldn't draw the board"}
        with open(os.path.join(folder, files[0]), "rb") as f:
            image = f.read()
    return {"image": base64.b64encode(image).decode("ascii"), "type": "image/svg+xml",
            "title": os.path.basename(board.GetFileName())}


COMMANDS = {
    "get_state": get_state,
    "get_view": get_view,
    "get_board_info": get_board_info,
    "get_footprints": get_footprints,
    "get_nets": get_nets,
}


def _host(taricha_code):
    class KiCadHost(taricha_code.Host):
        """What a connection's code draws on the board is replaced at each run."""

        def __init__(self):
            self._made = {}  # connection -> ids of what it drew

        @staticmethod
        def _items():
            import pcbnew  # noqa: PLC0415

            board = pcbnew.GetBoard()
            if board is None:
                raise ValueError("Open a board in KiCad")
            both = [*board.GetFootprints(), *board.GetTracks(), *board.GetDrawings(), *board.Zones(), *board.Groups()]
            return board, {i.m_Uuid.AsString(): i for i in both}

        def look(self):
            return set(self._items()[1])

        def keep(self, key, before):
            new = [i for i in self._items()[1] if i not in before]
            if new:
                self._made.setdefault(key, []).extend(new)

        def clean(self, key):
            board, items = self._items()
            for i in self._made.pop(key, []):
                if i in items:
                    board.Remove(items[i])

        def done(self, first):
            import pcbnew  # noqa: PLC0415

            pcbnew.Refresh()

    return KiCadHost()


def takes_sliders(pcbnew, plain):
    """KiCad's own conversions refuse a slider's value, which is a kind of number they don't know."""
    for name in ("FromMM", "ToMM", "FromMils", "ToMils"):
        real = getattr(pcbnew, name, None)
        if real is not None:
            setattr(pcbnew, name, lambda *a, real=real, **k: real(*map(plain, a), **{n: plain(v) for n, v in k.items()}))


_live = None


def start_link(taricha_live):
    """Called by the add-on (__init__.py) when the PCB editor loads its plugins."""
    global _live
    if _live:
        return
    import pcbnew  # noqa: PLC0415
    import wx  # noqa: PLC0415 - KiCad's own window toolkit

    takes_sliders(pcbnew, taricha_live.taricha_code.plain)
    link = taricha_live.LiveLink("kicad", "KiCad", pcbnew.Version(), COMMANDS, _host(taricha_live.taricha_code)).start()

    class Pump(wx.Timer):
        def Notify(self):  # noqa: N802 - the name wx calls
            link.pump()
            # Always from now, see qt_timer. 10 is Windows' shortest.
            self.Start(max(10, link.wait_ms()))

    timer = Pump()
    timer.Start(taricha_live.PUMP_MS)
    _live = (link, timer)
