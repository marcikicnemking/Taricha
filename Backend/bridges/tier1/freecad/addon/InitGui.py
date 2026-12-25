# Copyright (c) 2026 The Taricha authors. SPDX-License-Identifier: LGPL-2.1-or-later
# FreeCAD runs this file when it starts. Its folder is already on sys.path.
import freecad_adapter
import taricha_live

freecad_adapter.start_link(taricha_live)
