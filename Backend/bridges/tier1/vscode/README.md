# VS Code add-on

A small VS Code extension that keeps a live link to Taricha's bridge hub
(`127.0.0.1:8765`, JSON lines) and answers its read-only requests. It retries
every 3 seconds while Taricha is closed.

Install: nothing to set up. In Taricha's Bridges panel click **Connect** next to VS Code, then **Open**.
It links within a few seconds.

Requests it answers:

- `get_state`: folder, active file, number of open files, errors and warnings
- `get_view`: the lines on screen in the active editor (shown in the workspace on macOS and Linux)
- `get_active_file`: path, language, line count, unsaved or not
- `get_selection`: the selected text
- `get_workspace_folder`: the open folders

After editing `vscode_adapter.ts`, run `npm run build` (Node 22.13 or later).
It writes `extension.js`, which Taricha embeds, so commit both.

License: MIT.
