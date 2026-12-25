# QGIS adapter

Thin Python adapter that runs inside QGIS and talks to the Rust `bridge-hub`
over local TCP IPC. Reads real project/layer data via the QGIS Python API
(QgsProject, QgsVectorLayer) and forwards it to the hub. Does not reimplement
QGIS.

Install: nothing to set up. In Taricha's Bridges panel click **Connect** next to QGIS, then **Open**.
Taricha starts QGIS with `addon/enable.py`, which turns the plugin on.

Commands:
- `get_project_info` — project name, CRS, layer count
- `get_layers` — all layer names/types
- `get_selected_features` — selected feature IDs on the first project layer

No business logic here. If QGIS's API changes, only this file changes.

License: GPL-2.0-or-later (QGIS is GPL-2.0-or-later).
