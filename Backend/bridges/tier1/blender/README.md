# Blender adapter

Thin Python adapter that runs inside Blender and talks to Taricha's bridge
hub over local TCP (127.0.0.1:8765). Reads real mesh and scene data through
`bpy`; it does not reimplement Blender.

## Install

Nothing to set up: in Taricha's Bridges panel click **Connect** next to Blender, then **Open**.
Taricha copies the add-on in, starts Blender with it turned on, and it links.

While it is on, the add-on connects to Taricha by itself (it retries every
3 seconds while Taricha is closed). Blender then shows as linked in the
Taricha's Bridges panel. Turn the add-on off to end the link.

## Commands

- `get_state`: scene, frame range, fps, file, object count, selection
- `get_view`: a picture of the biggest 3D view (shown in the workspace on macOS and Linux)
- `get_scene_info`: scene metadata
- `get_active_mesh`: active mesh vertices and faces as plain data

Requests run on Blender's main thread. No business logic lives here: if
Blender's API changes, only this file changes.
