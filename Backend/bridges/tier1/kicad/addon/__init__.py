# Copyright (c) 2026 The Taricha authors. SPDX-License-Identifier: GPL-3.0-or-later
# KiCad imports this package when the PCB editor loads its plugins.
from . import kicad_adapter, taricha_live

kicad_adapter.start_link(taricha_live)
