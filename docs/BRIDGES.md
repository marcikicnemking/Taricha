# Bridges

## Two kinds
- **Live add-ons** (Blender, FreeCAD, KiCad, QGIS, Krita, VS Code) run inside the app. Taricha puts them
  in place when the user clicks Open. The Python ones share `Backend/bridges/shared/taricha_live.py`.
- **Scripts** (the others) read the app's own file or run its solver, and print JSON. They share
  `Backend/bridges/shared/taricha_cli.py`. Without a command they list what they can do:

  ```bash
  python Backend/bridges/tier2/scribus/scribus_adapter.py get_document_info poster.sla
  ```

## How a live add-on talks to Taricha
It connects to `127.0.0.1:8765` (`BRIDGE_HUB_PORT` changes the port) and sends one JSON object a line.

1. The add-on: `{"tool": "blender", "tool_version": "5.3", "bridge_version": "1", "listen": true, "nonce": "<32 hex digits>"}`
2. Taricha: `{"id": "", "ok": true, "result": {"proof": "...", "challenge": "..."}, "error": null}`. The proof
   is the HMAC of the nonce, made with the key that Taricha puts beside each add-on (`link.key`). An add-on
   that doesn't get the right one answers nothing.
3. The add-on proves itself: `{"id": "proof", "ok": true, "result": {"proof": "<HMAC of addon:<tool>:<challenge>>"}, "error": null}`
4. From then on Taricha asks, `{"tool", "command", "payload", "id"}`, and the add-on answers, `{"id", "ok", "result", "error"}`.

Code, parts and files (`code_…`, `model_…`, `file_…`) go only to an add-on that proved itself.

## Adding one
1. Put it in `Backend/bridges/tier<N>/<tool>/`, with the licence of the tool it adapts at the top.
2. A script: one function for each command, ending with `main(command, ...)`. Add a sample file to
   `Backend/bridges/shared/test_taricha_cli.py`.
3. A live add-on: give `taricha_live` its commands, then add its files to `addons.rs` and its link to `links.rs`.
4. Only offer what really works: no export that writes a file without the content.
