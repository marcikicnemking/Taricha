<div align="center">

<img src="Backend/apps/desktop/ui/logo.svg" width="120" alt="">

# Taricha

**Save in one app, and the other one updates.**

Taricha is a free desktop studio that brings your engineering, design and media apps together.

It runs on your own computer: no account, no server, nothing to pay.

<a href="https://github.com/marcikicnemking/Taricha/releases/latest/download/Taricha-Setup.exe"><img src="docs/images/download.svg" width="220" alt="Download for Windows"></a>

<a href="https://github.com/marcikicnemking/Taricha/releases/latest/download/Taricha-mac.dmg"><img src="docs/images/download-mac.svg" width="220" alt="Download for macOS"></a>

Windows 10 and 11 · macOS 12 or newer · [all versions](https://github.com/marcikicnemking/Taricha/releases)

Windows may warn you, because the app isn't signed yet: click **More info**, then **Run anyway**.

[What it does](#what-it-does) · [How it works](#how-it-works) · [Apps](#apps-it-connects) · [Install](#install) · [First steps](#first-steps) · [Help](#help) · [License](#license)

<img src="docs/images/taricha.jpg" width="900" alt="Taricha: the list of bridges on the left, the workspace with a terminal in the middle, the AI assistant on the right">

</div>

## What it does
| | |
|---|---|
| **Bridges** | Links 74 apps and tools, such as Blender, FreeCAD and KiCad: [the whole list](#apps-it-connects) |
| **Apps inside** | Puts the real windows side by side in one workspace (Windows) |
| **Connections** | What you save or change in one app shows up in the other |
| **Formulas** | One sheet with units and 116 materials that every app can use |
| **Skill packs** | Ready settings and formulas for 17 fields |
| **AI assistant** | With a free model on your computer, or your own key. It changes nothing without your click |
| **Files** | An explorer, an editor, a timeline and source control, for app files too |

It is named after a newt that lives both in water and on land. Taricha does the same for your work:
it moves between your apps as if they were one place.

## How it works
Say you draw a box in OpenSCAD and need it in Blender. Without Taricha you export it, delete the old box in Blender and
import the new one, after every change. With Taricha you connect the two once and click **Start**. From then on you
only save: Taricha runs OpenSCAD, and Blender shows the new box. For a small model that takes about a second.

What goes from one app to the other depends on the two apps:

| You have | What happens |
|---|---|
| **A script** | A Python file runs inside Blender, FreeCAD, KiCad, QGIS or Krita each time you save it. With a typo in it, the last version that worked stays |
| **A file** | The other app reads it again after each save: STL, STEP, SVG, GeoJSON and more. If it has to be converted first, Taricha runs the program for that |
| **Parts in Blender or FreeCAD** | They show up in the other one while you work, as a copy made of triangles (a mesh) |
| **Exact shapes from FreeCAD** | For SolidWorks and Fusion 360, Taricha keeps a STEP file beside your FreeCAD document, where a round hole is still a round hole. You load it again there after a change |
| **Numbers** | Write `width = 60 mm` in the formula sheet once and send it to your apps. In Blender, FreeCAD and QGIS you can change it there too, and it comes back |

**Good to know:**
- A part belongs to the app you made it in. Change it there: the copy in the other app is replaced at the next change.
- Changed the shape of a FreeCAD part in Blender after all? If the part has sizes with names, Taricha can find the one that
  gives your shape: "This looks like width = 70 mm. Change it in FreeCAD?"
- A connection runs only after you click **Start**, each time you open Taricha.
- Connections work on your own computer, without the internet.

## Apps it connects
| | |
|---|---|
| **3D, CAD and architecture** | **Blender**, **FreeCAD**, OpenSCAD, SolveSpace, LibreCAD, QCAD, PrusaSlicer, UltiMaker Cura, SolidWorks\*, Fusion 360\*, AutoCAD\*, Revit\*, Maya\* |
| **Electronics** | **KiCad**, LibrePCB, Horizon EDA, ngspice, Qucs-S, Altium\* |
| **Maps** | **QGIS** |
| **Simulation and calculation** | OpenFOAM, SU2, CalculiX, code_aster, OpenSees, OpenModelica, ROS 2, GNU Octave, Scilab, MATLAB\* |
| **Chemistry and energy** | LAMMPS, Avogadro, Cantera, DWSIM, OpenMC, PyPSA, NREL SAM |
| **Drawing, design and print** | **Krita**, GIMP, Inkscape, Scribus, Penpot, Figma, Illustrator\* |
| **Video and sound** | Kdenlive, Shotcut, Natron, DaVinci Resolve\*, Ardour, Audacity, LMMS, MuseScore |
| **Games** | Godot, O3DE, Bevy |
| **Fashion** | Seamly2D, Valentina, CLO 3D\* |
| **Coding** | **VS Code**, Python, Jupyter, NumPy, SciPy, pandas, Matplotlib, SymPy, scikit-learn, PyTorch, OpenCV, NetworkX, CadQuery, IfcOpenShell, pytest |

- **In bold:** a live link, through an add-on that Taricha puts into the app.
- **The others:** through their files, or by running the program or Python library on your computer.
- **With a \*:** paid apps, through files only.

## Install
```bash
# macOS & Linux
curl -fsSL https://raw.githubusercontent.com/marcikicnemking/Taricha/main/install.sh | bash
```

**Windows:** Open PowerShell (not Git Bash) and run:

```powershell
irm https://raw.githubusercontent.com/marcikicnemking/Taricha/main/install.ps1 | iex
```

Taricha is then in your apps. Run the same line again to update. On Windows you can also click the orange button at the
top and open the file.

**If Windows says "Windows protected your PC":** it does that because the app isn't signed yet.

1. Click **More info**.
2. Click **Run anyway**, which appears then. The installer opens.

**On a Mac** the white button gives you a disk image: open it and drag Taricha to Applications. macOS blocks the first
start for the same reason. Allow it in **System Settings**, **Privacy & Security**, with **Open Anyway**.

## First steps
1. Open **Bridges** on the left. Taricha lists the apps it found on your computer.
2. Click **Connect** on an app, then **Open**.
3. Choose **Inside** to have its window in the workspace.
4. To link two apps, choose **New connection** in the Connections menu, then click **Start**.
5. For the AI assistant, click **Edit** on the right and pick a model on your computer, or paste your own key.

Press F1 in the app for the guide.

## Help
- **How something works:** press F1 in the app.
- **Something is broken, or you have an idea:** [open an issue](https://github.com/marcikicnemking/Taricha/issues/new/choose).
- **You found a security hole:** don't open an issue. [SECURITY.md](SECURITY.md) says how to report it.

## What is where
| Folder | What it holds |
|---|---|
| `Backend/crates/` | the core in Rust, one crate for each job |
| `Backend/apps/desktop/` | the window: `ui/` is the page, `src-tauri/` the program around it |
| `Backend/bridges/` | the scripts that run inside other apps or read their files |
| `Backend/packs/`, `Backend/templates/` | skill packs and starter files |
| `docs/` | how to [add a bridge](docs/BRIDGES.md) or [a skill pack](docs/PACKS.md) |

How everything works in detail is in [AGENTS.md](AGENTS.md), and how Taricha protects you in
[SECURITY.md](SECURITY.md). What stays on your computer and what is sent is in [PRIVACY.md](PRIVACY.md).

## Contributing
Bug reports, ideas and pull requests are welcome. Read [CONTRIBUTING.md](CONTRIBUTING.md) first. Taricha is made by
[Nemanja Marcikic](https://github.com/marcikicnemking), with Claude as co-author.

## License
Taricha is under the [MIT License](LICENSE). Scripts in `Backend/bridges/` that run inside another app
use a license that fits that app. Each one names it at the top, and the texts are in [`LICENSES/`](LICENSES).
The program brings these scripts along and puts them into the apps; they stay separate works under their own
license. Skill packs and templates are yours to use in any way.
The installer also brings the licenses of the open libraries inside it.

Blender, FreeCAD, KiCad, Figma, SolidWorks, Fusion 360, AutoCAD, Revit, Maya, MATLAB, Illustrator and
all other names of apps are trademarks of their owners. Taricha isn't made, approved or sponsored by them.
It contains none of their code, and paid apps need your own license.

Formulas, material values and answers of the AI are first estimates, without a warranty. Have a
qualified person check anything that people's safety depends on.
