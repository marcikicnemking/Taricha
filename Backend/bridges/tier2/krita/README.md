# Krita adapter

Thin Python adapter that reads/writes shared Krita document (.kra) files and
talks to the Rust `bridge-hub` over local TCP IPC. Does not call the Krita
API.

Install: nothing to set up. In Taricha's Bridges panel click **Connect** next to Krita, then **Open**.
Taricha turns the plugin on in `kritarc` and starts Krita.

Commands:
- `get_document_info` — read a .kra file (zip), report entries + thumbnails
- `export_document` — write a .kra file from raw bytes
- `get_layers` — list layer names from maindoc.xml inside the zip

No Krita internals here. If Krita's .kra format changes, only this file changes.

License: GPL-3.0-or-later (Krita is GPL-3.0-or-later).