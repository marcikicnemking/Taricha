//! Work with one file the user picked in the Explorer: say what is in it, run
//! it in a command-line tool, or open it in its own app.
//!
//! Nothing here runs by itself. A run needs the user's click, uses one of the
//! fixed command lines in `RUNS` (argument list, no shell) and never
//! overwrites a file Taricha chose the name of.

use crate::connect::lock;
use crate::{found, links};
use anyhow::{Context, Result};
use serde::Serialize;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime};

/// Long enough for a real simulation; Stop ends it sooner.
const RUN_LIMIT: Duration = Duration::from_secs(4 * 3600);

/// One part of a command line.
enum A {
    /// Fixed text.
    T(&'static str),
    /// The picked file, as a full path.
    File,
    /// The file name without folder and extension.
    Stem,
    /// The folder the file is in.
    Folder,
    /// The folder above the file's folder (an OpenFOAM case).
    Case,
    /// A new file next to it with this extension.
    Out(&'static str),
}
use A::*;

struct Run {
    tool: &'static str,
    /// Button text.
    verb: &'static str,
    /// Endings of the path, lowercase.
    ends: &'static [&'static str],
    programs: &'static [&'static str],
    args: &'static [A],
}

/// The tool of a run Taricha does itself.
const STUDIO: &str = "studio";
const PYTHON: &[&str] = &["python3", "python"];

/// Blender reads one file and writes the other. STL, OBJ and PLY name no unit:
/// millimetres, as nearly all of them are.
const CONVERT: &str = r#"
import sys, bpy
source, target = sys.argv[sys.argv.index('--') + 1:][:2]
bpy.ops.wm.read_factory_settings(use_empty=True)
kind = source.rsplit('.', 1)[-1].lower()
if kind in ('stl', 'obj', 'ply'):
    getattr(bpy.ops.wm, kind + '_import')(filepath=source, global_scale=0.001)
elif kind == 'fbx':
    bpy.ops.wm.fbx_import(filepath=source)
else:
    bpy.ops.import_scene.gltf(filepath=source)
if not any(o.type == 'MESH' for o in bpy.data.objects):
    raise SystemExit('There is no shape in this file')
if target.lower().endswith('.stl'):
    bpy.ops.wm.stl_export(filepath=target, global_scale=1000)
else:
    bpy.ops.export_scene.gltf(filepath=target, export_format='GLB')
"#;
const SOLID: &str = "import sys, Part, Mesh, MeshPart; a, b = sys.argv[-2:]; s = Part.Shape(); s.read(a); MeshPart.meshFromShape(Shape=s, LinearDeflection=0.1, AngularDeflection=0.3).write(b)";

/// Lets plain Python run a script that was written for an app.
const PLAIN: &str = include_str!("../../../bridges/shared/taricha_plain.py");

/// Modules that exist only inside an app (the same list as in taricha_plain.py).
const APP_MODULES: &[(&str, &str)] = &[
    ("bpy", "Blender"), ("bmesh", "Blender"), ("mathutils", "Blender"), ("FreeCAD", "FreeCAD"), ("FreeCADGui", "FreeCAD"),
    ("Part", "FreeCAD"), ("pcbnew", "KiCad"), ("qgis", "QGIS"), ("krita", "Krita"),
];

/// The app a Python script was written for, by what it imports.
pub(crate) fn written_for(path: &Path) -> Option<&'static str> {
    if !path.extension().is_some_and(|e| e.eq_ignore_ascii_case("py")) {
        return None;
    }
    let bytes = std::fs::read(path).ok()?;
    let text = String::from_utf8_lossy(&bytes);
    let app = |module: &str| {
        let top = module.trim().split([' ', '.']).next().unwrap_or_default();
        APP_MODULES.iter().find(|(m, _)| *m == top).map(|(_, app)| *app)
    };
    text.lines().map(str::trim_start).find_map(|line| match (line.strip_prefix("import "), line.strip_prefix("from ")) {
        (Some(names), _) => names.split(['#', ';']).next()?.split(',').find_map(app),
        (_, Some(module)) => app(module),
        _ => None,
    })
}

const RUNS: &[Run] = &[
    Run { tool: "pytest", verb: "Test with pytest", ends: &["_test.py"], programs: PYTHON, args: &[T("-m"), T("pytest"), File] },
    Run { tool: "ros2", verb: "Launch with ROS 2", ends: &[".launch.py", ".launch.xml", ".launch.yaml"], programs: &["ros2"], args: &[T("launch"), File] },
    Run { tool: "python", verb: "Run with Python", ends: &[".py"], programs: PYTHON, args: &[File] },
    Run { tool: "jupyter", verb: "Run notebook", ends: &[".ipynb"], programs: PYTHON, args: &[T("-m"), T("nbconvert"), T("--to"), T("html"), T("--execute"), T("--output"), Out("html"), File] },
    Run { tool: "octave", verb: "Run with Octave", ends: &[".m"], programs: &["octave-cli", "octave"], args: &[T("--quiet"), T("--no-gui"), File] },
    Run { tool: "scilab", verb: "Run with Scilab", ends: &[".sce"], programs: &["scilab-cli"], args: &[T("-nb"), T("-quit"), T("-f"), File] },
    Run { tool: "openscad", verb: "Export STL", ends: &[".scad"], programs: &["openscad"], args: &[T("-o"), Out("stl"), File] },
    Run { tool: "solvespace", verb: "Export STL", ends: &[".slvs"], programs: &["solvespace-cli"], args: &[T("export-mesh"), T("-o"), Out("stl"), File] },
    // Not .3mf: it can bring settings along that name a program to run afterwards.
    Run { tool: "prusaslicer", verb: "Slice to G-code", ends: &[".stl", ".obj"], programs: &["prusa-slicer-console", "prusa-slicer", "PrusaSlicer"], args: &[T("--export-gcode"), T("-o"), Out("gcode"), File] },
    Run { tool: "librepcb", verb: "Check the project", ends: &[".lpp"], programs: &["librepcb-cli"], args: &[T("open-project"), T("--erc"), File] },
    Run { tool: "kicad", verb: "Check design rules", ends: &[".kicad_pcb"], programs: &["kicad-cli"], args: &[T("pcb"), T("drc"), T("-o"), Out("rpt"), File] },
    Run { tool: "kicad", verb: "Check electrical rules", ends: &[".kicad_sch"], programs: &["kicad-cli"], args: &[T("sch"), T("erc"), T("-o"), Out("rpt"), File] },
    Run { tool: "kicad", verb: "Export STEP", ends: &[".kicad_pcb"], programs: &["kicad-cli"], args: &[T("pcb"), T("export"), T("step"), T("--force"), T("-o"), Out("step"), File] },
    Run { tool: "kicad", verb: "Export 3D model", ends: &[".kicad_pcb"], programs: &["kicad-cli"], args: &[T("pcb"), T("export"), T("glb"), T("--force"), T("-o"), Out("glb"), File] },
    Run { tool: "calculix", verb: "Solve with CalculiX", ends: &[".inp"], programs: &["ccx", "ccx_2.22", "ccx_2.21"], args: &[Stem] },
    Run { tool: "openfoam", verb: "Run the case", ends: &["/controldict", "\\controldict"], programs: &["foamRun"], args: &[T("-case"), Case] },
    Run { tool: "code-aster", verb: "Solve with code_aster", ends: &[".export"], programs: &["run_aster", "as_run"], args: &[File] },
    Run { tool: "opensees", verb: "Run with OpenSees", ends: &[".tcl"], programs: &["OpenSees"], args: &[File] },
    Run { tool: "ngspice", verb: "Simulate with ngspice", ends: &[".cir", ".spice", ".sp"], programs: &["ngspice_con", "ngspice"], args: &[T("-b"), File] },
    Run { tool: "openmodelica", verb: "Run with OpenModelica", ends: &[".mos"], programs: &["omc"], args: &[File] },
    Run { tool: "openmodelica", verb: "Check the model", ends: &[".mo"], programs: &["omc"], args: &[File] },
    Run { tool: "lammps", verb: "Run with LAMMPS", ends: &[".lmp", ".lammps"], programs: &["lmp", "lmp_serial", "lmp_mpi"], args: &[T("-in"), File] },
    Run { tool: "su2", verb: "Run with SU2", ends: &[".cfg"], programs: &["SU2_CFD"], args: &[File] },
    Run { tool: "bevy", verb: "Build and run", ends: &["/cargo.toml", "\\cargo.toml"], programs: &["cargo"], args: &[T("run"), T("--manifest-path"), File] },
    Run { tool: "godot", verb: "Run the game", ends: &["/project.godot", "\\project.godot"], programs: &["godot", "godot4"], args: &[T("--path"), Folder] },
    Run { tool: "inkscape", verb: "Export PDF", ends: &[".svg"], programs: &["inkscape"], args: &[T("--export-type=pdf"), T("-o"), Out("pdf"), File] },
    Run { tool: "musescore", verb: "Export PDF", ends: &[".mscz"], programs: &["mscore", "musescore", "mscore4", "MuseScore4", "MuseScore3"], args: &[T("-o"), Out("pdf"), File] },
    Run { tool: "lmms", verb: "Render WAV", ends: &[".mmp", ".mmpz"], programs: &["lmms"], args: &[T("render"), File, T("-o"), Out("wav")] },
    // From one kind of file to another. An STL is in millimetres, before and after.
    Run { tool: "blender", verb: "Convert to GLB", ends: &[".stl", ".obj", ".ply", ".fbx"], programs: &["blender"], args: &[T("--background"), T("--factory-startup"), T("--python-exit-code"), T("1"), T("--python-expr"), T(CONVERT), T("--"), File, Out("glb")] },
    Run { tool: "blender", verb: "Convert to STL", ends: &[".obj", ".ply", ".fbx", ".glb", ".gltf"], programs: &["blender"], args: &[T("--background"), T("--factory-startup"), T("--python-exit-code"), T("1"), T("--python-expr"), T(CONVERT), T("--"), File, Out("stl")] },
    Run { tool: "freecad", verb: "Convert to STL", ends: &[".step", ".stp", ".iges", ".igs", ".brep"], programs: &["freecadcmd", "FreeCADCmd"], args: &[T("-c"), T(SOLID), T("--pass"), File, Out("stl")] },
    Run { tool: "inkscape", verb: "Convert to PNG", ends: &[".svg"], programs: &["inkscape"], args: &[T("--export-type=png"), T("-o"), Out("png"), File] },
    Run { tool: "inkscape", verb: "Convert to DXF", ends: &[".svg"], programs: &["inkscape"], args: &[T("--export-type=dxf"), T("-o"), Out("dxf"), File] },
    Run { tool: "inkscape", verb: "Convert to SVG", ends: &[".dxf"], programs: &["inkscape"], args: &[T("--export-type=svg"), T("-o"), Out("svg"), File] },
    // What Taricha writes itself (formats::write), without a program.
    Run { tool: STUDIO, verb: "Convert to STEP", ends: &[".stl"], programs: &[], args: &[Out("step")] },
    Run { tool: STUDIO, verb: "Convert to IFC", ends: &[".stl"], programs: &[], args: &[Out("ifc")] },
    Run { tool: STUDIO, verb: "Convert to DXF", ends: &[".stl"], programs: &[], args: &[Out("dxf")] },
    Run { tool: STUDIO, verb: "Make a Gerber outline", ends: &[".dxf"], programs: &[], args: &[Out("gbr")] },
];

/// Files the user may open in their own app. Only documents: opening a script
/// or program would run it, so those are not here.
const OPENS: &[(&[&str], &str)] = &[
    (&["blend"], "Blender"), (&["fcstd"], "FreeCAD"), (&["kicad_pcb", "kicad_sch", "kicad_pro"], "KiCad"),
    (&["svg"], "Inkscape"), (&["kdenlive"], "Kdenlive"), (&["mlt"], "Shotcut"), (&["xcf"], "GIMP"), (&["kra"], "Krita"),
    (&["sla"], "Scribus"), (&["qgz", "qgs"], "QGIS"), (&["ardour"], "Ardour"), (&["sm2d"], "Seamly2D"), (&["val", "vit"], "Valentina"),
    (&["ntp"], "Natron"), (&["mmp", "mmpz"], "LMMS"), (&["dxf"], "LibreCAD or QCAD"), (&["slvs"], "SolveSpace"),
    (&["aup3"], "Audacity"), (&["mscz", "mxl", "musicxml"], "MuseScore"), (&["cml", "mol", "xyz"], "Avogadro"),
    (&["sch"], "Qucs-S"), (&["stl", "3mf", "obj"], "a slicer or 3D viewer"), (&["dwxmz", "dwxml"], "DWSIM"), (&["sam"], "NREL SAM"),
    (&["step", "stp", "iges", "igs"], "a CAD app"), (&["ifc"], "a BIM app"), (&["hprj"], "Horizon EDA"), (&["lpp"], "LibrePCB"),
    (&["sldprt", "sldasm", "slddrw"], "SolidWorks"), (&["f3d", "f3z"], "Fusion 360"), (&["dwg"], "AutoCAD"),
    (&["pcbdoc", "schdoc", "prjpcb"], "Altium"), (&["mat", "slx"], "MATLAB"), (&["fig"], "Figma"), (&["drp"], "DaVinci Resolve"),
    (&["zprj"], "CLO 3D"), (&["ai"], "Illustrator"), (&["ma", "mb"], "Maya"), (&["rvt", "rfa"], "Revit"),
    (&["png", "jpg", "jpeg", "webp", "tif", "tiff", "gif", "exr"], "an image viewer"), (&["pdf"], "a PDF viewer"),
    (&["wav", "flac", "mp3", "ogg"], "an audio player"), (&["mp4", "mov", "mkv", "webm"], "a video player"),
    (&["csv", "xlsx", "ods"], "a spreadsheet"), (&["gcode"], "a G-code viewer"),
];

/// What each file-based app exchanges with Taricha, shown on Connect.
pub fn exchange(tool: &str) -> &'static str {
    match tool {
        "librecad" | "qcad" | "autocad" => ".dxf drawings",
        "solidworks" | "fusion360" => ".step and .stl models",
        "revit" => ".ifc and .dxf files",
        "altium" | "horizon-eda" => "Gerber files",
        "matlab" => ".csv tables",
        "illustrator" | "figma" | "figma-file" | "penpot" => ".svg images",
        "scribus" => ".sla documents",
        "gimp" => ".xcf images",
        "shotcut" | "kdenlive-otio" => ".mlt and .kdenlive projects",
        "maya" | "cura" => ".obj and .stl models",
        "audacity" | "ardour" => ".wav audio",
        "avogadro" => ".xyz molecules",
        "clo3d" | "seamly2d" | "valentina" => ".dxf and .svg patterns",
        _ => "",
    }
}

#[derive(Debug, Serialize)]
pub struct RunOption {
    /// Index into `RUNS`, sent back to run it.
    pub id: usize,
    pub tool: &'static str,
    pub verb: &'static str,
    /// The program found on this computer, or None.
    pub program: Option<String>,
    /// The ending of the file it makes.
    pub makes: Option<&'static str>,
}

#[derive(Debug, Serialize)]
pub struct FileInfo {
    pub summary: Option<formats::inspect::Summary>,
    /// Why the summary is missing, when the format is one Taricha reads.
    pub unreadable: Option<String>,
    pub runs: Vec<RunOption>,
    /// The app this file belongs to, when it can be opened.
    pub opens_in: Option<&'static str>,
}

#[derive(Debug, Serialize)]
pub struct RunReport {
    pub tool: &'static str,
    pub command: String,
    pub folder: String,
    pub ok: bool,
    /// "finished", "failed", "stopped" or "timed out".
    pub outcome: &'static str,
    pub exit_code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
    pub seconds: f64,
    /// The file the command line told the program to make.
    pub made: Option<PathBuf>,
    /// Files in the folder that are new or changed since the run started.
    pub files: Vec<String>,
}

fn matching(path: &Path) -> impl Iterator<Item = (usize, &'static Run)> {
    let full = path.to_string_lossy().to_lowercase();
    let name = path.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
    RUNS.iter().enumerate().filter(move |(_, r)| {
        r.ends.iter().any(|e| full.ends_with(e)) || (r.tool == "pytest" && name.starts_with("test_") && name.ends_with(".py"))
    })
}

/// Which runs take this file, and the ending of what each one makes.
pub(crate) fn runs_for(path: &Path) -> impl Iterator<Item = (usize, Option<&'static str>)> {
    matching(path).map(|(id, r)| (id, r.args.iter().find_map(|a| if let Out(ext) = a { Some(*ext) } else { None })))
}

pub(crate) fn run_tool(id: usize) -> &'static str {
    RUNS[id].tool
}

/// Every program in RUNS, for a test with stand-ins.
#[cfg(test)]
pub(crate) fn programs() -> impl Iterator<Item = &'static str> {
    RUNS.iter().filter_map(|r| r.programs.first().copied())
}

/// The file endings a tool runs.
pub(crate) fn runs_of(tool: &str) -> impl Iterator<Item = &'static [&'static str]> + '_ {
    RUNS.iter().filter(move |r| r.tool == tool).map(|r| r.ends)
}

/// Blocking: reads the file and looks for programs.
pub fn info(path: &Path) -> Result<FileInfo> {
    anyhow::ensure!(path.is_file(), "{} isn't there any more", path.display());
    let (summary, unreadable) = match formats::inspect::readable(path) {
        false => (None, None),
        true => match formats::inspect::inspect(path) {
            Ok(s) => (Some(s), None),
            Err(e) => (None, Some(e.to_string())),
        },
    };
    let runs = matching(path)
        .map(|(id, r)| RunOption { id, tool: r.tool, verb: r.verb, program: program_for(r, path).map(|p| p.to_string_lossy().to_string()), makes: r.args.iter().find_map(|a| if let Out(ext) = a { Some(*ext) } else { None }) })
        .collect();
    Ok(FileInfo { summary, unreadable, runs, opens_in: opens_in(path) })
}

fn opens_in(path: &Path) -> Option<&'static str> {
    let ext = path.extension()?.to_string_lossy().to_lowercase();
    OPENS.iter().find(|(exts, _)| exts.contains(&ext.as_str())).map(|(_, app)| *app)
}

/// Blocking: run entry `id` of `RUNS` on `path` until it ends or `stop` is set.
pub fn run(id: usize, path: &Path, stop: &AtomicBool) -> Result<RunReport> {
    run_file(id, path, stop, None, true, &|_| {})
}

/// The same for a connection: `mine` is the file its own last run made, the
/// only one it may replace. `show` gets what the program prints. The report
/// doesn't list new files: looking through a big folder takes a second.
pub(crate) fn run_again(id: usize, path: &Path, stop: &AtomicBool, mine: Option<PathBuf>, show: &dyn Fn(&str)) -> Result<RunReport> {
    run_file(id, path, stop, mine, false, show)
}

fn run_file(id: usize, path: &Path, stop: &AtomicBool, mine: Option<PathBuf>, list: bool, show: &dyn Fn(&str)) -> Result<RunReport> {
    let path = &std::path::absolute(path)?;
    anyhow::ensure!(path.is_file(), "{} isn't there any more", path.display());
    let (_, r) = matching(path).find(|(i, _)| *i == id).context("This tool can't run that kind of file")?;
    let program = program_for(r, path).with_context(|| format!("{} isn't installed: Taricha looks for {}", r.tool, r.programs.join(" or ")))?;
    let mut folder = path.parent().context("the file has no folder")?;
    if r.args.iter().any(|a| matches!(a, Case)) {
        folder = folder.parent().context("the case has no folder")?;
    }
    let windows = needs_windows_paths(&program);
    let shown = |p: &Path| if windows { windows_path(p) } else { p.to_string_lossy().to_string() };
    let mut args = Vec::new();
    let mut made: Option<Writing> = None;
    for a in r.args {
        match a {
            // Only the full Octave program has a window to turn off.
            T("--no-gui") if program.file_stem().is_some_and(|s| s == "octave-cli") => {}
            T(t) => args.push(t.to_string()),
            File => args.push(shown(path)),
            Stem => args.push(path.file_stem().unwrap_or_default().to_string_lossy().to_string()),
            Folder | Case => args.push(shown(folder)),
            Out(ext) => {
                let own = mine.as_ref().filter(|p| p.parent() == path.parent() && p.extension().is_some_and(|e| e == *ext));
                let to = Writing::to(own.cloned(), path, ext);
                args.push(shown(&to.0));
                made = Some(to);
            }
        }
    }
    let plain = r.tool == "python" && written_for(path).is_some();
    if plain {
        args.splice(0..0, ["-c".to_string(), PLAIN.to_string()]);
    }
    // What Taricha writes itself is one file, known already.
    let list = list && r.tool != STUDIO;
    let look = || if list { snapshot(folder) } else { HashMap::new() };
    let before = look();
    let start = Instant::now();
    let result = match &made {
        Some(to) if r.tool == STUDIO => {
            let (stdout, stderr) = match formats::write::convert(path, &to.0) {
                Ok(said) => (said, String::new()),
                Err(e) => (String::new(), format!("{e:#}")),
            };
            show(if stderr.is_empty() { &stdout } else { &stderr });
            runner::CommandResult { success: stderr.is_empty(), ended: runner::Ended::Exited, exit_code: None, stdout, stderr }
        }
        _ => runner::run_shown(&program, &args, folder, RUN_LIMIT, stop, show)?,
    };
    let mut files: Vec<String> = look().into_iter().filter(|(p, stamp)| before.get(p) != Some(stamp)).map(|(p, _)| p.to_string_lossy().to_string()).collect();
    files.sort();
    files.truncate(200);
    if let Some(to) = made.as_ref().filter(|_| r.tool == STUDIO && result.success) {
        files.push(to.0.to_string_lossy().to_string());
    }
    if plain {
        args.drain(..2); // Taricha's own part says nothing to the user
    }
    let quoted = |s: &str| if s.contains(' ') { format!("\"{s}\"") } else { s.to_string() };
    Ok(RunReport {
        tool: r.tool,
        command: std::iter::once(program.to_string_lossy().to_string()).chain(args).map(|s| quoted(&s)).collect::<Vec<_>>().join(" "),
        folder: folder.to_string_lossy().to_string(),
        ok: result.success,
        outcome: match result.ended {
            runner::Ended::Exited if result.success => "finished",
            runner::Ended::Exited => "failed",
            runner::Ended::Stopped => "stopped",
            runner::Ended::TimedOut => "timed out",
        },
        exit_code: result.exit_code,
        stdout: result.stdout,
        stderr: result.stderr,
        seconds: start.elapsed().as_secs_f64(),
        made: made.as_ref().map(|w| w.0.clone()),
        files,
    })
}

/// Files being written now. Two runs at the same moment (one file that goes
/// to several apps) must not pick the same free name.
static WRITING: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

pub(crate) struct Writing(pub(crate) PathBuf);

impl Writing {
    pub(crate) fn to(own: Option<PathBuf>, path: &Path, ext: &str) -> Self {
        let mut all = lock(&WRITING);
        let to = own.filter(|p| !all.contains(p)).unwrap_or_else(|| free_name(path, ext, &all));
        all.push(to.clone());
        Self(to)
    }
}

impl Drop for Writing {
    fn drop(&mut self) {
        lock(&WRITING).retain(|p| *p != self.0);
    }
}

/// `part.stl` next to `part.scad`, or `part-1.stl` when that name is taken.
pub(crate) fn free_name(path: &Path, ext: &str, taken: &[PathBuf]) -> PathBuf {
    let stem = path.file_stem().unwrap_or_default().to_string_lossy().to_string();
    let first = path.with_file_name(format!("{stem}.{ext}"));
    let free = |p: &PathBuf| !crate::project::there(p) && !taken.contains(p);
    if free(&first) {
        return first;
    }
    (1..).map(|n| path.with_file_name(format!("{stem}-{n}.{ext}"))).find(free).unwrap_or(first)
}

/// Whether `free_name` would have made `made` for `path`.
pub(crate) fn named_after(made: &Path, path: &Path) -> bool {
    let stem = |p: &Path| p.file_stem().unwrap_or_default().to_string_lossy().to_string();
    let number = |n: &str| n.strip_prefix('-').is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()));
    made.parent() == path.parent() && stem(made).strip_prefix(&stem(path)).is_some_and(|rest| rest.is_empty() || number(rest))
}

/// Two free names of the same stem: `robot-motion.glb` and `robot-motion.csv`.
pub(crate) fn two_names(path: &Path, add: &str, a: &str, b: &str) -> (PathBuf, PathBuf) {
    let stem = path.file_stem().unwrap_or_default().to_string_lossy().to_string();
    let of = |n: usize, ext: &str| path.with_file_name(if n == 0 { format!("{stem}{add}.{ext}") } else { format!("{stem}{add}-{n}.{ext}") });
    (0..).map(|n| (of(n, a), of(n, b))).find(|(a, b)| !crate::project::there(a) && !crate::project::there(b)).expect("a free number")
}

fn snapshot(folder: &Path) -> HashMap<PathBuf, (u64, Option<SystemTime>)> {
    let Ok(rd) = std::fs::read_dir(folder) else { return HashMap::new() };
    rd.flatten()
        .take(5000)
        .filter_map(|e| e.metadata().ok().filter(|m| m.is_file()).map(|m| (e.path(), (m.len(), m.modified().ok()))))
        .collect()
}

/// The program for a run. Python prefers the project's own environment (.venv
/// or venv in the file's folder or up to four folders above it).
fn program_for(r: &Run, path: &Path) -> Option<PathBuf> {
    if r.tool == STUDIO {
        return Some("Taricha".into());
    }
    if r.programs == PYTHON {
        let own = path.ancestors().skip(1).take(5).flat_map(|d| [".venv", "venv"].map(|v| d.join(v))).flat_map(|v| {
            if cfg!(windows) { vec![v.join("Scripts/python.exe")] } else { vec![v.join("bin/python3"), v.join("bin/python")] }
        });
        if let Some(p) = own.into_iter().find(|p| p.is_file()) {
            return Some(p);
        }
    }
    locate(r.tool, r.programs)
}

static LOCATED: Mutex<Option<HashMap<String, Option<PathBuf>>>> = Mutex::new(None);

/// Forget where programs are, so the next look is fresh.
pub fn forget_programs() {
    *lock(&LOCATED) = None;
}

/// Look for every program in the background, so the first click on a file
/// doesn't wait for it.
pub fn remember_programs() {
    std::thread::spawn(|| {
        for r in RUNS.iter().filter(|r| r.tool != STUDIO) {
            locate(r.tool, r.programs);
        }
    });
}

/// Blocking: one of `programs` on PATH, or inside the folder the scan finds for
/// `tool` (Windows and macOS apps are rarely on PATH). Remembered until the next scan.
pub fn locate(tool: &str, programs: &[&str]) -> Option<PathBuf> {
    let key = format!("{tool}/{}", programs.join("/"));
    if let Some(hit) = lock(&LOCATED).as_ref().and_then(|m| m.get(&key)) {
        return hit.clone();
    }
    let p = links::find_program(programs).or_else(|| {
        let at = found::scan_apps(tool)?;
        if at.is_dir() { search(&at, programs) } else { None }
    });
    lock(&LOCATED).get_or_insert_with(HashMap::new).insert(key, p.clone());
    p
}

/// Look for a program inside an app's folder: at most five levels down and
/// 3000 folders, nearest first.
pub(crate) fn search(dir: &Path, programs: &[&str]) -> Option<PathBuf> {
    let mut level = vec![dir.to_path_buf()];
    let mut budget = 3000;
    for _ in 0..5 {
        let mut next = Vec::new();
        let mut hits: Vec<(usize, PathBuf)> = Vec::new();
        for d in level {
            if budget == 0 {
                break;
            }
            budget -= 1;
            let Ok(rd) = std::fs::read_dir(&d) else { continue };
            for e in rd.flatten() {
                let Ok(kind) = e.file_type() else { continue };
                if kind.is_dir() {
                    next.push(e.path());
                    continue;
                }
                let name = e.file_name().to_string_lossy().to_lowercase();
                let name = name.strip_suffix(".exe").unwrap_or(&name);
                if let Some(rank) = programs.iter().position(|p| p.to_lowercase() == name) {
                    if links::is_executable(&e.path()) {
                        hits.push((rank, e.path()));
                    }
                }
            }
        }
        // Of several versions, the newest.
        if let Some((_, p)) = hits.into_iter().min_by(|a, b| a.0.cmp(&b.0).then_with(|| b.1.cmp(&a.1))) {
            return Some(p);
        }
        level = next;
    }
    None
}

/// True for a Windows program started from WSL.
fn needs_windows_paths(program: &Path) -> bool {
    cfg!(unix) && program.extension().is_some_and(|e| e.eq_ignore_ascii_case("exe"))
}

/// `/mnt/c/a/b` as `C:\a\b`; other WSL paths as `\\wsl.localhost\<distro>\...`.
pub(crate) fn windows_path(p: &Path) -> String {
    let s = p.to_string_lossy();
    let back = |s: &str| s.replace('/', "\\");
    if let Some(rest) = s.strip_prefix("/mnt/") {
        let (drive, tail) = rest.split_once('/').unwrap_or((rest, ""));
        if drive.len() == 1 && drive.chars().all(|c| c.is_ascii_alphabetic()) {
            return format!("{}:\\{}", drive.to_uppercase(), back(tail));
        }
    }
    format!("\\\\wsl.localhost\\{}{}", std::env::var("WSL_DISTRO_NAME").unwrap_or_default(), back(&s))
}

/// Open a document in the app the system uses for it. Only `OPENS` files.
pub fn open(path: &Path) -> Result<&'static str> {
    let path = std::path::absolute(path)?;
    anyhow::ensure!(path.is_file(), "{} isn't there any more", path.display());
    let app = opens_in(&path).context("Taricha doesn't open that kind of file")?;
    let arg = if cfg!(unix) && explorer().exists() { windows_path(&path) } else { path.to_string_lossy().to_string() };
    hand_to_system(&arg)?;
    Ok(app)
}

fn explorer() -> &'static Path {
    Path::new("/mnt/c/Windows/explorer.exe")
}

/// Let the system open a path or web address in the app it uses for it.
pub(crate) fn hand_to_system(what: &str) -> Result<()> {
    #[cfg(windows)]
    {
        // Always in quotes: a comma parts what Explorer is told. No name can hold a quote.
        use std::os::windows::process::CommandExt;
        crate::quiet("explorer.exe").raw_arg(format!("\"{what}\"")).spawn().context("couldn't open it")?;
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let program = if explorer().exists() { explorer() } else { Path::new(if cfg!(target_os = "macos") { "open" } else { "xdg-open" }) };
        crate::launch::start(program, &[what.to_string()])
    }
}

#[cfg(test)]
mod tests;
