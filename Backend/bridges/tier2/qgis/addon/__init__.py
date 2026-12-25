# Copyright (c) 2026 The Taricha authors. SPDX-License-Identifier: GPL-2.0-or-later
# QGIS calls classFactory when the plugin is turned on.
from . import qgis_adapter, taricha_live


def classFactory(iface):
    return qgis_adapter.Plugin(taricha_live)
