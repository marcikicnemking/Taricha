# FreeCAD adapter

Thin Python adapter that runs inside FreeCAD and talks to the Rust `bridge-hub`
over local TCP IPC. Reads real document/object data via the FreeCAD Python API;
does not reimplement FreeCAD.

Install: nothing to set up. In Taricha's Bridges panel click **Connect** next to FreeCAD, then **Open**.
It links by itself.

Commands:
- `get_scene_info` — active document name and object count
- `get_active_part` — active object name and type
- `get_selection` — names of the currently selected objects

No business logic here. If FreeCAD's API changes, only this file changes.

License: LGPL-2.1-or-later (FreeCAD is LGPL-2.1-or-later).
