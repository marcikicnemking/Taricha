# KiCad adapter

Thin Python adapter that runs inside KiCad and talks to the Rust `bridge-hub`
over local TCP IPC. Reads real board/project data via `pcbnew`; does not
reimplement KiCad.

Install: nothing to set up. In Taricha's Bridges panel click **Connect** next to KiCad, then **Open**.
The PCB editor opens and links by itself.

Commands:
- `get_board_info` — board name, layer count, origin
- `get_footprints` — all footprint names/positions
- `get_nets` — all net names/codes

No business logic here. If KiCad's API changes, only this file changes.

License: GPL-3.0-or-later (KiCad is GPL-3.0-or-later).
