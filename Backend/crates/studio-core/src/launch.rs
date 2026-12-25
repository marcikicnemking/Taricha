//! Opens a bridge's app when the user clicks Open. For apps with a live link it
//! first puts Taricha's add-on in place and turns it on, so nothing has to
//! be set up in the app. Only the fixed programs named here are started, never
//! through a shell, and no AI or bridge message reaches this.

use crate::{addons, discover, files, found, links};
use anyhow::{Context, Result};
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::process::Stdio;

#[derive(Debug, Serialize)]
pub struct Opened {
    /// What to do if a live app doesn't link after a while.
    pub help: Option<String>,
}

/// The app's window program, without .exe, best first. Empty: nothing to open
/// (command-line solvers and libraries).
fn programs(tool: &str) -> &'static [&'static str] {
    match tool {
        "blender" => &["blender-launcher", "blender"],
        "freecad" => &["freecad"],
        // The PCB editor is the part of KiCad that loads add-ons.
        "kicad" => &["pcbnew", "kicad"],
        "vscode" => &["code", "codium"],
        "qgis" => &["qgis-bin", "qgis-ltr-bin", "qgis"],
        "krita" => &["krita"],
        "inkscape" => &["inkscape"],
        "godot" => &["godot", "godot4"],
        "kdenlive-otio" => &["kdenlive"],
        "scribus" => &["scribus"],
        "ardour" => &["ardour", "ardour8", "ardour7"],
        "seamly2d" => &["seamly2d"],
        "dwsim" => &["dwsim"],
        "openmodelica" => &["omedit"],
        "natron" => &["natron"],
        "lmms" => &["lmms"],
        "o3de" => &["o3de"],
        "solidworks" => &["sldworks"],
        "fusion360" => &["fusionlauncher", "fusion360"],
        "autocad" => &["acad"],
        "altium" => &["x2", "dxp"],
        "matlab" => &["matlab"],
        "resolve" => &["resolve"],
        "illustrator" => &["illustrator"],
        "maya" => &["maya"],
        "revit" => &["revit"],
        "gimp" => &["gimp", "gimp-3", "gimp-3.0", "gimp-2.10"],
        "librecad" => &["librecad"],
        "qcad" => &["qcad"],
        "solvespace" => &["solvespace"],
        "openscad" => &["openscad"],
        "librepcb" => &["librepcb"],
        "horizon-eda" => &["horizon-eda"],
        "shotcut" => &["shotcut"],
        "audacity" => &["audacity"],
        "musescore" => &["musescore4", "musescore3", "mscore4", "musescore", "mscore"],
        "valentina" => &["valentina"],
        "avogadro" => &["avogadro2", "avogadro"],
        "qucs-s" => &["qucs-s"],
        "octave" => &["octave-gui", "octave"],
        "scilab" => &["wscilex", "scilab"],
        "prusaslicer" => &["prusa-slicer", "prusaslicer"],
        "cura" => &["ultimaker-cura", "cura"],
        "chrome" => &["chrome", "google-chrome", "google-chrome-stable"],
        "edge" => &["msedge", "microsoft-edge"],
        "firefox" => &["firefox"],
        "brave" => &["brave", "brave-browser"],
        _ => &[],
    }
}

/// The browsers, in the order Taricha picks one for a web app. They are no
/// bridges of their own: Figma and Penpot open in them.
const BROWSERS: &[&str] = &["chrome", "edge", "brave", "firefox"];

/// The programs whose windows belong to a tool, and what the title must hold:
/// a web app is a browser window with its name in the title.
pub(crate) fn windows_of(tool: &str) -> (&'static [&'static str], &'static str) {
    match tool {
        "figma" | "figma-file" => (&["figma", "chrome", "msedge", "brave", "firefox"], "figma"),
        "penpot" => (&["chrome", "msedge", "brave", "firefox"], "penpot"),
        _ => (programs(tool), ""),
    }
}

/// Open a web app in a browser window of its own, without tabs where the
/// browser can do that. False when no known browser was found.
fn open_web(address: &str) -> Result<bool> {
    for browser in BROWSERS {
        if let Some((program, mut args)) = find(browser) {
            if cfg!(target_os = "macos") {
                args.push("--args".into());
            }
            match *browser {
                "firefox" => args.extend(["-new-window".to_string(), address.to_string()]),
                _ => args.push(format!("--app={address}")),
            }
            start(&program, &args)?;
            return Ok(true);
        }
    }
    Ok(false)
}

/// True when the tool has a window (or a web page) Taricha can open.
pub fn can_open(tool: &str) -> bool {
    !programs(tool).is_empty() || found::web_address(tool).is_some()
}

/// Blocking: open the app, or the web version when only that exists. VS Code
/// also gets the file of a connection to show, and Blender the spot in the
/// workspace to start in: it can't be moved while it loads. `another`: one
/// more window, also when the app is open already.
pub fn open(tool: &str, name: &str, show: Option<&Path>, spot: Option<[i32; 4]>, another: bool) -> Result<Opened> {
    let Some((program, mut args)) = find(tool) else {
        let web = found::web_address(tool).with_context(|| format!("Taricha couldn't find {name}'s program to start. Open {name} yourself."))?;
        if !open_web(web)? {
            files::hand_to_system(web)?;
        }
        return Ok(Opened { help: None });
    };
    let mut help = None;
    if links::link_of(tool) == links::Link::Live {
        // An app that never ran has no settings folder yet: start it anyway.
        help = Some(match addons::install(tool) {
            Ok(()) => format!("{name} hasn't linked yet. If it was already open, close it and click Open again."),
            Err(e) => format!("{name} is open but couldn't get the add-on: {e:#}"),
        });
        let extra = addons::start_args(tool, program.extension().is_some_and(|x| x == "exe") && cfg!(unix));
        if !extra.is_empty() && cfg!(target_os = "macos") {
            args.push("--args".into());
        }
        args.extend(extra);
    }
    if let (Some(spot), "blender") = (spot, tool) {
        args.push("--window-geometry".into());
        args.extend(spot.map(|n| n.to_string()));
    }
    if let (Some(file), "vscode") = (show, tool) {
        let windows = program.extension().is_some_and(|x| x == "exe") && cfg!(unix);
        args.push(if windows { files::windows_path(file) } else { file.to_string_lossy().to_string() });
    }
    if another {
        if cfg!(target_os = "macos") {
            args.insert(0, "-n".into()); // of `open`: start it once more
        } else {
            // These go to the window that is there unless they are told not to.
            args.extend(match tool {
                "vscode" => Some("--new-window".to_string()),
                "gimp" => Some("--new-instance".to_string()),
                _ => None,
            });
        }
    }
    start(&program, &args)?;
    Ok(Opened { help })
}

/// The tool's .exe as Windows writes its path, to read its icon.
pub(crate) fn windows_program(tool: &str) -> Option<String> {
    let (program, _) = find(tool)?;
    let exe = program.extension().is_some_and(|x| x.eq_ignore_ascii_case("exe"));
    exe.then(|| if cfg!(windows) { program.to_string_lossy().to_string() } else { files::windows_path(&program) })
}

/// The program to start and the arguments it needs before the app's own.
fn find(tool: &str) -> Option<(PathBuf, Vec<String>)> {
    let names = programs(tool);
    if names.is_empty() {
        return None;
    }
    let folder = found::scan_apps(tool);
    if cfg!(target_os = "macos") {
        let app = folder?;
        return Some(("open".into(), vec!["-a".into(), app.to_string_lossy().to_string()]));
    }
    let inside = || folder.as_deref().filter(|d| d.is_dir()).and_then(|d| files::search(d, names));
    // Under WSL `code` on PATH is VS Code's Linux helper, so the app's folder
    // comes first there. On Linux, snap and other launchers are on PATH.
    let on_path = || links::find_program(names);
    let hit = if cfg!(windows) || discover::in_wsl() { inside().or_else(on_path) } else { on_path().or_else(inside) };
    if let Some(p) = hit {
        return Some((p, vec![]));
    }
    let flatpak = folder?;
    let id = flatpak.file_name()?.to_string_lossy().to_string();
    let program = links::find_program(&["flatpak"]).filter(|_| flatpak.parent().is_some_and(|p| p.ends_with("flatpak/app")))?;
    Some((program, vec!["run".into(), id]))
}

/// Start a program and leave it running, also after Taricha closes.
pub(crate) fn start(program: &Path, args: &[String]) -> Result<()> {
    let mut cmd = crate::quiet(program); // Blender would open a console window too
    cmd.args(args).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    // Windows programs started from WSL can't run in a Linux folder.
    if let Some(dir) = program.parent().filter(|d| d.is_dir() && d.is_absolute()) {
        cmd.current_dir(dir);
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }
    let mut child = cmd.spawn().with_context(|| format!("couldn't start {}", program.display()))?;
    std::thread::spawn(move || child.wait()); // collect it when it ends
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_live_tool_opens_and_solvers_do_not() {
        for (id, _) in crate::KNOWN_TOOLS {
            if links::link_of(id) == links::Link::Live {
                assert!(can_open(id), "{id}");
            }
        }
        assert!(can_open("figma") && !can_open("numpy") && !can_open("calculix"));
        // Web apps need a browser Taricha can start.
        assert!(can_open("penpot") && BROWSERS.iter().all(|b| can_open(b)));
    }

    /// What would be started for each app on this computer. Starts nothing.
    #[test]
    #[ignore]
    fn show_programs() {
        for (id, _) in crate::KNOWN_TOOLS {
            let t = std::time::Instant::now();
            if let Some((p, args)) = find(id) {
                println!("{} ms {id}: {} {args:?} {:?}", t.elapsed().as_millis(), p.display(), addons::start_args(id, true));
            }
        }
    }

    /// How long Taricha itself takes before an app starts.
    #[test]
    #[ignore = "looks at the apps on this computer"]
    fn time_before_an_app_starts() {
        for tool in ["blender", "vscode", "chrome", "edge"] {
            let t = std::time::Instant::now();
            let found = find(tool).is_some();
            let first = t.elapsed();
            let t = std::time::Instant::now();
            find(tool);
            let again = t.elapsed();
            let t = std::time::Instant::now();
            if links::link_of(tool) == links::Link::Live {
                let _ = addons::install(tool);
            }
            println!("{tool}: found {found}, look {first:?}, look again {again:?}, add-on {:?}", t.elapsed());
        }
    }
}
