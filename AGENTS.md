# Taricha

The app is called Taricha. It had other names before (Universal Creation Studio, then Newt): `moved.rs` in studio-core carries over what an older version kept under the first one, and is the only place, with the keychain in `store`, that still knows it.

## What this is
A 100% free, local-first desktop studio for engineering, design, creative media, and simulation. Rust core (~80%), TypeScript UI (~15%), Python adapters inside tools that require them (~5%). No servers; GitHub hosts code and releases; AI provider is user-chosen (Ollama free, or your own key).

## Branch rule
The project lives on branch `main`. For something bigger, make a branch from it and merge it when the checks pass.

After each push, look at the three checks on GitHub (`security-and-build`, `page-tests`, `python-lint`). It is done
only when all three are green; fix what failed. A commit's title says what was wrong, such as
`fix: remove zbus library with a security hole on Linux`.

## Language rules
1. Rust for everything inside the app (core, security, data, speed-sensitive).
2. TypeScript only for web UI or tool-required plugins (panel, VS Code, Figma bridges).
3. Python only inside tools that only accept Python scripts (Blender, FreeCAD, KiCad), thin adapters to the Rust core.
4. No rewrites of existing engines; solvers run as sandboxed child processes from Rust.

## Skeleton
```
Backend/crates/    # one crate per job: studio-core, ai-client, store, glue, packs, bridge-hub, workspace, formats, runner
Backend/apps/desktop/   # src-tauri: the program; ui: the page (Tauri distDir, plain JS, no build step); tests: the tests of the page
Backend/bridges/   # one folder per app that has a script of its own, in tiers; shared/ is what they have in common
Backend/packs/     # skill packs as data files only (TOML, 17 disciplines and a template)
Backend/templates/ # starter files for new projects
LICENSES/          # the license texts of the add-ons
docs/              # BRIDGES.md, PACKS.md, design/
.github/workflows/ # CI
```

## Bridge adapters (38 folders, all tiers)

Six of them are live: Blender, FreeCAD, KiCad, QGIS, Krita and VS Code. Their add-ons connect to `bridge-hub` at `127.0.0.1:8765` over TCP using JSON lines: first a `Handshake { tool, tool_version, bridge_version, listen, nonce }`, then `BridgeMessage { tool, command, payload, id } → BridgeResponse { id, ok, result, error }`.

The other Python adapters are scripts for the command line on `bridges/shared/taricha_cli.py`: `python <x>_adapter.py <command> [arguments]` reads the app's file, or runs the solver, and prints JSON; without a command it lists what it can do. They never replace a file. The app itself doesn't call them: it reaches those tools through `links.rs`, `files.rs` and `formats::inspect`. Test: `python bridges/shared/test_taricha_cli.py`; the live links: `test_taricha_link.py` beside it. Never add a command that writes something it can't really convert (earlier versions wrote STEP, DXF and Gerber files with nothing in them).

### tier1 — tools users have open alongside the studio
| Adapter | File | Language | License | Commands |
|---------|------|----------|---------|----------|
| Blender | `tier1/blender/blender_adapter.py` | Python | GPL-3.0-or-later | get_active_mesh, get_scene_info |
| FreeCAD | `tier1/freecad/freecad_adapter.py` | Python | LGPL-2.1-or-later | get_scene_info, get_active_part, get_selection |
| KiCad | `tier1/kicad/kicad_adapter.py` | Python | GPL-3.0-or-later | get_board_info, get_footprints, get_nets |
| VS Code | `tier1/vscode/vscode_adapter.ts` + package.json | TypeScript | MIT | get_active_file, get_selection, get_workspace_folder |
| Inkscape | `tier1/inkscape/inkscape_adapter.py` | Python | GPL-3.0-or-later | get_document_info, export_svg, get_layers |
| Godot | `tier1/godot/godot_adapter.py` | Python | MIT | get_scene_info, export_scene, get_nodes |
| Kdenlive-OTIO | `tier1/kdenlive-otio/kdenlive_otio_adapter.py` | Python | GPL-3.0-or-later | get_timeline_info, export_timeline, get_clips |

### tier2 — simulation and physics engines
| Adapter | File | Language | License | Commands |
|---------|------|----------|---------|----------|
| ROS 2 | `tier2/ros2/ros2_adapter.py` | Python | Apache-2.0 | list_nodes, get_topic_info, run_launch |
| OpenFOAM | `tier2/openfoam/openfoam_adapter.py` | Python | GPL-3.0-or-later | run_case, get_case_info, get_results |
| CalculiX | `tier2/calculix/calculix_adapter.py` | Python | GPL-2.0-or-later | run_solver, get_input_file, get_results |
| SU2 | `tier2/su2/su2_adapter.py` | Python | Apache-2.0 | run_simulation, get_config_info, get_results |
| ngspice | `tier2/ngspice/ngspice_adapter.py` | Python | MIT (ngspice: BSD) | run_simulation, get_netlist, get_results |
| QGIS | `tier2/qgis/qgis_adapter.py` | Python | GPL-2.0-or-later | get_project_info, get_layers, get_selected_features |
| Penpot | `tier2/penpot/penpot_adapter.py` | Python | MPL-2.0 | get_project_info, get_components |
| Krita | `tier2/krita/krita_adapter.py` | Python | GPL-3.0-or-later | get_state |
| Scribus | `tier2/scribus/scribus_adapter.py` | Python | GPL-3.0-or-later | get_document_info, export_document, get_text_frames |
| Ardour | `tier2/ardour/ardour_adapter.py` | Python | GPL-2.0-or-later | get_session_info, export_session, get_tracks |
| Seamly2D | `tier2/seamly2d/seamly2d_adapter.py` | Python | GPL-3.0-or-later | get_pattern_info, export_pattern, get_measurements |

### tier3 — domain-specific tools
| Adapter | File | Language | License | Commands |
|---------|------|----------|---------|----------|
| DWSIM | `tier3/dwsim/dwsim_adapter.py` | Python | GPL-3.0-or-later | get_flowsheet_info, run_simulation |
| PyPSA | `tier3/pypsa/pypsa_adapter.py` | Python | MIT | get_network_info, run_optimization, get_results |
| OpenMC | `tier3/openmc/openmc_adapter.py` | Python | MIT | get_model_info, run_simulation, get_results |
| OpenModelica | `tier3/openmodelica/openmodelica_adapter.py` | Python | GPL-2.0-or-later | get_model_info, simulate, get_results |
| LAMMPS | `tier3/lammps/lammps_adapter.py` | Python | GPL-2.0-or-later | get_input_info, run_simulation, get_results |
| Natron | `tier3/natron/natron_adapter.py` | Python | GPL-3.0-or-later | get_project_info, export_project, get_nodes |
| LMMS | `tier3/lmms/lmms_adapter.py` | Python | GPL-2.0-or-later | get_project_info, get_tracks |
| O3DE | `tier3/o3de/o3de_adapter.py` | Python | Apache-2.0 | get_project_info, export_project, get_gems |
| Bevy | `tier3/bevy/bevy_adapter.py` | Python | MIT | get_project_info, get_assets |

### tier4-proprietary — file-based first (no API calls unless licensed user asks)
| Adapter | File | Language | License | Commands |
|---------|------|----------|---------|----------|
| SolidWorks | `tier4-proprietary/solidworks/solidworks_adapter.py` | Python | Proprietary | get_part_info |
| Fusion 360 | `tier4-proprietary/fusion360/fusion360_adapter.py` | Python | Proprietary | get_design_info |
| AutoCAD | `tier4-proprietary/autocad/autocad_adapter.py` | Python | Proprietary | get_drawing_info |
| Altium | `tier4-proprietary/altium/altium_adapter.py` | Python | Proprietary | get_board_info |
| MATLAB | `tier4-proprietary/matlab/matlab_adapter.py` | Python | Proprietary | get_workspace_info, export_csv |
| Figma | `tier4-proprietary/figma/figma_adapter.py` | Python | Proprietary | get_file_info, get_components |
| Resolve | `tier4-proprietary/resolve/resolve_adapter.py` | Python | Proprietary | get_timeline_info |
| CLO 3D | `tier4-proprietary/clo3d/clo3d_adapter.py` | Python | Proprietary | get_garment_info |
| Illustrator | `tier4-proprietary/illustrator/illustrator_adapter.py` | Python | Proprietary | get_document_info, get_layers |
| Maya | `tier4-proprietary/maya/maya_adapter.py` | Python | Proprietary | get_scene_info, get_nodes |
| Revit | `tier4-proprietary/revit/revit_adapter.py` | Python | Proprietary | get_project_info |

### Browsers
Browsers are not bridges and not in the list: nothing goes between them and Taricha. Figma and Penpot open in the first one found of Chrome, Edge, Brave and Firefox (`BROWSERS` in launch.rs, places in found.rs); no page content is read.

### Free options (74 bridges in all)
Every paid tool has free stand-ins, shown on its row as "free option: ..." (`FREE_OPTIONS` in data.js). These have no folder; the core reaches them by program on PATH, Python library or files (`links.rs`), and the scan finds them (`found.rs`).

| Bridge | Tier | How it connects | Free option for |
|--------|------|-----------------|-----------------|
| GIMP | 1 | files | Photoshop |
| LibreCAD, QCAD | 1 | files (DXF) | AutoCAD |
| SolveSpace, OpenSCAD | 1 | program (`solvespace-cli`, `openscad`) | SolidWorks, Fusion 360 |
| LibrePCB | 1 | program (`librepcb-cli`) | Altium |
| Horizon EDA | 1 | files | Altium |
| Shotcut | 1 | files | DaVinci Resolve |
| Audacity, MuseScore | 1 | files | sound field |
| Valentina | 1 | files | CLO 3D |
| Avogadro | 1 | files | chemical field |
| code_aster, OpenSees | 2 | program (`run_aster`, `OpenSees`) | structural field |
| Qucs-S | 2 | files | electrical field |
| GNU Octave, Scilab | 2 | program (`octave-cli`, `scilab-cli`) | MATLAB |
| PrusaSlicer | 2 | program (`prusa-slicer`) | industrial field |
| UltiMaker Cura | 2 | files | industrial field |
| Cantera, NREL SAM | 3 | Python library (`cantera`, `PySAM`) | chemical, energy |
| Python | 5 | program (`python3`) | MATLAB, coding |
| Jupyter | 5 | Python library (`nbconvert`) | MATLAB, coding |
| NumPy, SciPy, pandas, Matplotlib, SymPy, scikit-learn, PyTorch, OpenCV, NetworkX, CadQuery, IfcOpenShell, pytest | 5 | Python library | coding |

The scan checks all Python libraries in one call (`importlib.util.find_spec`, no import).

### Bridge-hub (Rust)
- `Backend/crates/bridge-hub/src/lib.rs` — TCP listener on `127.0.0.1:8765`, JSON-lines protocol, handshake and proof in both directions, requests from Taricha to the add-ons and their answers
- Bound to localhost only (never public)
- The desktop app runs the hub in-process (`BRIDGE_HUB_PORT`, default 8765) and reports `hub_status` (address, running, error, linked tools). A handshake with `"listen": true` opens a live link: Taricha sends the add-on requests on it (`HubHandle::call`) until the socket closes. Unknown non-loopback addresses are refused.
- How each tool is reached (`studio-core/src/links.rs`): live add-on (Blender, FreeCAD, KiCad, VS Code, QGIS, Krita), program on PATH (solvers), Python library (PyPSA, OpenMC) or files (everything else, all paid tools). Connect checks this first and says what is missing; The Python add-ons share `bridges/shared/taricha_live.py`; VS Code's `extension.js` is built from the .ts with `npm run build` and is committed because the app embeds it. Figma has no live link: its plugins can only use web connections, and opening the hub to those would let any website in. Scribus, Natron and Inkscape scripts can't stay running, so those use files or the command line.
- Open (`studio-core/src/launch.rs`, command `open_tool`): on the user's click, starts the app from a fixed list of programs (or the web version). For an app with a live link it first puts the built-in add-on into the app's own add-on folder (`addons.rs`: only `taricha_link` there; VS Code gets a package through its command-line tool) and turns it on: Blender with `--python-expr`, QGIS with `--code enable.py`, Krita with one line in `kritarc`; the others load it by themselves. The add-on then links when the app is up, also when the user starts the app later.
- Nothing connects by itself: the user clicks Connect, then the row shows Open and Disconnect. An add-on that links before that stays "open, click Connect to use it" and is not read. Connected tools (`prefs.connected`) are connected again at the next start.
- When Taricha starts (Edit menu and Settings, `prefs.sameApps`): Open the apps from last time (the usual one: `reopen` in bridges.js opens what was inside at the end, `prefs.open`, also when it doesn't run any more; this is the only start of an app without a click on it) or Start with an empty workspace. Any other app that is put Inside rests (`restNext`, `resting` in views.js): it stays on the desktop, also when it runs, until the user clicks Open or Inside. `prefs.open` is written while apps come and go, and one that closed is taken out after 3 seconds, because at a shutdown the apps can close before Taricha. One window of each app comes back, not a second one.
- Display modes (`ui/views.js`; two buttons on each connected app's row, Outside until the user picks Inside; the pick is kept in `prefs.inside` and applies again at the next start): Outside, in its own window, or Inside, shown in the workspace, where the user can click and type in it. An app has no place in the workspace before its window is there (`isVisible` in views.js): no empty box and no Open button there; what goes wrong is said on its row and in the status bar. Apps put inside have no strip above them: the app's own title bar stays and its buttons work here. Close closes the app and frees its place (when a window of the app comes back or opens later, also from the Start menu, it goes inside again; one that was on the desktop beside it stays there, except in the first 30 seconds: a welcome screen gives its place to the real window behind it; test: `studio-core/tests/inside.ps1`). A window of a connected app that is let go over the workspace makes Taricha ask whether it goes inside (`dropped` in the helper, event `window-dropped`, `askInside` in views.js), also a second window of an app and one of an app that is Outside; the taskbar menu of the app lists the same windows as Put inside: title (`outside_windows`). The view then takes that window only (`window` in `place_tools`), after the helper checked that it is one of the app's. Windows tells about the drag (`EVENT_SYSTEM_MOVESIZEEND`); with `prefs.loadLate` that starts with the first app inside, minimize hides it, maximize fills the workspace (the window stays maximized for Windows, so the app draws its own restore icon) and minimize or restore goes back. The arrow in the activity bar opens the taskbar: an icon for each connected app with a window (`tool_icon` reads it from the app's .exe); a click opens it inside beside the others or brings it back from minimized. When it is open already, a click shows a menu: its windows, those on the desktop to put inside, New window inside and New window outside. An app can have as many windows as it allows; each one inside is a view of its own (`slot`: `blender`, `blender#2`), and a new one only takes a window that opens after the click. Of several linked windows the first keeps the bridge link; the next takes over when it closes.
- Size of the apps (`ui/sizes.js`; Edit menu, When you resize an app; `prefs.sizing`): The other apps keep their size (the usual one: every app has a size and place of its own, over or beside the others; one app fills the workspace, `alone` in `prefs.free`, and a second one goes beside it, because an app that fills the space behind another one looks as if it grows and shrinks with it; switching to this way leaves the apps where they are; pulled at its edges and corners, dragged by its title bar or with Arrange; kept in `prefs.free`, the last one lies on top) or The other apps grow or shrink (they fill the workspace together; pull the gap between two, double-click makes them equal; the sizes are `at` in `prefs.plan`). An app the user goes to (`+used` from the helper) comes on top. Where apps lie over another one, its window is cut out (`holes` in `place_tools`, `cut` in the helper), so the mouse always reaches the app on top; nothing is cut out while something is dragged or a menu is open, so its picture is whole then.
- Arranging, when the apps share the workspace: an app dragged by its own title bar, or by any part of its picture while Arrange (activity bar) is on, goes to the side of the app it is dropped on; arrow keys work in Arrange too. The arrangement is a tree of rows and columns in `prefs.plan` (views.js). The helper sees title bar drags (`drag:x:y`, `drop:x:y`); it goes to PowerShell as the first line of its input, because it is longer than a Windows command line may be.
- Web apps: Figma and Penpot are the browser window with their name in its title; Open starts one without tabs.
- How control works (Windows only, also under WSL; `studio-core/src/screens.rs` runs the window helper twice, once to place and once to copy): the app's real window lies exactly over its sheet, cut to it (sized below the app's own minimum if needed, with Windows' painted background off, or it shows around it), and that is what the user sees, also when the mouse is elsewhere. The picture under it only shows while the window can't: something of Taricha lies over the app (a menu, a dialog), or its place is changing. The window then waits at 1/255 opacity and comes back 0.06 s after its place stopped changing. A picture always has its own size (`sizePicture` in views.js), never the size of the sheet, or it looks stretched while that changes. The size border stays on, cut off: without it Windows draws the title bar wider than the app. The user's own mouse and keyboard reach it; Taricha sends no input. `place_tools` (10 times a second while an app is in sight, and at once on a `screens-changed` event from the helper) says where the sheets are; `shot_tool` copies the window ("same" when nothing changed). While a menu or dialog is open, or the view is scrolled out of sight, the window lets the mouse through. An app that is still loading can't be moved (Blender: up to 20 seconds on a slow graphics chip, answering once in between), and any call on its window waits for it: the helper first asks each window for a sign of life, takes one that was slow only after it answered for 0.7 s, and keeps Taricha above it until then (`shield`), unless the user goes to another app. Blender also starts at the size and place its view will get (`spot`, `--window-geometry`; `boxOf` in views.js measures it while the view is hidden). Most of an opening is the app's own loading (Blender: 8 to 10 seconds on an Intel UHD 620, also without Taricha), so the app's row says Opening meanwhile. Where Vulkan fails, Blender's add-on leaves `taricha_link_opengl.txt` beside itself and Taricha starts it with `--gpu-backend opengl`, without Blender's error box; after a month Vulkan is tried again. A window that leaves Taricha (Outside, Disconnect, or Taricha closes) always goes to the middle of the screen, three quarters as wide and high, a step aside when another window is exactly there (`medium` in the helper). Several that leave at the same moment, when Taricha closes, go side by side (`beside`): at the medium size the front one hid the rest, which looked as if they were gone. This also happens when Taricha is stopped by force: the helper that places windows starts itself again as a process that doesn't belong to Taricha (`apart` in the helper), so it lives on and sees its input close. If that one was killed too, the next one restores marked windows. The status bar says when screen capture is on.
- The window helper is `studio-core/src/screens_helper.rs`: one file (with `recycle_bin.rs`) without crates, a Windows program that `build.rs` compiles and puts inside Taricha (`HELPER` in screens.rs). At the first start it is written to `%LOCALAPPDATA%/TarichaHelper/window-helper-<checksum>.exe`, never on the Linux side: Windows must still be able to run it when WSL stops, to put the windows back. It isn't part of the crate, so `cargo check` shows no errors in it, only the warning that it wasn't built. Measured beside the PowerShell one it replaced: 9 to 12 MB of memory each instead of 82, a start in 0.1 to 0.3 s instead of 3 s and more, the same time for a picture (33 ms, nearly all of it the app drawing itself).
- Make Taricha lighter (Edit menu and Settings; both off until the user ticks them, and nothing goes away):
  - Lighter pictures of apps (`prefs.lightPictures`): `shot_tool` is asked for `parts`, and the helper sends only the 64-pixel tiles that changed, as one JPEG (`part`), when that is less than half; the page paints it on a canvas (`paint` in views.js). While something lies over the apps and the user is in a program outside Taricha, one picture a second; one look a second at the places while no app is in sight.
  - Load things when you open them (`prefs.loadLate`, from the next start): xterm.js with the first terminal, `scan_tools` with the Bridges view, skills with the first message or the Customize sheet, the formula sheet with the Connections or Formulas tab or a running connection, the window helpers with the first app. Without it they load at the start; xterm.js is loaded by terminal.js in both cases.
- While Taricha itself is moved or resized, only the pictures show, which move with the page; the windows would stay behind. `tick` hides all of them before it waits for any app, from Windows' own word that the move starts (`carried`), and they come back 0.2 s after it ended. Test: `studio-core/tests/moving.ps1`.
- When Taricha is minimized the helper minimizes the apps inside too and brings them back with it; one that is brought back alone, as from the taskbar, brings Taricha back. They must go down for real: Windows gives the focus to the next window, which is one of them. Test: `studio-core/tests/minimize.ps1`.
- The helper only touches windows of the programs listed in `launch.rs`. The core refuses a tool that isn't connected or is Outside, and no AI or bridge message reaches these commands. On macOS and Linux `view_tool` shows pictures an add-on sends (`get_view`), without control.
- The picked file (`studio-core/src/files.rs`): `file_info` says what is in it (`formats::inspect`: STL, OBJ, DXF, STEP, IFC, Gerber, SVG, G-code, WAV, CSV, XYZ, Scribus, GIMP, Shotcut, Kdenlive, Godot) and which tools can run it; `run_file` runs it with one of the fixed command lines in `RUNS` (one at a time, no shell, exported files never replace an existing one, 4 hours at most), `stop_run` ends it with everything it started; `open_file` opens documents in their own app, never scripts or programs. Only a user's click may start a run: no AI or bridge message reaches `run_file`. Programs are looked for on PATH and in the app's own folder.

### The project folder (File menu)
- `studio-core/src/project.rs` and `ui/files.js`: new files, folders and projects, adding, copying, renaming, deleting, searching, and packing as a ZIP. The same is on right-click in the Explorer. Only the page calls it, on the user's click: no AI or bridge message gets there.
- Everything that changes a file takes `root`, the folder open in the Explorer, and stays inside it, also through links. The top of a drive is refused. Nothing is replaced: a taken name is refused, or gets `(2)` when copying.
- Delete goes to the recycle bin and is never final. On the Windows side `recycle_bin.rs` does it, under WSL through the window helper (PowerShell took 1 to 6 seconds to start). Taking back is Rust only (`from_windows_bin`).
- Starters are in `Backend/templates` and `STARTERS`: at most two for each app, small, working, and in the app's own language. Tested in the program so far: Python, Blender (cube and arm) and FreeCAD (arm). The others follow each app's documented form but haven't run there.
- The ZIP is written here (`write_zip`), without a library. Out stay: `.git`, `node_modules` and other folders that programs fill, earlier packs, and files for passwords and keys (`project::SECRETS`, also in the `.gitignore` of a new repository), which are named in the answer. Up to 4 GB.
- Convert to… lists the runs of `files::RUNS` that make a file (`RunOption.makes`).
- Times on `/mnt/c` (test `how_fast`, ignored; `TARICHA_TEST_DIR`): new, rename, duplicate 0.01 to 0.04 s, new project 0.04 s, a 10 MB file added 0.24 s, delete 0.17 to 0.22 s, 300 files searched for text 0.3 to 0.4 s (names at once), 300 files packed 1.2 s.
- Under WSLg files can't be dragged in from Windows; the installed app gets them through `tauri://drag-drop`.

### Edit: editor, undo, versions (Edit menu, Explorer)
- `studio-core/src/versions.rs` reads and saves UTF-8 text up to 2 MB (`text_open`, `text_save`, in place, with the line endings the file has). A save is refused with `CHANGED` when the file isn't the one that was read (`stamp`); only the user may save over it. Before each save, replace or restore the old file is copied to `~/.taricha/history/<id of the path>/<ms>.<why>` (40 versions, 60 days, readable only by the user; `clear_old` throws old ones away at the start, also of files that are gone). Renaming or moving a file takes its versions along; for files in a folder that is moved they stay behind.
- Timeline = those copies plus `git log` of the file (`scm::file_log`, `file_at`). `version_restore` answers with the version that was there, for undo.
- Replace in all files: `replace_places` shows, `replace_do` does it for the files the user left ticked; when one fails, all go back.
- Undo (`ui/edit.js`): `S.did(label, undo, redo)` after anything that can be taken back. A new command that changes files or connections should call it. It is a list in memory, 50 steps. Deleted files come back with `file_untrash`: on Windows from the newest `$I` record of that path in the recycle bin, elsewhere from the place `file_trash` answered with.
- Moving an app is a step through `savePrefs({ free })` or `savePrefs({ plan })`; `S.settled` marks a place an app got by itself.
- Keys: the table `KEYS` in main.js (id, keys, label, run); the user's own are in `prefs.keys`. Menus name a command by `id`. Search commands lists whatever the menus hold, so a new menu item is in it by itself.
- Text size: `prefs.textSize` scales the `--text-*` tokens.
- Only the user's click or key gets to all this: no AI or bridge message.

### The AI changes things (Make changes, `studio-core/src/agent.rs` and `ui/agent.js`)
- Off until the user turns on Make changes (`prefs.act`). The AI writes blocks in its answer (```` ```act parts blender ````, `formulas`, `write`, `edit`, `run`, and to look: `read`, `list`, `find`, `see`), so any model and provider works. The core reads them, keeps each change under a ticket and answers with what the card shows; Allow sends the ticket back (`agent_allow`), which does exactly what was kept, once. There is no way to allow everything, and there should never be one.
- Held back: files only in the open project, never the whole user folder, hidden files, links, or files for passwords (`project::SECRETS`); no scripts or programs that Windows starts (`STARTS`); a file that changed after the card is refused; characters that hide text are refused; code is shown whole and has a warning, also when the AI read a file before it wrote it. The AI can't delete files, start connections or runs, or reach a terminal: don't add that. Deleting parts has a card of its own.
- Speed on a laptop decides here (4 billion parameters, no graphics card: reads 20 pieces of a word a second, writes 5):
  - `agent/easy.rs` understands simple requests without the AI. Every word must make sense there, or the AI gets it.
  - `agent_rules` stays the same from message to message, and is read ahead while the user types (`agent_warm`). A local model then only reads what is new: what is open now (`agent_now`) is read ahead with them, and goes with a later message only when it changed. A prompt must go on from the whole last one, or it's read from the start: that takes 20 to 50 seconds.
  - "Can you access the app?" is answered by Taricha itself (`about` in agent.js): a small model says no, whatever its instructions say. What can be changed now is `agent_can`, also shown in the chat when Make changes is turned on.
  - After an allowed change there is no second round. It goes on only after a look or a mistake.
  - The tools interface of the servers (`tools`) was measured too: 82 seconds for one ball, and wrong.
- Add-ons: `model_see` (parts, at most 30, metres) and `model_act` (all steps checked first, one undo step, nothing evaluated).
- With your own model: `cargo test -p studio-core --lib a_real_model -- --ignored --nocapture` (`TARICHA_MODEL`). Run nothing else meanwhile, or the times mean nothing.

### Source control for every app's file
- `formats/src/look.rs` (`look(name, bytes)`) lists the parts of an app's own file, each with words and, after `#`, a code that changes when the rest of the part does, plus the picture kept in the file. Blender (reads the list of fields in the file itself, so any version; shapes are compared without order, selection or memory addresses), FreeCAD, Krita, OpenRaster, KiCad, QGIS, Godot, 3MF, spreadsheets. Any other file: the largest whole PNG in it, else only its size. Blender files saved with Compress (zstd) can't be read yet. Every length is checked: the files may be hostile.
- `studio-core/src/compare.rs` puts two versions side by side. `scm::compare` for the Source control view, `versions::compare` for the Timeline, `versions::copy` for Open the older version (a new file, never over another). A new kind of file goes in `look.rs` (or `inspect.rs`) and in `LOOKS` in scm.js.
- `scm::init` writes a `.gitignore` with the files apps make by themselves (`LEFT_OUT`) if there is none; `skip_backups` adds the missing lines on the user's click. When git was never told a name, a commit takes the computer's name for the user.
- In a user's whole folder `scm::status` asks git for the names of new folders only (0.2 s instead of a minute).
- `not_everything` refuses a repository, a commit of all or staging of over 1000 files in a user's whole folder. The view shows at most 300 rows of a list (`MOST_ROWS`): 165,000 froze the window.
- Measured on `/mnt/c`: a 0.6 MB Blender file compared in 0.16 to 0.19 s. Real files so far: Blender 5.3. The others are tested with small files made in the test.

### Connections (two apps on the same work at once)
- The Connections menu sits beside Bridges. A connection goes from an app, or any file, to another app (`studio-core/src/connect.rs`), and the pair picks the way:
  - code: a `.py` file runs inside Blender, FreeCAD, KiCad, QGIS or Krita each time it is saved (`bridges/shared/taricha_code.py`; bundled with Blender's add-on as `taricha_link_code.py`). `update(t)` in it is called up to 60 times a second (as often as the app can draw; the timer runs on `Code.wait()`), and `t * speed` goes on from where it is when the Speed slider moves instead of jumping (`_Smooth` in taricha_code.py, test `t_times_a_slider_goes_on_from_where_it_is`); `control("Speed", 1, 0, 5)` becomes a slider in Taricha, with its number beside it to type in: up to the slider's end, or to a fifth number `control("Turns", 3, 0, 9, 20)`. A slider with "speed" in its name goes to 10 at least, by sliding and by typing (`barEnd` in connect.js, `TYPED_SPEED` in taricha_code.py). A run first removes what its last run made, never the user's own parts (tags in Blender and FreeCAD, ids in KiCad, QGIS and in Krita). A typo leaves the version before it running; code that never ends is stopped after 30 s (55 s for the first script an app runs since it was opened, because the app may still load its own parts: `FIRST_LIMIT`; 3 s for `update`); all of it stops when Taricha is quiet for 15 s.
  - model: Blender ↔ FreeCAD, selected or all visible parts, as triangles, converted with `glue::convert`; parts keep their place and material when they change.
  - file: STL, OBJ, STEP, SVG, GeoJSON… read again by the other app after each save. STL, OBJ and PLY name no unit, so the user picks it.
  - run: a file in `files::RUNS` runs again after each save (a program still running is stopped first), and what it makes can go on to another app (OpenSCAD → Blender, KiCad board → FreeCAD).
- A script written for an app (it imports `bpy`, `FreeCAD`, `pcbnew`…) also runs in plain Python: `bridges/shared/taricha_plain.py` stands in for modules that exist only inside the app, says so, and the rest runs (`written_for` in files.rs holds the same module list: change both). A save should reach the output in under 300 ms; measure with `cargo test -p studio-core -- --nocapture a_script_for` (`TARICHA_SPEED_DIR` picks the folder).
- One app can go to several (up to 12), and an app can pass on what it shows (VS Code → Blender → FreeCAD). Such links share a `group`: one shape in the Connections tab, one Start, and a Start and Stop for each link too. What a row gets: the same file, a file of its own, or the parts another app of the connection shows. `conn_save` takes all links of a group at once and removes the ones left out; links of several groups in one save become one group, a group that falls apart is split, and links that didn't change keep running. `conn_delete` takes a link's id or a group's. Two runs at the same moment never write the same file (`Writing` in files.rs).
- The picture (`ui/shapes.js`): apps are points, a line stands between two apps for everything that goes along there, with an arrow at each end that gets something (two apps a line, three a triangle…; faint dots complete the shape), separate connections stand side by side, connected apps without a link wait beside them. Drag an app to move it, the space between the apps to move the shape, the empty space to slide the picture; places are kept in `prefs.map`, and Tidy up in a menu forgets them. Drag from the + on an app to another app, or drop an app on another one, to connect them (also between shapes, which joins them), drag a line to put its nearest end on another app, click a line for its panel, which holds everything about that connection; right-click it, or More in the panel, for the menu (Start, Stop, One way or Both ways, Parts, Formulas, Add a file, Cut, Edit); an app's menu does the same from the keyboard. A drawn line takes the file the app already works on, its parts or the file open in it, in whichever direction `conn_check` allows; else the dialog opens. It is Off until Start. The picture changes at once and the core follows (`change` in connect.js). The webview draws without the graphics card, so while something is dragged (`studio.dragging`) the live pictures of the apps stand still and the list isn't read: 61 frames a second instead of 15.
- The panel beside the picture is closed until a line is clicked. It shows that one connection, another line takes its place, and X or Esc closes it (`picked` in connect.js is null then).
- What a line passes (that panel; This line or the Whole shape, the direction, the formulas made in an app and the menu are folded under More options, whose title says what is set there; open or shut is `prefs.lineMore`): files, live parts and formulas, one way or both ways. Each file or direction is a link of its own; `linesOf` in connect.js puts them together per two apps. `conn_ways` says what an app takes, `conn_check` decides. Refused: the same thing twice, the same file in both directions, more than 12 links in a group. Back to one way is one `conn_save` without the links of the other direction: the core then takes the parts that came that way out of the app. A direction that was added starts with a click on Start, like every link.
- Formulas on a line: Choose formulas opens the Formulas tab for that line, and Back to connections returns to it. They go to the apps of a line that is on. One way: only the app the line comes from may change the sheet; both ways: both may. Kept in prefs: `lineFormulas` and `lineWays`.
- Send the formulas in an app (same place in the panel, one box for each direction, `prefs.lineOwn`): the formulas the user made in the app itself go into the sheet and on to the app at the other end, again at each change. From Blender: numbers in custom properties and drivers. FreeCAD: spreadsheet cells with an alias, variable sets and formulas in parts. QGIS: the project's variables. Any other app: the script that goes along the line (`TAKES` in formulas.js). An app without a live link gets a file, written again at each change. `formula::from_app` lets a formula through only when Taricha comes to the same number as the app, else its number goes. A line of the user with the same name is never replaced; which lines came from where is in `prefs.ownLines`. Both ways, or one way with Change them in <app> too ticked (`prefs.lineOwnBack`; the parts still go one way), a number changed in the sheet or in the app at the other end goes back to its place in the app, never over a formula. That is how a FreeCAD part is changed from Blender, since parts arrive as a copy: 0.22 to 0.31 s from the new number to the new shape, but up to 3.3 s right after the apps started (test `a_dimension_changed_in_real_blender_rebuilds_the_part_in_real_freecad`, FreeCAD 26.3 and Blender 5.3).
- Speed: a save, a changed part or a changed number should be in the other app in under 300 ms. `LOOK_EVERY`, `QUIET`, `LOOK_AGAIN`, `LOOK_BESIDE` and `ASK_PARTS` in connect.rs and the wait in `follow` (formulas.js) set that. Measured with Blender 5.3 on an Intel UHD 620: script 0.07 to 0.12 s, a file it imports 0.15 s, STL 0.10 to 0.18 s, script through Blender to a third app 0.10 to 0.18 s, formulas there and back 0.07 s plus the waits. In the running app, with a robot moving at speed 10 and formulas both ways: script 0.15 to 0.18 s for a typical save (now and then over 0.3 s), sheet to Blender 0.16 to 0.20 s, Blender to sheet 0.10 to 0.19 s. A save of the script itself never waits for the look through its folder (`look` in connect.rs), which takes 0.07 to 0.35 s from WSL. A save that the app takes in under half a second (`SHOW_WORKING`) leaves the state at Live instead of flashing Working. Big models take longer.
- A file that a script uses and that was saved while the script ran makes it run once more (`after_run`), never over and over.
- An app shown Inside shows its own window, so what a connection moves in it looks as smooth as the app can draw it. Its picture is then taken once a second only, since each one holds up the app's drawing. Parts from Blender to FreeCAD are asked for again at once while they move.
- `every_app_in_connections_of_twelve` (ignored; needs `TARICHA_STUBS`, a folder that is first on PATH) runs all 28 targets with each kind of file, twelve at a time, with stand-ins for the apps.
- Rule: only the user's click on Start starts a connection, each time Taricha is opened. Saving the file is what runs it after that. No AI or bridge message reaches `conn_*`,. Stop, disconnecting the app or closing Taricha ends it. A run may replace only the file its own connection made, and only while nobody changed it since.
- Add-ons take code, parts and files only from Taricha: it puts a random key beside each add-on (made once, `~/.taricha/link.key`), the add-on sends a random `nonce` in its handshake, and the hub answers with their HMAC (`proof`). Another program on the port can't give that and gets no answers. The add-on proves itself the same way (see Security).
- Saved in `~/.taricha/connections.json` (readable only by the user). Endings an add-on reads are listed in `connect.rs` (`READS`) and in the add-on: change both.
- An app that was open before an add-on update has to be opened again from Taricha once.
- Tested with a real Blender: `TARICHA_TEST_PORT` and `TARICHA_TEST_DIR`, tests `real_blender_runs_code_and_sends_parts` (prints the times) and `real_blender_takes_formulas_both_ways`. With another real app: test `real_app_runs_code_and_takes_formulas`, where `TARICHA_TEST_APP` names the app (`freecad`, `krita`, `kicad` or `qgis`); for FreeCAD, put a `block.step` and a `block.stl` in `TARICHA_TEST_DIR` first. Tested so far: FreeCAD 26.3 (link, script, formulas both ways, measure, material, STEP and STL files), Krita 5.3.5 and KiCad 10 (link, script, picture), and QGIS 4.4 (link, script, picture, formulas both ways, a GeoJSON read again after a save). OpenSCAD 2021.01 to Blender 5.3 on Windows: test `real_openscad_shows_in_blender`, 0.8 to 0.9 s from a save of a small model to Blender, a typo leaves the model before it. KiCad's `FromMM` refuses a slider's number, so its add-on turns it into a plain one (`takes_sliders`).

### Formulas, materials, motion and conversions
- One sheet of `name = expression [in unit]` lines (`glue/src/formula.rs`; core `studio-core/src/formulas.rs`), kept in `~/.taricha/formulas.txt`. It takes up to 500 lines, and 400 numbers, names and signs in a line. Numbers carry their unit and the units are checked through the whole formula. `t` is seconds, `g0` gravity, `steel.density` a material's value. Everything goes out in SI, angles in radians.
- Every bridge gets it in the form it can use (`formula::target`): in its own language (Python, Octave and MATLAB, Scilab, OpenSCAD, ngspice, Modelica, Tcl, LAMMPS, GDScript, Rust), as results in its own units (SolidWorks, Fusion 360, AutoCAD, OpenFOAM, CalculiX) or as a table. A new tool needs a line there only for more than a table.
- Test runs the file in a program through `files::RUNS` and compares what it prints (`taricha name value`) with Taricha's own values.
- Live in Blender (custom properties and drivers on an empty called Formulas), FreeCAD (a spreadsheet) and QGIS (project variables): the app works it out, and a number changed there, by hand or by a script, comes back into the sheet. Starts with a click on Send, read eight times a second until Stop (once a second when nothing comes back). Several apps can follow the sheet at once, each one way or both ways.
- After Send or Save file the tab shows the next step in that app (`nextIn` for apps with a live link, `USE_FILE` by app or file ending, with the units of that file from `USE_UNITS`, since most files are in metres and radians and many apps are not; `formulas_send` answers with the place and the names the formulas have there). Try an example puts three `box_` lines in the sheet, sends them and has Blender or FreeCAD make a box that follows them (`formulas_example`, `model_example` in the add-ons; the box is made once, beside what is there).
- The add-on commands are called `model_*` (`model_formulas_in`, `model_formulas_out`, `model_formulas_own`, `model_formulas_set`, `model_example`, `model_measure`, `model_material`, `model_motion`, `model_see`, `model_act`), so they need Taricha's proof.
- Materials (`glue/src/material.rs`): 116 in 9 kinds (metals, wood, plastics and rubber, composites, fibres, stone, glass and ceramics, insulation and soft materials, liquids, gases), typical values at room temperature. 0 means no source gave a value: a formula that asks for it then says the material has none, and the CalculiX text leaves that card out (without stiffness or Poisson's ratio there is no text at all). Never fill in a guess.
- Save motion on a moving Blender connection plays the script step by step on copies of the parts and writes a .glb (Godot, Unreal, Maya) and a .csv (ROS 2, MATLAB): metres and degrees, against the part that carries each one.
- A connection's `up` says which way is up in an STL, OBJ or PLY; empty means as the reader takes it.
- `RUNS` in files.rs also converts between file types (STL, OBJ, PLY, FBX, GLB with Blender; STEP and IGES with FreeCAD; SVG, PNG and DXF with Inkscape). Add new runs at the end: the place in the list is the id. STL counts as millimetres.
- Taricha writes some files itself, without a program (`formats/src/write.rs`; tool `studio` at the end of `RUNS`): an STL to STEP (AP214), IFC4 or DXF (R12, 3D faces, which FreeCAD, KiCad and Inkscape skip: use STEP for them; LibreCAD draws them flat, seen from above), and a DXF drawing to a Gerber board outline. What can't be carried over is refused or named in the answer.
  - From an STL: triangles in one plane become one flat face with its holes; curves stay flat faces, in STEP too. A shape that isn't closed, has a hollow inside or has parts that touch becomes a surface, not a solid, and the answer says so. In IFC each part is a building element proxy. Refused: no shape in the file, more than 60,000 triangles, or a shape too far from the zero point to keep its details.
  - Gerber outline: lines, arcs, circles and polylines, in the drawing's unit (millimetres when it names none, and the answer says so). Texts, dimensions, points and hidden parts or layers are left out and counted. Refused: splines, blocks and everything else that isn't a line or an arc, 3D or tilted drawings, units it doesn't know, and drawings over 10 m.
- With real programs: `cargo test -p studio-core -- --ignored real_programs` (Python, Blender, and what it finds of OpenSCAD, Octave, Scilab, OpenModelica, OpenSees and LAMMPS) and `cargo test -p studio-core -- --ignored real_apps --nocapture` (`real_apps_read_what_the_studio_writes` in files.rs: runs what it finds of LibreCAD, OpenSCAD, FreeCAD, Inkscape and KiCad, and compares the volume of a STEP Taricha wrote after FreeCAD read it). `TARICHA_TEST_DIR` picks a folder Windows sees too. Tested in the programs so far: Blender, OpenSCAD, FreeCAD 26.3 (also reads the STEP and IFC Taricha writes), Inkscape (its conversions) KiCad 10 (rules check, STEP, GLB), Octave 11.3 (the formulas) and LibreCAD 2.2.1.6 (opens the DXF Taricha writes, at the right size). Scilab, OpenSees, OpenModelica and LAMMPS are not tested yet. FreeCAD's sheet holds angles as plain numbers in radians and FreeCAD takes a plain number for degrees, so an angle needs `* 1 rad` there (`nextIn`).

## Skill packs (17 disciplines)
A pack fills in the usual settings and formulas of a field and tells the AI about them. It is off until the user picks one in the Formulas tab, one at a time. Apps are not part of a pack: which fields a bridge serves is `TOOL_FIELDS` in data.js.

- Each pack is a `Backend/packs/<discipline>/pack.toml`: `id`, `name`, `version`, `discipline`, `about` (one line), `guide` (for the AI), `formulas` (lines for the sheet) and `[[fields]]` (`name`, `label`, `type`, `default`, `unit`).
- Field types: `number` becomes a line in the sheet, in its unit; the user may type another one, such as `8 ft`. `material` is a choice from the material list, put in the formulas where `{name}` stands. `text` is only for the AI.
- The 17 packs are built into the app (`BUILT_IN` in `crates/packs/src/lib.rs`: a new one needs its name there). A user's own go in `~/.taricha/packs/<name>/pack.toml`; copy `_template` for that. One with an `id` Taricha already has, over 64 KB or with more than 50 fields is left out.
- Put in the sheet adds the settings and formulas. Later it replaces only lines the pack put there itself, never one the user changed.
- While a pack is on, its settings and `guide` go into the AI's system message (up to 4,000 characters).
- Kept in prefs: `pack` (which one is on), `packValues` (the settings) and `packLines` (the lines each pack put in the sheet).
- The test `every_pack_works_out` works out each pack with its defaults and writes it for every app.

| Pack | Works out | Fields |
|------|-----------|--------|
| `3d-animation` | frames, length and render time | frame_rate, duration, image_width, image_height, frame_render_time, engine |
| `architecture` | room sizes, drawing scale and stairs | drawing_scale, room_length, room_width, room_height, storey_height, step_rise |
| `chemical` | flow, pressure and heat in a pipe | medium, pipe_diameter, pipe_length, flow, viscosity, warming |
| `civil` | a square footing under a column | footing_material, column_load, soil_capacity, footing_depth |
| `electrical` | current, cable and voltage drop | voltage, load_power, cable_length, cable_area, hours_a_day |
| `energy` | what solar panels give and cover | panel_area, panel_efficiency, sun_hours, system_losses, daily_use |
| `fashion-textile` | fabric needed and garment weight | fabric_type, color_way, pattern_size, fabric_weight, fabric_width, garment_area, seam_length, layout_use, seam_allowance, garments |
| `game-design` | jumps, speed and time for a frame | genre, frame_rate, jump_height, jump_time, run_speed |
| `industrial` | weight and cooling of a moulded part | part_material, part_volume, wall_thickness, parts, melt_temperature, mould_temperature, release_temperature |
| `mechanical` | a round shaft that turns | shaft_material, torque, shaft_diameter, shaft_speed, shaft_safety |
| `print` | pixels and paper weight | page_width, page_height, bleed, dots_per_inch, paper_weight, sheets |
| `software` | load, traffic and downtime | language, requests, response_time, kilobytes_each, availability |
| `sound` | file size, delay, beats and notes | sample_rate, bit_depth, channels, sound_length, tempo, buffer_size, tuning |
| `structural` | a beam on two supports with an even load | beam_material, span, beam_load, beam_width, beam_height, beam_safety, bend_limit |
| `systems` | parts in a row, a spare, and a step | subsystem, part_a, part_b, target, time_constant |
| `ui-ux` | column grid and text sizes | screen_width, columns, gutter, side_margin, text_size, type_scale |
| `video` | frames, file size and compression | codec, frame_rate, video_length, image_width, image_height, megabits_a_second |

## Rust crates (9)
| Crate | Responsibility |
|-------|---------------|
| `studio-core` | Wires everything together; exposes Tauri commands to UI; holds provider settings, keychain access, workspace state |
| `ai-client` | AiProvider trait + OpenAI-compatible adapter (local servers, OpenAI, Anthropic, Gemini, OpenRouter, Groq, Mistral, DeepSeek, xAI, NVIDIA); SSE streaming; model listing and local server scan |
| `store` | OS keychain vault for API keys (`keyring` crate); nothing written to disk in plain text |
| `glue` | Units with exact factors (`UNITS`: length to viscosity, angles too), the formula sheet (`formula.rs`), 116 materials in 9 kinds (`material.rs`) |
| `packs` | Skill-pack schema, loader, validator; the built-in packs and the user's own (`all`), and a pack's lines for the formula sheet (`lines`); packs are data files (TOML); a broken one is left out |
| `bridge-hub` | Local IPC server (TCP, 127.0.0.1:8765); JSON-lines protocol for tool adapters |
| `workspace` | Per-tool display modes, connection state, layout, activity log |
| `formats` | `inspect`: what is in an exported file (counts, units, layers, parts); `look`: the parts and picture of an app's own file, for comparing versions; STL and JSON mesh reading and writing; `write`: STL to STEP, IFC4 and DXF, and a DXF drawing to a Gerber outline |
| `runner` | Child processes for solvers/exporters; no shell, argv only, timeout, Stop (ends the whole process group), capped output |

## Tauri commands (all registered)
`set_settings`, `chat_stream`, `get_tools`, `set_display_mode`, `connect_tool`, `disconnect_tool`, `hub_status`, `scan_tools` (looks for every bridge app on this computer: PATH, Program Files and AppData, /Applications, /opt, snap and Flatpak, plus a Python import for PyPSA and OpenMC; under WSL the Windows side too. Figma and Penpot count as web apps. Sets each tool's `found` (installed, web, missing) and `found_at`; code: `studio-core/src/found.rs`), `get_activity_log`, `clear_activity_log`, `list_dir` (read-only: names and sizes, at most 2000; names with a dot in front are skipped, on Windows also what is marked hidden), `home_dir`, and for the project folder (below) `places`, `path_here`, `path_text`, `file_starters`, `file_new`, `folder_new`, `project_new`, `files_add`, `file_copy`, `file_rename`, `file_trash`, `file_untrash`, `file_move`, `file_move_into`, `text_open`, `text_save`, `text_stamps`, `file_timeline`, `version_text`, `version_restore`, `version_compare`, `version_copy`, `replace_places`, `replace_do`, `file_reveal`, `project_zip`, `file_search`, `file_search_more`, `file_search_stop`, `scan_local_models` (asks every listening TCP port above 1024 for a model list: /proc/net on Linux, netstat/tasklist on Windows and, through interop, from WSL, lsof on macOS; plus the default ports of Ollama, LM Studio, Jan, GPT4All, llama.cpp/LocalAI, vLLM, KoboldCpp, text-generation-webui, Cortex. Also lists models installed but not served: Ollama manifests, LM Studio, Jan, GPT4All, Hugging Face cache, loose .gguf in Downloads/Desktop/Documents/models; under WSL also the Windows user folders. Code: `studio-core/src/discover.rs`), `chat_cancel` (Stop, for one `turn`), `agent_rules`, `agent_now`, `agent_warm`, `agent_easy`, `agent_read`, `agent_allow`, `agent_drop` (what the AI may do, see above), `warm_model` (loads the local model again when the user clicks into the message box after 4 quiet minutes), `update_check` and `update_page` (Help, Check for updates), `quicker_model` (when the local model can't skip its thinking: the largest one on the server that can and isn't much larger, or empty text; the box above the message then offers it), `chat_list`, `chat_read`, `chat_save`, `chat_delete` (saved AI sessions, `studio-core/src/chats.rs`: one JSON file each in ~/.taricha/chats, readable only by the user), `open_tool`, `focus_tool`, `tool_icon`, `windows_supported`, `warm_screens` (starts the window helpers when apps are connected, so the first click is quick), `view_tool`, `shot_tool`, `place_tools`, `outside_windows` (titles of the windows that connected apps have on the desktop), `file_info`, `run_file`, `stop_run`, `open_file`, `conn_list`, `conn_targets`, `conn_check` (what a connection would do, or why it can't), `conn_ways` (what can go from one app to another: parts, and the endings of files), `conn_save`, `conn_delete`, `conn_start`, `conn_stop`, `conn_stop_all`, `conn_control` (a slider), `conn_show` (its file in VS Code), `conn_open_file` (the file open in a linked app), `conn_motion` (saves what a running script moves), `formulas_uses`, `formulas_load`, `formulas_work`, `formulas_take`, `formulas_write`, `formulas_send`, `formulas_example` (the box of Try an example), `formulas_read`, `formulas_own` (the formulas made in the app itself), `formulas_give` (numbers of the sheet, back to them), `formulas_test`, `packs` (Taricha's own and the user's), `pack_lines` (a pack's lines for the sheet, with the user's settings), `materials`, `material_text`, `part_measure`, `part_material`, `table_read` (numbers of a CSV for the graph), `conn_example` (writes the robot arm script, never over a file), `read_pdf_text` (text of an attached PDF sent as base64; at most 40 MB, text cut at 120,000 characters, scanned PDFs without a text layer are refused), `list_models`, `key_status`, `forget_key`, and source control for the folder open in Explorer: `scm_status`, `scm_diff`, `scm_stage`, `scm_unstage`, `scm_discard` (tracked files only, after a confirm step in the UI), `scm_commit`, `scm_init`, `scm_log`, `scm_compare` (what changed inside an app's file), `scm_skip_backups`. AI customizations (`studio-core/src/custom.rs`, Markdown text only, nothing runs): `custom_list` (skills, rules, prompts and chat modes found in ~/.taricha, the open folder (AGENTS.md, CLAUDE.md, .github/copilot-instructions.md, .github/instructions|prompts|chatmodes, .cursor/rules, .claude/skills|commands) and each home folder (~/.claude skills and commands, VS Code User/prompts); plugins from ~/.claude/plugins, Taricha's plugins folder and Desktop, Documents, Downloads and project folders (folders with .claude-plugin/plugin.json, 4 levels down), each with whether it adds an MCP server, language server, hooks, agents or scripts; under WSL also the Windows user folders; returns { items, plugins }, read many at a time and kept until a refresh, also after a restart, in ~/.taricha/found.json; the sheet shows the last list at once and looks again when it is over 30 minutes old), `custom_read` (only Markdown files under those places), `custom_create` (a skill, rule or prompt saved in ~/.taricha), `custom_add_plugin` (copies only the Markdown files and plugin.json of a plugin folder), `custom_remove` (Taricha items only). Terminal panel: `term_open` (the user's shell, $SHELL or PowerShell, in a pseudo-terminal through `portable-pty`, started in the Explorer folder; at most 8), `term_write`, `term_resize`, `term_close`; every shell ends when the window closes (`studio-core/src/terminal.rs`). Only keystrokes the user types reach a terminal: no AI or bridge command writes to it. These run the `git` program with an argument list (no shell, no credential prompts; under WSL a folder on the Windows side uses the Windows git, which is about 20 times faster there), only local commands (no fetch, pull or push), and refuse paths outside the repository (`studio-core/src/scm.rs`). `set_settings` returns where the key went: `keychain`, `session` (keychain unavailable: memory only until the app closes) or `none`

## Tauri events (all emitted)
Chat events carry `{ turn, message }`: several sessions can answer at once, and the UI matches each piece to its session by `turn`. While other answers are running, a reply may wait up to 15 minutes for its first piece, since local servers often answer one at a time. `stream-chunk`, `stream-thinking` (reasoning text from a thinking model, shown behind the button Thinking, closed until the user clicks its arrow). Chat streams give up with `stream-error` after 3 minutes without a first piece or 90 seconds between pieces. A local model thinks before answering only while Think first in the message box is on (`prefs.think`, off by default: on a laptop it takes minutes); online models decide for themselves; a model whose Ollama template opens `<think>` by itself (qwen3:4b) can't skip it, so it isn't asked to (`always_thinks`), or its reasoning would land in the answer; reasoning (from `delta.reasoning`/`reasoning_content`, or text a server puts between `<think>` tags) goes only to the collapsed steps block, never into the answer. Choosing a local model loads it in the background (warm-up), `stream-error`, `stream-done`, `term-output` ({ id, data: base64 bytes }, empty data when the shell ended), `tool-connected`, `tool-disconnected`, `tool-state-changed`, `screens-changed` (the window of an app shown inside changed), `window-dropped` (a window of a connected app was let go over the workspace: { tool, window, title }), `connections-changed`, `activity-logged`

## Frontend
Layout follows VS Code: menu bar on top, activity bar and side panel on the left, workspace in the middle, AI panel on the right. The bottom panel has five tabs, Terminal, Output, Connections, Formulas and Activity log; it hides with Ctrl+J or its toggle at the top right of the menu bar (Ctrl+` shows the terminal, Ctrl+Shift+` opens another). Both side panels and the bottom panel can be resized by dragging their edge and collapse like Claude's sidebar (toggle at the top-left/top-right of the menu bar, Ctrl+B / Ctrl+Shift+A, or drag past the edge). Black surfaces; orange is used for outlines, the active item, focus and the primary action. The panels have round corners (`--radius-panel`) and lie beside each other with a gap (`--gap`, the same number as `GAP` in state.js); the drag handles are in the gaps, which light up orange. The window of an app inside gets the same round corners from the helper (`CreateRoundRectRgn` in `screens_helper.rs`: change both).

The Help menu opens a guide (`helpDialog` in index.html, one `section` for each topic, F1 opens it). When a button, a menu or the way something works changes, change its topic too.

An app's label (chip) in the AI panel is there only while the app is open; × takes it away and the AI is no longer told about that app, until the user clicks Open or Connect for it (`isUp` and `renderChips` in state.js). An app without a live link in its own window can't tell whether it is open: its label stays until ×.

| File | What it does |
|------|-------------|
| `Backend/apps/desktop/ui/index.html` | Menu bar (File, Edit, View, Bridges, Connections, Help); activity bar (Explorer, Bridges, Source control); side panel with the Explorer and the Bridges view (field picker on top; the active field's bridges first, the rest grouped by tier with the fields each serves); workspace sheets plus the activity log panel; AI panel (each answer opens with a collapsed block listing its steps and the model's reasoning, then the answer formatted from a safe Markdown subset built as DOM nodes; composer with + for PDF, image and text attachments, Enter to send, an up-arrow send button that becomes a square Stop; model picker: "On this computer" scans for local models and applies one with a click; "Online with a key" detects the provider from the pasted key and loads its models; context chips, streaming chat); panel toggles and drag handles; status bar; help dialogs |
| `Backend/apps/desktop/ui/data.js` | The lists: `TOOL_META` (tier and link type per bridge id), `FREE_OPTIONS`, `TOOL_FIELDS` (which fields each bridge serves), fields and AI providers |
| `Backend/apps/desktop/ui/state.js` | State, prefs, Tauri invoke wrapper, core events, helpers (`$`, `el`, `redraw`), panel layout and sizes (clamped so the workspace keeps 320px), activity log, chips, status |
| `Backend/apps/desktop/ui/bridges.js` | Field picker and the Bridges tabs (Connections found / Not on this computer, from `scan_tools` at start and on Scan again; orange dot = on this computer or the web, filled when connected; gray dot and "App not found" otherwise), Connect and Open |
| `Backend/apps/desktop/ui/explorer.js` | The folder in the Explorer (`list_dir`, `home_dir`) |
| `Backend/apps/desktop/ui/ai.js` | AI chat, answers as they come in, Markdown, attachments, settings and the model picker |
| `Backend/apps/desktop/ui/start.js` | What the panels' own controls do, and the start |
| `Backend/apps/desktop/ui/scm.js` | Source control view (Ctrl+Shift+G): branch and how many commits to push, commit box (commits what is staged, or everything when nothing is), Staged and Changes lists with stage, unstage and discard, each file labelled with the tool that opens it, recent commits; viewer over the workspace: line diff for text, and for app files the parts, facts and pictures before and now |
| `Backend/apps/desktop/ui/views.js` | The workspace sheets of connected apps: where each window goes, the pictures under them, what its buttons do, and the taskbar. Loaded before state.js |
| `Backend/apps/desktop/ui/sizes.js` | The size of each app in the workspace: its own, or shared with the others. Loaded before views.js |
| `Backend/apps/desktop/ui/sessions.js` | AI sessions: a tab per open session with a status dot (pulsing orange = answering, orange = new answer, hollow = idle), New session, the list of all sessions (open, delete after a second click), saving after each message and restoring the open tabs at start. Closing a tab keeps the session. Each session has its own messages, draft, attachments and running answer (`makeSession` in ai.js) |
| `Backend/apps/desktop/ui/agent.js` | Make changes: the cards with Allow and Don't allow, Undo beside what was done, and going on after a look |
| `Backend/apps/desktop/ui/formulas.js` | Formulas tab: the sheet, its results, Send, Test, Save file, Take formulas, materials and Measure the part; the skill pack: choosing one, its settings, Put in the sheet, and what the AI is told (`packNote`) |
| `Backend/apps/desktop/ui/files.js` | The File menu, the right-click menu in the Explorer, the windows to choose a folder or files, and search |
| `Backend/apps/desktop/ui/edit.js` | Undo and redo, and cut, copy, paste and select all for text or files |
| `Backend/apps/desktop/ui/editor.js` | The text editor at the left of the workspace: tabs, save, find and replace, Replace in all files; text that isn't saved is kept in localStorage (`studio.drafts`) |
| `Backend/apps/desktop/ui/outline.js` | The folds of the Explorer: Outline (rows by file type in `LINES`) and Timeline with its comparison |
| `Backend/apps/desktop/ui/run.js` | The card under the file tree for the picked file (what is in it, Run, Open and Show graph buttons), the graph of a table, and the Output tab of the bottom panel |
| `Backend/apps/desktop/ui/shapes.js` | Draws the connections as shapes and says what the user did with them (drag, click, keys); loaded before connect.js |
| `Backend/apps/desktop/ui/connect.js` | Connections: the dialog that sets one up (says what it will do before it is saved), and the Connections tab with Start, Stop, sliders and what the code prints. Start connects and opens both apps, each Inside or Outside as chosen in the dialog (the same choice as on the app's row) |
| `Backend/apps/desktop/ui/custom.js` | Customize sheet in the AI panel (sliders button): find and turn on skills, rules and chat modes from Taricha, the open folder, Claude Code, VS Code and Cursor; prompts run with /name in the composer (suggestions as you type); New skill and Add plugin forms; chips above the chat for what is on. The Plugins tab lists every plugin found on the computer (no app names) with one Use switch each and a check against the chosen model: Works, Partly (parts that need a program don't run here), Too large (more than a message can carry for that model's estimated context) or Won't work. What is on goes into the system message (up to 40,000 characters or half the model's estimated context, then descriptions only); the ids are kept in prefs (`customOn`) |
| `Backend/apps/desktop/ui/terminal.js` | Terminal tab of the bottom panel: one or more shells drawn with xterm.js (`ui/vendor/xterm`, MIT, vendored unchanged), New and Close buttons, a chip per shell when more than one is open; opens a shell the first time the tab is shown |
| `Backend/apps/desktop/ui/main.js` | Menu bar (keyboard: Alt, arrows, Home/End, Esc, type-ahead), shortcuts (Ctrl+Shift+E/B/A, Ctrl+J, Ctrl+B, Ctrl+O, Ctrl+F, Ctrl+Q), activity bar, panel toggles, drag handles (arrows, Home/End, Enter collapses, double-click resets) |
| `Backend/apps/desktop/ui/style.css` | Black and orange theme; reference palette plus semantic tokens; layout grid; the AI panel floats over the workspace below 820px |

Panel layout and sizes, field, AI provider, model and server address, and the open folder are kept in localStorage (`studio.prefs`). The API key is never stored there: it goes to the OS keychain, or stays in memory for the session when the keychain is unavailable (WSL has none), and the last model is restored on start.

### Tests of the page
`node Backend/apps/desktop/tests/run.mjs` runs all of them in about a minute, `run.mjs connections edit` only those two. It needs Node 20.11 and Edge, Chrome or Chromium, and nothing else.
- Each test is the real page in a browser without a window. `tests/core/` stands in for the Rust core, so nothing on the computer is read, started or changed. A mistake that nothing in the page caught counts as failed, and so does a test that stops halfway.
- A new command that the page waits for needs an answer in `core/core.js`, in the form the real one has: `null` where the core gives a list made errors that nobody saw.
- A new test is a file with `test(async () => { … ok('what is right', condition, what was there) })` and a line in `TESTS` in run.mjs. They aren't in `ui/`, because all of that goes into the app.

## Licensing (bridges)
Keep each `bridges/tier*/<tool>/` folder under the license of the tool it adapts (paid tools: MIT, since nothing of the tool is in it):
- GPL tools (Blender, KiCad, Krita, Scribus, Ardour, Seamly2D, Natron, LMMS, DWSIM, QGIS, Kdenlive) → GPL-3.0-or-later
- LGPL tools (FreeCAD) → LGPL-2.1-or-later
- MPL-2.0 tools (Penpot) → MPL-2.0
- MIT/Apache tools (VS Code, Figma TS, Godot, Bevy, ROS 2, SU2, O3DE, PyPSA) → MIT or Apache-2.0
- Proprietary tools (tier4) → file-based first, no API bridge unless a licensed user asks

## Publishing
- Taricha is MIT (`LICENSE`). Each add-on names its own license at the top; the texts are in `LICENSES/`. `Backend/notices.py` writes the licenses of all libraries inside the app (`LICENSES/THIRD-PARTY-NOTICES.txt`, not in git); `installer.sh` runs it and puts them in the folder `licenses` of the installed app. A new library must have a license that allows this: no GPL inside the app itself.
- `PRIVACY.md` and Your privacy in the Help guide say what is stored and sent: change them when that changes. `installer.sh` keeps the builder's user name out of the program (`--remap-path-prefix`).
- Names of other apps only say what Taricha works with. No logos of them in the repository.

## Security
- API keys in OS keychain (`keyring`), never plain text.
- App makes no network calls except to the user's chosen provider, and to GitHub on a click on Check for updates (`studio-core/src/update.rs`): it reads only the number of the newest release and opens a fixed page in the browser. `PUBLISHED_AT` there is the place on GitHub, `owner/name`; while it is empty nothing is asked. A release is a GitHub release with a tag such as `v0.2.0`, the same number as `version` in tauri.conf.json.
- Skill packs are data only: nothing in them runs. If packs ever get code, it runs only in a WASM sandbox (`wasmtime`; not a dependency until then).
- Tauri minimum permissions + strict CSP (`tauri.conf.json`).
- `cargo-audit` and `cargo-deny` in CI; sign releases (not done yet).
- What comes from outside, and what holds it. Each line has a test that tries to break in: keep those, and add one for each new way in.
  - The hub's port (`bridge-hub/tests/break_in.rs`): any program here can connect and call itself Blender. Taricha and add-on both show that they have `link.key`: the hub signs the add-on's `nonce`, the add-on signs `addon:<tool>:<challenge>`. With a key set, a link that hasn't shown it is asked nothing, isn't live and ends after 5 seconds; `keyless` then says that the app has an older add-on. The add-ons answer nothing, not even reads, to a hub that didn't prove itself. The hub signs only 32 hex digits, or its own challenge could be sent back to it. 64 connections, 5 seconds and 16 KB each for the handshake and the proof; an add-on takes 64 KB a line from an unproven hub.
  - A project from someone else (`a_folder_from_someone_else_starts_nothing` in scm.rs): its git settings and hooks can start programs as soon as git looks. All git calls go through `scm::git`, which switches off what `runs_something` finds in the settings of the repository, all hooks, submodules' contents and the network, and says itself where the files are. It always starts git in the repository itself (`root_and_path`), never in a folder further down, which may pose as a repository of its own, and never lets a git inside a submodule show the changes (`a_repository_inside_a_harmless_one_starts_nothing`). Where a filter was switched off (git-crypt), stage, commit all and discard are refused: files would be stored unencrypted.
  - The AI (`studio-core/src/agent/tests.rs`): what it writes may come from a file or website it read. See The AI changes things.
  - Submodules and LFS: stage and commit are refused when a submodule has a setting that starts a program, discard when the repository names an LFS program (`no_way_around_the_list_of_programs`).
  - Links in a project (`a_link_leads_nowhere`): the editor, versions, replace and compare don't follow one, and new files never land on one.
  - Files (`formats/tests/hostile.rs`): damaged copies of every kind, and small ones that blow up: a list from a file needs a limit before it is searched for doubles, and so does a name before it is copied. What git answers stops at 300 MB (`a_file_that_blows_up_is_refused`). A PDF is read by a second process of Taricha (`--read-pdf`, `pdf_text_apart`, one minute), because its library can crash.
  - What the user types (`studio-core/tests/typed_nonsense.rs`): destructive names, paths, formulas and searches go into every function that takes text; nothing may crash, hang or touch a file outside. Text to look for has 1,000 characters at most, and a replacement may add 2 MB at most.
  - AI servers: make every client with `ai_client::client` (no redirects, HTTP/1 only), and read every answer with `ai_client::read_text` (4 MB at most, test `an_endless_answer_is_cut_off`; a chat stops there too). What a server says in an error goes through `hide`, or the key could end up in a saved session (`an_error_never_holds_the_key`); a key goes over plain `http` only to this computer or the home network. Servers there are reached without the system's proxy (`a_proxy_gets_nothing_that_stays_at_home`). A saved key belongs to the server it was saved for (`a_saved_key_goes_to_its_own_server_only`), and a pasted one is sent by itself only when its beginning names one provider.
  - A skill or rule that is a link to something other than Markdown isn't read, since its text goes to the AI.
- A `.3mf` isn't sliced: it can bring settings along that name a program. The key beside each add-on is readable only by the user (`write_private`).
- Not held back: a program that already runs as the user can read `link.key` and the user's files. Files the user runs aren't sandboxed.
- Outside mode is default — controls no windows, captures no screens.
- Window arranging/mirroring: opt-in per tool with visible indicator.
- Bridge-hub binds to `127.0.0.1` only (localhost, not public).
- `.env` files are gitignored. Taricha reads no settings from files like that; `BRIDGE_HUB_PORT` is the only variable, for tests.

## Subagent workflow
For each task: 1 supervisor subagent + 2-3 worker subagents. Workers write/review/test/debug; supervisor discusses fixes, re-tests, and runs a security pass before declaring done.

## To build (WSL Ubuntu 22.04 with network)
```bash
cd Taricha/Backend

# Install Rust + Tauri CLI (if not already done)
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
source $HOME/.cargo/env
cargo install tauri-cli

# For apps shown inside Taricha: Rust's Windows target, and a Windows linker
# library. Without them the rest still builds, with a warning.
rustup target add x86_64-pc-windows-gnu
sudo apt install mingw-w64   # or rust-mingw from static.rust-lang.org, its .a and .o files in lib/rustlib/x86_64-pc-windows-gnu/lib/self-contained

# Build, test, run
cargo check
cargo test
node apps/desktop/tests/run.mjs   # the page; start it where Node and a browser are, here on the Windows side
cargo tauri dev   # opens desktop window (Tauri app — no URL, not FastAPI)
```

### The Windows installer
`bash Backend/installer.sh` (from WSL) makes `Taricha_<version>_x64-setup.exe` in the target folder, under `x86_64-pc-windows-gnu/release/bundle/nsis`.
- It needs MinGW-w64 (with `windres`) and NSIS: `sudo apt install mingw-w64 nsis`, or the same packages unpacked into `~/taricha-win` with the programs in `~/taricha-win/bin`, which the script puts on PATH. Ubuntu 22.04 has NSIS 3.08, which lacks `Include/Win/RestartManager.nsh`; Tauri's script wants it, so `src-tauri/RestartManager.nsh` stands in for it: copy it there.
- Its look is `src-tauri/installer/setup.nsh` (`installerHooks` in tauri.conf.json): its own first page, filling page and last page instead of Tauri's; the design is `docs/design/installer.html`, number 1. The pictures beside it are made from `ui/logo.svg` in five sizes (100 to 200%). The files are put in place first, then the orange rises at one speed for about 3 seconds and stands at 100% only when all is done. It closes an open Taricha itself. The uninstaller keeps the usual windows. `/P` installs without questions, with the same picture. In NSIS an apostrophe in a text inside `System::Call` crashes the setup: send such a text with WM_SETTEXT.
- It installs for the user alone, without administrator rights, into `%LOCALAPPDATA%/Taricha`. Installing over an older version closes Taricha first, and the apps inside go back to the desktop. It isn't signed: on another computer SmartScreen may warn.
- Don't start the setup from this project folder. The folder carries a Low integrity label on this computer, a program started from it gets that too, and the setup then fails with "Can't write". Copy it to Downloads.
- Only one Taricha at a time: the installed one and `cargo tauri dev` both want port 8765. A second start of the installed one brings the first to the front.
- What differs on Windows itself: the page is drawn by WebView2, the shell is PowerShell, keys go to the Windows credential store, and its data is in `C:/Users/<name>/.taricha` (the one under WSL has its own). `links::find_program` takes only `.exe` files there and looks in `WindowsApps` last, because the `python3` in it only offers the Store. A terminal's output stays open there after the shell ended, so `terminal.rs` looks for the end itself.
- At 125 or 150% a sheet doesn't start on a whole pixel of the screen, but a window does: `placeOf` in views.js moves the picture (`--snap-x` and so on) to where the window is, or it jumps each time the mouse goes on or off the app.

### Linux and macOS
- `installer.sh linux` makes a `.deb` and an `.rpm` (tried: unpacked and started under WSL, not on a real Linux desktop). `installer.sh mac` makes a `.dmg` for both kinds of chip and runs on a Mac only. No AppImage: it hands its own libraries to every app Taricha starts, and those then break.
- `.github/workflows/installers.yml` makes all three on GitHub, started by hand or by a tag `v*`; on macOS it runs the tests after that. It asks for an Intel Mac, because GitHub had none with an Apple chip free. `release.yml` puts what it made into a release, by hand, and never replaces a file.
- On a Mac Taricha was built and its tests passed, on GitHub (Intel, macOS 15). Nobody has opened the window there yet. The compiler can also check it from Linux: `cargo clippy --target aarch64-apple-darwin --workspace --all-targets`, with `CC_aarch64_apple_darwin` and `AR_aarch64_apple_darwin` set to a script that only makes the empty file behind `-o` (and the `.a`). Do that after a change to anything with `cfg` in it.
- An app started from the Dock doesn't get the PATH of the terminal: `links::widen_path`, first thing in `main`, adds Homebrew and others. The `python3` and `git` of a Mac without developer tools only offer to install them, so they count as not there (`only_an_offer`).
- Deleting on a Mac goes through `NSFileManager`. The terminal starts a login shell there, as Apple's does. Cmd does the same as Ctrl.
- Flatpak apps keep their settings in `~/.var/app/<id>` (`linux_dirs` in addons.rs).
- The `.dmg` is signed "ad hoc", without an Apple account: macOS blocks the first start until the user allows it, and may ask for the keychain again after an update.
- Apps inside don't work there: macOS lets no program put another's window into its own, and Wayland doesn't either.

## Environment note
`cargo` cannot reach `crates.io` in sandboxed environments without network. If `cargo build` fails to download dependencies, run on a machine with network access. All code is written correctly by inspection.
