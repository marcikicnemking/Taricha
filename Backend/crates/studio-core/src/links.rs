//! How Taricha reaches each tool, and checks that a tool is really there.
//!
//! - Live: an add-on inside the running tool holds a link to the bridge hub.
//! - Program: a command-line solver the runner starts; on PATH
//!   or inside the folder the scan finds for the app.
//! - Library: a Python library (`found::library`) Python must be able to import.
//! - Files: the tool exports files (STEP, DXF, IFC, ...) Taricha reads.
//!   Paid tools stay here unless a licensed user asks for a live bridge.

use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Link {
    Live,
    Program(&'static [&'static str]),
    Library(&'static str),
    Files,
}

impl Link {
    pub fn name(self) -> &'static str {
        match self {
            Link::Live => "live",
            Link::Program(_) => "program",
            Link::Library(_) => "library",
            Link::Files => "files",
        }
    }
}

pub fn link_of(tool: &str) -> Link {
    match tool {
        "blender" | "freecad" | "kicad" | "vscode" | "qgis" | "krita" => Link::Live,
        "inkscape" => Link::Program(&["inkscape"]),
        "godot" => Link::Program(&["godot", "godot4"]),
        "ros2" => Link::Program(&["ros2"]),
        "openfoam" => Link::Program(&["foamRun", "simpleFoam", "icoFoam"]),
        "calculix" => Link::Program(&["ccx", "ccx_2.22", "ccx_2.21"]),
        "su2" => Link::Program(&["SU2_CFD"]),
        "ngspice" => Link::Program(&["ngspice"]),
        "dwsim" => Link::Program(&["dwsim", "DWSIM"]),
        "openmodelica" => Link::Program(&["omc"]),
        "lammps" => Link::Program(&["lmp", "lmp_serial", "lmp_mpi"]),
        "solvespace" => Link::Program(&["solvespace-cli", "solvespace"]),
        "openscad" => Link::Program(&["openscad"]),
        "librepcb" => Link::Program(&["librepcb-cli"]),
        "code-aster" => Link::Program(&["run_aster", "as_run"]),
        "opensees" => Link::Program(&["OpenSees", "opensees"]),
        "octave" => Link::Program(&["octave-cli", "octave"]),
        "scilab" => Link::Program(&["scilab-cli", "scilab"]),
        "prusaslicer" => Link::Program(&["prusa-slicer", "prusa-slicer-console", "PrusaSlicer"]),
        "python" => Link::Program(&["python3", "python"]),
        _ => crate::found::library(tool).map_or(Link::Files, Link::Library),
    }
}

/// The first of `names` found on PATH (also as name.exe, which under WSL
/// finds Windows programs on the shared PATH).
pub fn find_program(names: &[&str]) -> Option<PathBuf> {
    find_in(std::env::split_paths(&std::env::var_os("PATH")?).collect(), names)
}

/// First thing in `main`, before other threads: an app started from the Dock or
/// a menu doesn't get the PATH of the user's terminal, so Homebrew's programs
/// and others would not be found.
#[cfg(unix)]
pub fn widen_path() {
    let now: Vec<PathBuf> = std::env::var_os("PATH").map(|p| std::env::split_paths(&p).collect()).unwrap_or_default();
    let home = crate::home_dir().map(PathBuf::from).unwrap_or_default();
    let mac: &[&str] = &["/opt/homebrew/bin", "/usr/local/bin", "/opt/local/bin", "/Applications/Visual Studio Code.app/Contents/Resources/app/bin", "/Applications/VSCodium.app/Contents/Resources/app/bin"];
    let other: &[&str] = &["/usr/local/bin", "/snap/bin"];
    let new = (if cfg!(target_os = "macos") { mac } else { other }).iter().map(PathBuf::from).chain([".local/bin", ".cargo/bin"].map(|d| home.join(d)));
    let new = new.filter(|d| d.is_absolute() && d.is_dir() && !now.contains(d)).collect::<Vec<_>>();
    // On a Mac first: the python3 of the system is old, or not really there.
    let all = if cfg!(target_os = "macos") { [new, now].concat() } else { [now, new].concat() };
    if let Ok(path) = std::env::join_paths(all) {
        std::env::set_var("PATH", path);
    }
}

/// Without Apple's developer tools, the python3 and git of a Mac only open a
/// window that offers to install them. A scan must not do that.
pub(crate) fn only_an_offer(p: &std::path::Path) -> bool {
    cfg!(target_os = "macos")
        && ["/usr/bin/python3", "/usr/bin/git"].iter().any(|o| p == std::path::Path::new(o))
        && !["/Library/Developer/CommandLineTools", "/Applications/Xcode.app"].iter().any(|d| std::path::Path::new(d).is_dir())
}

fn find_in(dirs: Vec<PathBuf>, names: &[&str]) -> Option<PathBuf> {
    // Windows keeps a `python3` and a `python` in WindowsApps that only offer
    // the Store, before the real ones on PATH: that folder comes last.
    // An empty or relative place on PATH is wherever Taricha was started: not there.
    let (last, first): (Vec<_>, Vec<_>) = dirs.into_iter().filter(|d| d.is_absolute()).partition(|d| d.ends_with("WindowsApps"));
    for dirs in [first, last] {
        for name in names {
            for dir in &dirs {
                // Without .exe it is a script Windows can't start.
                let plain = (!cfg!(windows)).then(|| dir.join(name));
                let found = plain.into_iter().chain([dir.join(format!("{name}.exe"))]).find(|p| is_executable(p));
                if found.is_some() {
                    return found;
                }
            }
        }
    }
    None
}

pub(crate) fn is_executable(p: &std::path::Path) -> bool {
    let Ok(meta) = std::fs::metadata(p) else { return false };
    if !meta.is_file() || only_an_offer(p) {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if p.extension().map(|e| e.eq_ignore_ascii_case("exe")).unwrap_or(false) {
            return true;
        }
        meta.permissions().mode() & 0o111 != 0
    }
    #[cfg(not(unix))]
    {
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_kind_is_mapped() {
        assert_eq!(link_of("blender"), Link::Live);
        assert_eq!(link_of("calculix").name(), "program");
        assert_eq!(link_of("pypsa"), Link::Library("pypsa"));
        assert_eq!(link_of("solidworks"), Link::Files);
        assert_eq!(link_of("octave"), Link::Program(&["octave-cli", "octave"]));
        assert_eq!(link_of("jupyter").name(), "library");
        assert_eq!(link_of("scikit-learn"), Link::Library("sklearn"));
        assert_eq!(link_of("librecad"), Link::Files);
        assert_eq!(link_of("revit").name(), "files");
    }

    #[test]
    fn finds_a_program_on_path() {
        #[cfg(unix)]
        assert!(find_program(&["sh"]).is_some());
        assert!(find_program(&["surely-not-a-real-program-taricha"]).is_none());
    }

    /// An empty or relative place on PATH means whatever folder Taricha was
    /// started in: a program lying there isn't the user's.
    #[cfg(unix)]
    #[test]
    fn a_program_in_the_current_folder_is_not_taken() {
        let top = std::env::temp_dir().join(format!("taricha-here-{}", std::process::id()));
        std::fs::create_dir_all(&top).unwrap();
        std::fs::copy("/bin/true", top.join("git")).unwrap();
        let up: PathBuf = std::env::current_dir().unwrap().components().skip(1).map(|_| "..").collect();
        let from_here = up.join(top.strip_prefix("/").unwrap());
        assert!(from_here.join("git").is_file());
        assert_eq!(find_in(vec![top.clone()], &["git"]), Some(top.join("git")));
        assert_eq!(find_in(vec![from_here, PathBuf::new()], &["git"]), None);
        std::fs::remove_dir_all(top).unwrap();
    }

    #[test]
    fn the_python_of_the_store_comes_last() {
        let top = std::env::temp_dir().join(format!("taricha-path-{}", std::process::id()));
        let (store, real) = (top.join("WindowsApps"), top.join("bin"));
        for (dir, name) in [(&store, "python3.exe"), (&store, "winget.exe"), (&real, "python.exe")] {
            std::fs::create_dir_all(dir).unwrap();
            std::fs::write(dir.join(name), "").unwrap();
        }
        let dirs = || vec![store.clone(), real.clone()];
        assert_eq!(find_in(dirs(), &["python3", "python"]), Some(real.join("python.exe")));
        assert_eq!(find_in(dirs(), &["winget"]), Some(store.join("winget.exe")));
        std::fs::remove_dir_all(top).unwrap();
    }
}
