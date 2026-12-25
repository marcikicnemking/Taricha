# Taricha

A free desktop studio that brings your engineering, design and media apps together.
Taricha runs on your own computer: there is no account and no server.

It is named after a newt that lives both in water and on land. Taricha does the same for your work:
it moves between your apps as if they were one place.

- **Bridges** to 74 apps, such as Blender, FreeCAD, KiCad, QGIS, Krita and VS Code.
- **Apps inside:** put the real windows side by side in one workspace (Windows).
- **Connections:** what you save or change in one app shows up in the other.
- **Formulas:** one sheet with units and 116 materials that every app can use.
- **Skill packs:** ready settings and formulas for 17 fields.
- **AI assistant:** with a free model on your computer, or your own key.
- **Files:** an explorer, an editor, a timeline and source control for app files too.

## Install
Get the file that ends in `-setup.exe` from the releases and open it. It installs for you alone and asks for no
administrator rights. The setup isn't signed yet, so Windows may warn about it. Taricha runs on
Windows 10 and 11.

- **Linux:** open the `.deb` (Ubuntu 22.04 or newer, Debian 12 or newer) or the `.rpm` (Fedora).
- **macOS 12 or newer:** open the `.dmg` and drag Taricha to Applications. It isn't signed by Apple, so the
  first time macOS blocks it: open System Settings, Privacy & Security, and click Open Anyway. The code is
  checked for macOS, but nobody has tried it on a real Mac yet. Please report what doesn't work.

On both, apps open in their own windows: showing them inside the workspace works on Windows only.

## Build
You need [Rust](https://rustup.rs) and what [Tauri](https://tauri.app/start/prerequisites/) asks for.

```bash
cargo install tauri-cli
cd Backend
cargo test
cargo tauri dev        # opens the app
bash installer.sh      # the Windows setup, made on Linux or WSL
bash installer.sh linux   # .deb and .rpm, made on Linux
bash installer.sh mac     # .dmg, made on a Mac
```

## What is where
| Folder | What it holds |
|---|---|
| `Backend/crates/` | the core in Rust, one crate for each job |
| `Backend/apps/desktop/` | the window: `ui/` is the page, `src-tauri/` the program around it |
| `Backend/bridges/` | the scripts that run inside other apps or read their files |
| `Backend/packs/`, `Backend/templates/` | skill packs and starter files |
| `docs/` | how to [add a bridge](docs/BRIDGES.md) or [a skill pack](docs/PACKS.md) |

How everything works in detail is in [AGENTS.md](AGENTS.md), and how Taricha protects you in
[SECURITY.md](SECURITY.md). What stays on your computer and what is sent is in [PRIVACY.md](PRIVACY.md). Want to help?
Read [CONTRIBUTING.md](CONTRIBUTING.md) first. Work goes on branch `b`; `main` is a clean copy of the app.

## Licence
Taricha is under the [MIT License](LICENSE). Scripts in `Backend/bridges/` that run inside another app
use a licence that fits that app. Each one names it at the top, and the texts are in [`LICENSES/`](LICENSES).
The program brings these scripts along and puts them into the apps; they stay separate works under their own
licence. Skill packs and templates are yours to use in any way.
The installer also brings the licences of the open libraries inside it.

Blender, FreeCAD, KiCad, Figma, SolidWorks, Fusion 360, AutoCAD, Revit, Maya, MATLAB, Illustrator and
all other names of apps are trademarks of their owners. Taricha isn't made, approved or sponsored by them.
It contains none of their code, and paid apps need your own licence.

Formulas, material values and answers of the AI are first estimates, without a warranty. Have a
qualified person check anything that people's safety depends on.
