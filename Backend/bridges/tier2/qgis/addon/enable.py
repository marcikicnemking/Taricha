# Copyright (c) 2026 The Taricha authors. SPDX-License-Identifier: GPL-2.0-or-later
# Taricha starts QGIS with this file: it turns the plugin on, now and for
# later starts.
import qgis.utils
from qgis.core import QgsSettings

if "taricha_link" not in qgis.utils.active_plugins:
    qgis.utils.updateAvailablePlugins()
    if qgis.utils.loadPlugin("taricha_link"):
        qgis.utils.startPlugin("taricha_link")
QgsSettings().setValue("PythonPlugins/taricha_link", True)
