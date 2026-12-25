//! Which bridge apps are on this computer.
//!
//! Each tool has a fixed list of places to look: program names on PATH,
//! install folders (Windows Program Files and AppData, macOS Applications,
//! Linux /opt, /snap and Flatpak), and for Python libraries an import check.
//! Figma and Penpot run in a web browser, so they are always reachable.
//! Under WSL the Windows side is searched too. Nothing is run except one
//! Python call that looks up the fixed library names (it imports nothing).

use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::time::Duration;

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Found {
    /// Installed on this computer.
    Installed,
    /// Runs in a web browser; nothing to install.
    Web,
    /// Not found.
    Missing,
}

#[derive(Debug, Clone, Serialize)]
pub struct ToolFound {
    pub id: String,
    pub found: Found,
    /// Where it was found (a folder or program path), or the web address.
    pub at: Option<String>,
}

/// Where to look for one tool.
struct Look {
    /// Program names on PATH (also tried with .exe).
    programs: &'static [&'static str],
    /// Folders under Program Files, Program Files (x86), AppData\Local\Programs
    /// and AppData\Local. The last part is a name prefix: "Autodesk/Revit"
    /// matches "Autodesk/Revit 2026".
    windows: &'static [&'static str],
    /// Names of .app bundles in /Applications (prefix match).
    mac: &'static [&'static str],
    /// Folders under /opt, /snap names and Flatpak ids (prefix match).
    linux: &'static [&'static str],
    /// Python module, for libraries.
    python: Option<&'static str>,
    /// Address of the web version, when the tool runs in a browser.
    web: Option<&'static str>,
}

const NONE: &[&str] = &[];

fn look(id: &str) -> Look {
    let l = |programs, windows, mac, linux| Look { programs, windows, mac, linux, python: None, web: None };
    let library = |name| Look { python: Some(name), ..l(NONE, NONE, NONE, NONE) };
    match id {
        "blender" => l(&["blender"], &["Blender Foundation"], &["Blender"], &["blender", "org.blender.Blender"]),
        "freecad" => l(&["freecad", "FreeCAD", "freecadcmd"], &["FreeCAD"], &["FreeCAD"], &["freecad", "org.freecad.FreeCAD"]),
        "kicad" => l(&["kicad"], &["KiCad"], &["KiCad"], &["kicad", "org.kicad.KiCad"]),
        "vscode" => l(&["code", "codium"], &["Microsoft VS Code", "VSCodium"], &["Visual Studio Code", "VSCodium"], &["code", "com.visualstudio.code", "com.vscodium.codium"]),
        "figma" | "figma-file" => Look { web: Some("https://www.figma.com"), ..l(NONE, &["Figma"], &["Figma"], NONE) },
        "penpot" => Look { web: Some("https://design.penpot.app"), ..l(NONE, NONE, NONE, NONE) },
        "inkscape" => l(&["inkscape"], &["Inkscape"], &["Inkscape"], &["inkscape", "org.inkscape.Inkscape"]),
        "godot" => l(&["godot", "godot4", "Godot"], &["Godot"], &["Godot"], &["godot", "org.godotengine.Godot"]),
        "kdenlive-otio" => l(&["kdenlive"], &["kdenlive"], &["Kdenlive", "kdenlive"], &["kdenlive", "org.kde.kdenlive"]),
        "ros2" => l(&["ros2"], &["ros2", "ROS"], NONE, &["ros"]),
        "openfoam" => l(&["foamRun", "simpleFoam", "icoFoam", "openfoam"], &["OpenFOAM", "ESI-OpenCFD"], NONE, &["openfoam", "OpenFOAM"]),
        "calculix" => l(&["ccx", "ccx_2.22", "ccx_2.21"], &["CalculiX", "bConverged"], NONE, &["calculix"]),
        "su2" => l(&["SU2_CFD"], &["SU2"], NONE, &["su2"]),
        "ngspice" => l(&["ngspice"], &["ngspice", "Spice64"], NONE, &["ngspice"]),
        "qgis" => l(&["qgis"], &["QGIS"], &["QGIS"], &["qgis", "org.qgis.qgis"]),
        "krita" => l(&["krita"], &["Krita"], &["krita", "Krita"], &["krita", "org.kde.krita"]),
        "scribus" => l(&["scribus"], &["Scribus"], &["Scribus"], &["scribus", "net.scribus.Scribus"]),
        "ardour" => l(&["ardour", "ardour8", "ardour7"], &["Ardour"], &["Ardour"], &["ardour", "Ardour"]),
        "seamly2d" => l(&["seamly2d"], &["Seamly2D", "Seamly"], &["Seamly2D", "seamly2d"], &["seamly2d", "net.seamly.seamly2d"]),
        "dwsim" => l(&["dwsim", "DWSIM"], &["DWSIM"], &["DWSIM"], &["dwsim", "DWSIM"]),
        "pypsa" => library("pypsa"),
        "openmc" => Look { python: Some("openmc"), ..l(&["openmc"], NONE, NONE, NONE) },
        "openmodelica" => l(&["omc", "OMEdit"], &["OpenModelica"], &["OpenModelica"], &["openmodelica"]),
        "lammps" => l(&["lmp", "lmp_serial", "lmp_mpi"], &["LAMMPS"], NONE, &["lammps"]),
        "natron" => l(&["natron", "Natron"], &["Natron", "INRIA/Natron"], &["Natron"], &["Natron", "fr.natron.Natron"]),
        "lmms" => l(&["lmms"], &["LMMS"], &["LMMS", "lmms"], &["lmms", "io.lmms.LMMS"]),
        "o3de" => l(&["o3de"], &["O3DE"], NONE, &["O3DE", "o3de"]),
        // Bevy is a Rust library: it is usable wherever cargo is.
        "bevy" => l(&["cargo"], NONE, NONE, NONE),
        "solidworks" => l(NONE, &["SOLIDWORKS Corp", "SolidWorks Corp", "Dassault Systemes/SOLIDWORKS"], NONE, NONE),
        "fusion360" => l(NONE, &["Autodesk/webdeploy"], &["Autodesk Fusion"], NONE),
        "autocad" => l(NONE, &["Autodesk/AutoCAD"], &["AutoCAD"], NONE),
        "altium" => l(NONE, &["Altium"], NONE, NONE),
        "matlab" => l(&["matlab"], &["MATLAB"], &["MATLAB"], &["MATLAB", "matlab"]),
        "resolve" => l(&["resolve"], &["Blackmagic Design/DaVinci Resolve"], &["DaVinci Resolve"], &["resolve"]),
        "clo3d" => l(NONE, &["CLO"], &["CLO"], NONE),
        "illustrator" => l(NONE, &["Adobe/Adobe Illustrator"], &["Adobe Illustrator"], NONE),
        "maya" => l(&["maya"], &["Autodesk/Maya"], &["Autodesk/maya"], &["autodesk/maya"]),
        "revit" => l(NONE, &["Autodesk/Revit"], NONE, NONE),
        "gimp" => l(&["gimp", "gimp-3.0", "gimp-2.10"], &["GIMP"], &["GIMP"], &["gimp", "org.gimp.GIMP"]),
        "librecad" => l(&["librecad"], &["LibreCAD"], &["LibreCAD"], &["librecad", "org.librecad.librecad"]),
        "qcad" => l(&["qcad"], &["QCAD"], &["QCAD"], &["qcad", "org.qcad.QCAD"]),
        "solvespace" => l(&["solvespace", "solvespace-cli"], &["SolveSpace"], &["SolveSpace"], &["solvespace", "com.solvespace.SolveSpace"]),
        "openscad" => l(&["openscad"], &["OpenSCAD"], &["OpenSCAD"], &["openscad", "org.openscad.OpenSCAD"]),
        "librepcb" => l(&["librepcb", "librepcb-cli"], &["LibrePCB"], &["LibrePCB"], &["librepcb", "org.librepcb.LibrePCB"]),
        "horizon-eda" => l(&["horizon-eda"], &["Horizon EDA", "horizon"], NONE, &["horizon-eda", "org.horizon_eda.HorizonEDA"]),
        "shotcut" => l(&["shotcut"], &["Shotcut"], &["Shotcut"], &["shotcut", "org.shotcut.Shotcut"]),
        "audacity" => l(&["audacity"], &["Audacity"], &["Audacity"], &["audacity", "org.audacityteam.Audacity"]),
        "musescore" => l(&["mscore", "musescore", "mscore4", "musescore4"], &["MuseScore"], &["MuseScore"], &["musescore", "org.musescore.MuseScore"]),
        "valentina" => l(&["valentina"], &["Valentina"], &["Valentina"], &["valentina"]),
        "avogadro" => l(&["avogadro2", "avogadro"], &["Avogadro"], &["Avogadro"], &["avogadro", "org.openchemistry.Avogadro2"]),
        "code-aster" => l(&["run_aster", "as_run", "salome_meca"], &["SALOME-Meca", "salome_meca", "code_aster"], NONE, &["salome_meca", "code_aster", "aster"]),
        "opensees" => l(&["OpenSees", "opensees"], &["OpenSees"], &["OpenSees"], &["OpenSees"]),
        "qucs-s" => l(&["qucs-s"], &["Qucs-S", "qucs"], &["qucs-s", "Qucs-S"], &["qucs-s", "io.github.ra3xdh.qucs_s"]),
        "octave" => l(&["octave", "octave-cli"], &["GNU Octave"], &["Octave"], &["octave", "org.octave.Octave"]),
        "scilab" => l(&["scilab", "scilab-cli"], &["scilab"], &["scilab"], &["scilab", "org.scilab.Scilab"]),
        "prusaslicer" => l(&["prusa-slicer", "prusa-slicer-console", "PrusaSlicer"], &["Prusa3D"], &["PrusaSlicer", "Original Prusa Drivers"], &["PrusaSlicer", "com.prusa3d.PrusaSlicer"]),
        "cura" => l(&["CuraEngine", "cura"], &["UltiMaker Cura", "Ultimaker Cura"], &["UltiMaker Cura", "Ultimaker Cura"], &["cura", "com.ultimaker.cura"]),
        "chrome" => l(&["google-chrome", "google-chrome-stable"], &["Google/Chrome"], &["Google Chrome"], &["google/chrome", "com.google.Chrome"]),
        "edge" => l(&["microsoft-edge"], &["Microsoft/Edge"], &["Microsoft Edge"], &["microsoft/msedge", "com.microsoft.Edge"]),
        "firefox" => l(&["firefox"], &["Mozilla Firefox"], &["Firefox"], &["firefox", "org.mozilla.firefox"]),
        "brave" => l(&["brave", "brave-browser"], &["BraveSoftware/Brave-Browser"], &["Brave Browser"], &["brave.com", "com.brave.Browser"]),
        "cantera" => library("cantera"),
        "sam" => Look { python: Some("PySAM"), ..l(NONE, &["SAM"], &["SAM"], NONE) },
        "python" => l(&["python3", "python"], &["Python/Python3"], NONE, NONE),
        // Python runs it: on Windows pip puts jupyter.exe where nothing finds it.
        "jupyter" => Look { python: Some("nbconvert"), ..l(NONE, NONE, NONE, NONE) },
        "numpy" => library("numpy"),
        "scipy" => library("scipy"),
        "pandas" => library("pandas"),
        "matplotlib" => library("matplotlib"),
        "sympy" => library("sympy"),
        "scikit-learn" => library("sklearn"),
        "pytorch" => library("torch"),
        "opencv" => library("cv2"),
        "networkx" => library("networkx"),
        "cadquery" => library("cadquery"),
        "ifcopenshell" => library("ifcopenshell"),
        "pytest" => library("pytest"),
        _ => l(NONE, NONE, NONE, NONE),
    }
}

/// Names in a folder, read once: lowercased, and as they are.
#[derive(Default)]
struct Listings(HashMap<PathBuf, Vec<(String, OsString)>>);

fn names_in(dir: &Path) -> Vec<(String, OsString)> {
    std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| (e.file_name().to_string_lossy().to_lowercase(), e.file_name())).collect()
}

impl Listings {
    fn names(&mut self, dir: &Path) -> &[(String, OsString)] {
        self.0.entry(dir.to_path_buf()).or_insert_with(|| names_in(dir))
    }

    /// `dir/<a>/<b prefix>`: each part but the last matched exactly
    /// (ignoring case), the last as a prefix. Returns the matched path.
    fn find(&mut self, dir: &Path, rel: &str) -> Option<PathBuf> {
        let parts: Vec<String> = rel.split('/').map(str::to_lowercase).collect();
        let mut cur = dir.to_path_buf();
        for (i, want) in parts.iter().enumerate() {
            let last = i + 1 == parts.len();
            let (_, real) = self.names(&cur).iter().find(|(n, _)| if last { n.starts_with(want) } else { n == want })?;
            let real = real.clone();
            cur.push(real);
        }
        Some(cur)
    }
}

/// Folders to search on each system.
struct Roots {
    path_dirs: Vec<PathBuf>,
    windows: Vec<PathBuf>,
    mac: Vec<PathBuf>,
    linux: Vec<PathBuf>,
}

fn roots() -> Roots {
    let path_dirs = std::env::var_os("PATH").map(|p| std::env::split_paths(&p).filter(|d| d.is_absolute()).collect()).unwrap_or_default();
    let homes = crate::discover::homes();
    let (mut windows, mut mac, mut linux) = (Vec::new(), Vec::new(), Vec::new());
    if cfg!(windows) || crate::discover::in_wsl() {
        let drive = Path::new(if cfg!(windows) { "C:\\" } else { "/mnt/c" });
        windows = vec![drive.join("Program Files"), drive.join("Program Files (x86)")];
        for h in &homes {
            let local = h.join("AppData").join("Local");
            windows.extend([local.join("Programs"), local]);
        }
    }
    if cfg!(target_os = "macos") {
        mac = vec![PathBuf::from("/Applications")];
        mac.extend(homes.iter().map(|h| h.join("Applications")));
    }
    if cfg!(target_os = "linux") {
        linux = vec![PathBuf::from("/opt"), PathBuf::from("/snap"), PathBuf::from("/var/lib/flatpak/app")];
        linux.extend(homes.iter().map(|h| h.join(".local/share/flatpak/app")));
    }
    Roots { path_dirs, windows, mac, linux }
}

/// Look for every tool in `ids`. Slow parts (folder listings through WSL,
/// Python imports) run once per scan.
pub fn scan(ids: &[&str]) -> Vec<ToolFound> {
    // Every Python library asked for, checked in one Python run meanwhile.
    let modules: Vec<&'static str> = ids.iter().filter_map(|id| library(id)).chain(["json"]).collect();
    let python = std::thread::spawn(move || python_modules(&modules));
    let roots = roots();
    let dirs = [&roots.path_dirs, &roots.windows, &roots.mac, &roots.linux].into_iter().flatten().collect();
    let mut ls = Listings(crate::par_map(dirs, |d: &PathBuf| (d.clone(), names_in(d))).into_iter().collect());
    // Program names on PATH, from one listing per PATH folder.
    let mut on_path: HashMap<String, PathBuf> = HashMap::new();
    // WindowsApps last, as in `links::find_program`.
    let store = |d: &Path| d.ends_with("WindowsApps");
    let (last, first): (Vec<&PathBuf>, Vec<&PathBuf>) = roots.path_dirs.iter().partition(|d| store(d));
    for dir in first.into_iter().chain(last) {
        for (name, real) in ls.names(dir) {
            if crate::links::only_an_offer(&dir.join(real)) {
                continue;
            }
            on_path.entry(name.trim_end_matches(".exe").to_string()).or_insert_with(|| dir.join(real));
        }
    }
    let python_has = python.join().unwrap_or_default();
    ids.iter()
        .map(|id| {
            let lk = look(id);
            // The `python` there may be the one that only offers the Store: every real one has `json`.
            let real = |p: &PathBuf| *id != "python" || !p.parent().is_some_and(store) || python_has.contains("json");
            let program = lk.programs.iter().find_map(|p| on_path.get(&p.to_lowercase()).filter(|p| real(p)).cloned());
            let at = program
                .or_else(|| app_folder(&roots, &mut ls, &lk))
                .map(|p| p.to_string_lossy().to_string())
                .or_else(|| lk.python.filter(|m| python_has.contains(*m)).map(|m| format!("Python library {m}")));
            let found = match (&at, lk.web) {
                (Some(_), _) => Found::Installed,
                (None, Some(_)) => Found::Web,
                (None, None) => Found::Missing,
            };
            ToolFound { id: id.to_string(), found, at: at.or_else(|| lk.web.map(String::from)) }
        })
        .collect()
}

fn app_folder(roots: &Roots, ls: &mut Listings, lk: &Look) -> Option<PathBuf> {
    for (dirs, rels) in [(&roots.windows, lk.windows), (&roots.mac, lk.mac), (&roots.linux, lk.linux)] {
        for dir in dirs {
            for rel in rels {
                if let Some(p) = ls.find(dir, rel) {
                    return Some(p);
                }
            }
        }
    }
    None
}

/// The web version's address, for tools that have one.
pub(crate) fn web_address(tool: &str) -> Option<&'static str> {
    look(tool).web
}

/// The folder `tool` is installed in, for finding a program inside it.
pub(crate) fn scan_apps(tool: &str) -> Option<PathBuf> {
    app_folder(&roots(), &mut Listings::default(), &look(tool))
}

/// The Python module a tool is, for libraries.
pub(crate) fn library(tool: &str) -> Option<&'static str> {
    look(tool).python
}

/// Which of `modules` (fixed names from the table above, never user text)
/// Python can import. Uses `importlib.util.find_spec`, which finds a library
/// without loading it, so one quick run covers them all.
pub(crate) fn python_modules(modules: &[&str]) -> HashSet<String> {
    python_modules_from(Path::new("."), modules)
}

fn python_modules_from(folder: &Path, modules: &[&str]) -> HashSet<String> {
    // Not from the folder Taricha was started in: what lies there would run.
    const CHECK: &str = "import sys\nsys.path = [p for p in sys.path if p]\nimport importlib.util as u\nfor m in sys.argv[1:]:\n    try:\n        u.find_spec(m) and print(m)\n    except Exception:\n        pass";
    if modules.is_empty() {
        return HashSet::new();
    }
    let args: Vec<String> = ["-c", CHECK].iter().chain(modules).map(|a| a.to_string()).collect();
    crate::links::find_program(&["python3", "python"])
        .and_then(|python| runner::run(&python, &args, folder, Duration::from_secs(20), &AtomicBool::new(false)).ok())
        .filter(|r| r.success)
        .map(|r| r.stdout.lines().map(|l| l.trim().to_string()).collect())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn python_lookup_finds_only_real_modules() {
        let has = python_modules(&["json", "no_such_module_taricha"]);
        // No Python on this machine: nothing is reported, which is also right.
        if !has.is_empty() {
            assert!(has.contains("json"));
            assert!(!has.contains("no_such_module_taricha"));
        }
    }

    /// Taricha may be started in any folder, and Python runs what lies there
    /// under the name of a module it needs.
    #[test]
    fn python_lookup_runs_nothing_from_the_folder() {
        let dir = std::env::temp_dir().join(format!("taricha-planted-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for name in ["importlib", "types", "contextlib", "taricha_planted"] {
            std::fs::write(dir.join(format!("{name}.py")), "open('ran', 'w').close()\n").unwrap();
        }
        let has = python_modules_from(&dir, &["json", "taricha_planted"]);
        assert!(!dir.join("ran").exists(), "a planted module ran");
        assert!(!has.contains("taricha_planted"), "a module of the folder counts as a library");
        assert_eq!(has.contains("json"), !python_modules(&["json"]).is_empty());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn web_tools_are_always_reachable() {
        let r = scan(&["penpot"]);
        assert_eq!(r[0].found, Found::Web);
        assert_eq!(r[0].at.as_deref(), Some("https://design.penpot.app"));
    }

    #[test]
    fn finds_by_folder_prefix() {
        let dir = std::env::temp_dir().join(format!("taricha-found-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("Autodesk").join("Revit 2026")).unwrap();
        let mut ls = Listings::default();
        let hit = ls.find(&dir, "Autodesk/Revit").unwrap();
        assert!(hit.ends_with("Revit 2026"));
        assert!(ls.find(&dir, "autodesk/revit").unwrap().is_dir(), "the real spelling");
        assert!(ls.find(&dir, "Autodesk/Maya").is_none());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Prints what this computer has. Run with --ignored --nocapture.
    #[test]
    #[ignore]
    fn lists_this_computer() {
        let ids: Vec<&str> = crate::KNOWN_TOOLS.iter().map(|(id, _)| *id).collect();
        let t = std::time::Instant::now();
        for f in scan(&ids) {
            println!("{:14} {:?} {}", f.id, f.found, f.at.unwrap_or_default());
        }
        println!("took {:?}", t.elapsed());
    }
}
