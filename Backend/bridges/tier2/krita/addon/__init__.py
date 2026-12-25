# Copyright (c) 2026 The Taricha authors. SPDX-License-Identifier: GPL-3.0-or-later
# Krita imports this package when the plugin is turned on.
from krita import Extension, Krita

from . import krita_adapter, taricha_live


class TarichaLink(Extension):
    def __init__(self, parent):
        super().__init__(parent)

    def setup(self):
        krita_adapter.start_link(taricha_live)

    def createActions(self, window):
        pass


Krita.instance().addExtension(TarichaLink(Krita.instance()))
