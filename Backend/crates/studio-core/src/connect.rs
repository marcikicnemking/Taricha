//! Connections: two apps working on the same thing at the same time.
//!
//! A connection goes from an app (or any file) to another app:
//! - code: a Python script the user saves runs inside the other app at once,
//!   and its `update(t)` keeps running there (`bridges/shared/taricha_code.py`);
//! - model: parts in one app show up in the other as they change, in its units;
//! - file: a saved file is read again by the other app;
//! - run: a saved file runs in a command-line tool again (`files::RUNS`), and
//!   what that makes can go on to the other app.
//!
//! One app can go to several, and those on to others: such connections share
//! a `group`, are set up in one dialog and start with one click.
//!
//! Nothing starts by itself: the user clicks Start for each connection, every
//! time Taricha is opened. From then on, saving the file is what runs it.
//! No AI or bridge message reaches this module.

use crate::{files, links, tool_name, KNOWN_TOOLS};
use anyhow::{bail, ensure, Context, Result};
use bridge_hub::HubHandle;
use glue::Quantity;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

/// A model or picture takes its app a moment to write. Saved means: changed,
/// then the same after this long.
const QUIET: Duration = Duration::from_millis(75);
/// How often the user's file is looked at, so a save is in the other app in
/// under 300 ms. The files beside a script are looked at less often.
const LOOK_EVERY: Duration = Duration::from_millis(30);
/// The same as QUIET for a script, which should run at once: a half-saved one
/// only shows as a typo for a moment.
const LOOK_AGAIN: Duration = Duration::from_millis(15);
/// An app that takes a save this fast stays "live": the state would only flash.
const SHOW_WORKING: Duration = Duration::from_millis(500);
const LOOK_BESIDE: Duration = Duration::from_millis(80);
/// How often a running script is asked how it does.
const ASK_EVERY: Duration = Duration::from_millis(400);
/// How often an app is asked whether its parts changed.
const ASK_PARTS: Duration = Duration::from_millis(80);
/// What an add-on needs to answer at all, however small the question.
const ANSWER: Duration = Duration::from_millis(50);
const CALL_LIMIT: Duration = Duration::from_secs(60);
const MAX_SCRIPT: u64 = 2 * 1024 * 1024;
/// The end of what a program printed that the page gets.
const SHOWN_OUTPUT: usize = 20_000;

/// "From" when the file is edited in some other program.
pub const ANY_FILE: &str = "file";

/// Apps whose add-on runs a Python script.
const RUNS_CODE: &[&str] = &["blender", "freecad", "kicad", "qgis", "krita"];
/// Apps that send and take parts live, and the unit they work in.
const MODELS: &[(&str, &str)] = &[("blender", "m"), ("freecad", "mm")];
/// Apps without an add-on that read exact shapes: FreeCAD's parts go into a
/// STEP file for them, beside its document.
const EXACT: &[&str] = &["solidworks", "fusion360"];
/// Files an app's add-on reads. The same endings are in the add-ons.
const READS: &[(&str, &[&str])] = &[
    ("blender", &["stl", "obj", "ply", "gltf", "glb", "fbx", "usd", "usda", "usdc", "usdz", "abc", "svg"]),
    ("freecad", &["step", "stp", "iges", "igs", "brep", "stl", "obj", "ply", "dxf", "svg", "ifc"]),
    ("qgis", &["geojson", "gpkg", "shp", "kml", "csv", "dxf", "tif", "tiff"]),
    ("krita", &["png", "jpg", "jpeg", "webp", "tif", "tiff", "svg"]),
];
/// Files that don't say which unit they are in.
const NO_UNIT: &[&str] = &["stl", "obj", "ply"];
const UNITS: &[&str] = &["mm", "cm", "m", "inch", "foot"];
/// How many links one connection may have: one for each app and each file.
const MAX_GROUP: usize = 12;

/// What the user set up. Saved in connections.json.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Connection {
    /// Empty for a new one.
    pub id: String,
    /// Connections set up together. Empty in lists saved before there were
    /// groups: then it is on its own.
    pub group: String,
    pub from: String,
    pub to: String,
    /// The file worked on in `from`; empty to follow the model itself.
    pub file: String,
    /// The unit of a file that doesn't say (STL, OBJ, PLY).
    pub unit: String,
    /// Which way is up in such a file: "z", "y", or empty for what is usual.
    pub up: String,
    /// Follow every visible part instead of the ones selected at the start.
    pub all: bool,
    /// The parts being followed.
    pub parts: Vec<String>,
    /// The file this connection made, so a later run may replace it.
    pub made: Option<Made>,
}

/// A file a connection made, as it left it. Once it looks different it is the
/// user's, and no run replaces it.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Made {
    path: PathBuf,
    size: u64,
    millis: u64,
}

impl Made {
    pub(crate) fn of(path: &Path) -> Option<Self> {
        let m = std::fs::metadata(path).ok().filter(|m| m.is_file())?;
        let millis = m.modified().ok()?.duration_since(SystemTime::UNIX_EPOCH).ok()?.as_millis() as u64;
        Some(Self { path: path.into(), size: m.len(), millis })
    }

    /// The file, if nobody changed it since.
    pub(crate) fn untouched(&self) -> Option<PathBuf> {
        (Self::of(&self.path).as_ref() == Some(self)).then(|| self.path.clone())
    }
}

/// How a connection works, in words for the user.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Plan {
    /// "code", "model", "file" or "run".
    pub kind: &'static str,
    pub text: String,
    pub needs_unit: bool,
}

/// What can go over a line from one app to another.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Ways {
    /// Parts, live, without a file.
    pub parts: bool,
    /// Endings of the files the other app takes, without the dot. Some are
    /// the end of a name ("_test.py") or all of it ("controldict").
    pub files: Vec<String>,
}

#[derive(Debug, Clone, PartialEq)]
enum Step {
    Code,
    Model,
    /// Parts as a STEP file, written again when they change.
    Exact,
    Read,
    /// Entry of `files::RUNS`.
    Run(usize),
    /// Run, then use the file it makes.
    RunThen(usize, &'static str, Box<Step>),
}

/// What the page shows of one connection.
#[derive(Debug, Clone, Serialize)]
pub struct View {
    #[serde(flatten)]
    pub connection: Connection,
    pub plan: Option<Plan>,
    /// Why it can't work any more, e.g. the file is gone.
    pub problem: Option<String>,
    #[serde(flatten)]
    pub now: Now,
}

/// How a connection is doing.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Now {
    /// "off", "waiting" (for an app), "working", "live" or "error".
    pub state: &'static str,
    pub message: String,
    pub output: String,
    /// Sliders the script asked for.
    pub controls: Value,
    /// How many times something went across.
    pub count: u64,
    /// Something keeps moving in the app it goes to.
    pub moving: bool,
}

impl Default for Now {
    fn default() -> Self {
        Self { state: "off", message: String::new(), output: String::new(), controls: json!([]), count: 0, moving: false }
    }
}

/// A named number in FreeCAD that gives the shape made in Blender.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Size {
    pub name: String,
    pub was: f64,
    pub value: f64,
    pub unit: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Sizes {
    pub part: String,
    pub fits: Vec<Size>,
}

struct Running {
    stop: Arc<AtomicBool>,
    now: Now,
}

type Told = Arc<dyn Fn() + Send + Sync>;

pub struct Connections {
    hub: HubHandle,
    file: Option<PathBuf>,
    /// None until first read from disk.
    list: Mutex<Option<Vec<Connection>>>,
    /// Held while the list goes to disk.
    writing: Mutex<()>,
    running: Mutex<HashMap<String, Running>>,
    /// Programs being run, so closing Taricha can wait for them to end.
    programs: Arc<std::sync::atomic::AtomicUsize>,
    told: Mutex<Option<Told>>,
    /// Taricha changed a part itself: the links that follow parts look at once.
    changed: tokio::sync::Notify,
}

/// A lock that a panic elsewhere doesn't take down with it.
pub(crate) fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn ending(path: &Path) -> String {
    path.extension().unwrap_or_default().to_string_lossy().to_lowercase()
}

fn reads(tool: &str) -> &'static [&'static str] {
    READS.iter().find(|(t, _)| *t == tool).map(|(_, e)| *e).unwrap_or(&[])
}

fn model_unit(tool: &str) -> Option<&'static str> {
    MODELS.iter().find(|(t, _)| *t == tool).map(|(_, u)| *u)
}

/// The unit the app's add-on expects lengths in.
fn unit_of(tool: &str) -> &'static str {
    model_unit(tool).unwrap_or("mm")
}

/// How many `to` one `from` is.
fn scale(from: &str, to: &str) -> Result<f64> {
    Ok(glue::convert(Quantity { value: 1.0, unit: from.into() }, to)?.value)
}

/// Every tool a connection can go to.
pub fn targets() -> Vec<&'static str> {
    KNOWN_TOOLS.iter().map(|(id, _)| *id).filter(|id| RUNS_CODE.contains(id) || EXACT.contains(id) || !reads(id).is_empty() || files::runs_of(id).next().is_some()).collect()
}

/// Links of one group that no longer hang together (one in the middle was
/// cut) become groups of their own.
fn split(links: &mut [Connection]) {
    let ends = |c: &Connection| {
        let from = if c.from == ANY_FILE { format!("{ANY_FILE}:{}", c.file) } else { c.from.clone() };
        [from, c.to.clone()]
    };
    // Per part: its old group and the apps in it.
    let mut parts: Vec<(String, Vec<String>)> = Vec::new();
    let mut part_of = vec![usize::MAX; links.len()];
    for i in 0..links.len() {
        if links[i].group.is_empty() || part_of[i] != usize::MAX {
            continue;
        }
        let (group, mut apps) = (links[i].group.clone(), ends(&links[i]).to_vec());
        while let Some(j) = (0..links.len()).find(|&j| part_of[j] == usize::MAX && links[j].group == group && ends(&links[j]).iter().any(|e| apps.contains(e))) {
            part_of[j] = parts.len();
            apps.extend(ends(&links[j]));
        }
        parts.push((group, apps));
    }
    for (p, (group, _)) in parts.iter().enumerate() {
        if parts[..p].iter().any(|(g, _)| g == group) {
            let new = uuid::Uuid::new_v4().to_string();
            for (c, _) in links.iter_mut().zip(&part_of).filter(|(_, at)| **at == p) {
                c.group = new.clone();
            }
        }
    }
}

fn sends_parts(from: &str, to: &str) -> bool {
    from != to && model_unit(from).is_some() && model_unit(to).is_some()
}

fn sends_exact(from: &str, to: &str) -> bool {
    from == "freecad" && EXACT.contains(&to)
}

/// The files a tool takes as they are, as the user reads them: ".step", "controldict".
fn takes(to: &str) -> Vec<String> {
    let code = RUNS_CODE.contains(&to).then(|| ".py".to_string());
    let read = reads(to).iter().map(|e| format!(".{e}"));
    let run = files::runs_of(to).flatten().map(|e| e.trim_start_matches(['/', '\\']).to_string());
    let mut all: Vec<String> = Vec::new();
    for end in code.into_iter().chain(read).chain(run) {
        if !all.contains(&end) {
            all.push(end);
        }
    }
    all
}

fn known(from: &str, to: &str) -> Result<()> {
    let known = |t: &str| KNOWN_TOOLS.iter().any(|(id, _)| *id == t);
    ensure!(from == ANY_FILE || known(from), "Choose the app you work in");
    ensure!(known(to), "Choose the app to connect to");
    Ok(())
}

/// What the user can choose to send over a line.
pub fn ways(from: &str, to: &str) -> Result<Ways> {
    known(from, to)?;
    Ok(Ways { parts: sends_parts(from, to) || sends_exact(from, to), files: takes(to).iter().map(|e| e.trim_start_matches('.').to_string()).collect() })
}

/// How `file` gets from one app into another, or why it can't.
fn step(from: &str, to: &str, file: &str) -> Result<Step> {
    if EXACT.contains(&to) {
        ensure!(sends_exact(from, to) && file.is_empty(), "{} gets exact shapes, only from FreeCAD and without a file. Taricha writes the .step file itself", name(to));
        return Ok(Step::Exact);
    }
    if file.is_empty() {
        ensure!(from != to, "Choose two different apps, or a file");
        if sends_parts(from, to) {
            return Ok(Step::Model);
        }
        bail!("Choose the file you work on in {}. Only Blender and FreeCAD can send their parts without one", name(from));
    }
    let path = Path::new(file);
    let ext = ending(path);
    if ext == "py" && RUNS_CODE.contains(&to) {
        return Ok(Step::Code);
    }
    if reads(to).contains(&ext.as_str()) {
        return Ok(Step::Read);
    }
    if let Some((id, _)) = files::runs_for(path).find(|(id, _)| files::run_tool(*id) == to) {
        return Ok(Step::Run(id));
    }
    // One tool can make the file the other one needs.
    for (id, out) in files::runs_for(path) {
        let Some(out) = out else { continue };
        let made = path.with_extension(out);
        let next = if reads(to).contains(&out) { Some(Step::Read) } else { files::runs_for(&made).find(|(i, _)| files::run_tool(*i) == to).map(|(i, _)| Step::Run(i)) };
        if let Some(next) = next {
            return Ok(Step::RunThen(id, out, Box::new(next)));
        }
    }
    let takes = takes(to);
    if takes.is_empty() {
        bail!("{} can't take part in a connection yet", name(to));
    }
    let what = if ext.is_empty() { "this file".to_string() } else { format!(".{ext} files") };
    bail!("{} can't use {what}. It takes {}", name(to), takes.join(", "))
}

fn name(tool: &str) -> String {
    if tool == ANY_FILE { "another program".into() } else { tool_name(tool) }
}

fn describe(c: &Connection, s: &Step) -> Plan {
    let to = name(&c.to);
    let file = Path::new(&c.file).file_name().unwrap_or_default().to_string_lossy().to_string();
    let no_unit = |ext: &str| NO_UNIT.contains(&ext) && model_unit(&c.to).is_some();
    let (kind, text, needs_unit) = match s {
        Step::Code => ("code", format!("Each time you save {file}, it runs in {to}. A function update(t) in it keeps running there."), false),
        Step::Model => ("model", format!("{to} shows a copy of the parts, in the right size. Change their shape in {}: the copy follows, and a shape you change on the copy is replaced.", name(&c.from)), false),
        Step::Exact => ("model", format!("Taricha writes the parts with their exact shapes into a .step file beside your FreeCAD document, again after each change. Open that file in {to}, and load it again there to see a change."), false),
        Step::Read => ("file", format!("Each time {file} is saved, {to} shows the new version."), no_unit(&ending(Path::new(&c.file)))),
        Step::Run(id) => {
            let tool = files::run_tool(*id);
            let only = files::written_for(Path::new(&c.file)).filter(|_| tool == "python");
            let note = only.map(|app| format!(" It is written for {app}: its {app} commands do nothing in Python, the rest runs.")).unwrap_or_default();
            ("run", format!("Each time you save {file}, it runs in {}. If it is still running, it starts again.{note}", name(tool)), false)
        }
        Step::RunThen(id, out, next) => {
            let does = if **next == Step::Read { "shows" } else { "gets" };
            ("run", format!("Each time you save {file}, {} makes a .{out} file from it and {to} {does} that.", name(files::run_tool(*id))), **next == Step::Read && no_unit(out))
        }
    };
    Plan { kind, text, needs_unit }
}

/// The plan for a connection the user is setting up.
pub fn check(c: &Connection) -> Result<Plan> {
    known(&c.from, &c.to)?;
    if !c.file.is_empty() {
        let p = Path::new(&c.file);
        ensure!(p.is_absolute(), "Give the whole path of the file");
        ensure!(p.is_file(), "{} isn't there", p.display());
    }
    let plan = describe(c, &step(&c.from, &c.to, &c.file)?);
    ensure!(!plan.needs_unit || c.unit.is_empty() || UNITS.contains(&c.unit.as_str()), "Unknown unit");
    Ok(plan)
}

/// A path typed or reported as Windows writes it, for Taricha under WSL.
pub fn own_path(text: &str) -> String {
    let t = text.trim().trim_matches('"');
    let b = t.as_bytes();
    if cfg!(unix) && Path::new("/mnt/c").is_dir() && b.len() > 2 && b[0].is_ascii_alphabetic() && b[1] == b':' && (b[2] == b'\\' || b[2] == b'/') {
        return format!("/mnt/{}{}", t[..1].to_lowercase(), t[2..].replace('\\', "/"));
    }
    t.to_string()
}

/// Files whose change means the work changed: the file, and what it is made
/// of (Python modules beside it, an OpenFOAM case).
fn parts_of(file: &Path) -> Vec<PathBuf> {
    let mut out = vec![file.to_path_buf()];
    let Some(folder) = file.parent() else { return out };
    let list = |d: &Path, keep: &dyn Fn(&Path) -> bool| -> Vec<PathBuf> {
        std::fs::read_dir(d).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p != file && keep(p)).take(300).collect()
    };
    if ending(file) == "py" {
        out.extend(list(folder, &|p| ending(p) == "py"));
    } else if file.file_name().is_some_and(|n| n.eq_ignore_ascii_case("controlDict")) {
        for d in ["system", "constant", "0"] {
            out.extend(folder.parent().map(|c| list(&c.join(d), &|_| true)).unwrap_or_default());
        }
    }
    out.sort();
    out
}

type Stamp = Vec<(PathBuf, u64, Option<SystemTime>)>;

/// The file itself. Blocking. None while it is missing or empty: many apps
/// write a new file and then rename it.
fn stamp_of(file: PathBuf) -> Option<(PathBuf, u64, Option<SystemTime>)> {
    let m = std::fs::metadata(&file).ok().filter(|m| m.is_file() && m.len() > 0)?;
    Some((file, m.len(), m.modified().ok()))
}

/// The file and what belongs to it.
fn stamp(file: &Path) -> Option<Stamp> {
    stamp_of(file.to_path_buf())?;
    let of = |p: PathBuf| std::fs::metadata(&p).ok().filter(|m| m.is_file()).map(|m| (p, m.len(), m.modified().ok()));
    Some(parts_of(file).into_iter().filter_map(of).collect())
}

/// Whether a change matters to `file`. Several scripts may lie in one folder,
/// each with a link of its own: saving one must not start the others again.
/// So a script beside it only counts when this one names it, or one it names.
fn matters(file: &Path, used: &Stamp, now: &Stamp) -> bool {
    if ending(file) != "py" {
        return true;
    }
    let changed: Vec<&PathBuf> = used.iter().filter(|s| !now.contains(s)).chain(now.iter().filter(|s| !used.contains(s))).map(|s| &s.0).collect();
    let mut needs = vec![file];
    let mut i = 0;
    while let Some(path) = needs.get(i).copied() {
        if changed.iter().any(|c| *c == path) {
            return true;
        }
        let bytes = std::fs::read(path).unwrap_or_default();
        let text = String::from_utf8_lossy(&bytes);
        for (p, ..) in used.iter().chain(now) {
            if !needs.contains(&p.as_path()) && p.file_stem().is_some_and(|n| text.contains(&*n.to_string_lossy())) {
                needs.push(p);
            }
        }
        i += 1;
    }
    false
}

/// Tells when a file was saved: changed, and quiet for one look.
struct Saved {
    file: PathBuf,
    last: Option<Stamp>,
    used: Option<Stamp>,
    /// It runs again because something it uses changed while it ran.
    again: bool,
}

impl Saved {
    fn new(file: &Path) -> Self {
        Self { file: file.into(), last: None, used: None, again: false }
    }

    async fn own(&self) -> Option<(PathBuf, u64, Option<SystemTime>)> {
        let file = self.file.clone();
        tokio::task::spawn_blocking(move || stamp_of(file)).await.ok().flatten()
    }

    /// The file itself, and everything with it. Going through the folder takes
    /// a tenth of a second or more on some disks: a save of the file itself
    /// doesn't wait for that, and there is no list then.
    async fn folder(&self) -> (Option<(PathBuf, u64, Option<SystemTime>)>, Option<Stamp>) {
        let file = self.file.clone();
        let mut folder = None;
        loop {
            let mine = self.own().await;
            let changed = mine.as_ref().is_some_and(|own| self.used.as_ref().is_some_and(|used| !used.contains(own)));
            if mine.is_none() || changed {
                return (mine, None);
            }
            let folder = folder.get_or_insert_with(|| {
                let file = file.clone();
                tokio::task::spawn_blocking(move || stamp(&file))
            });
            if let Ok(all) = tokio::time::timeout(LOOK_EVERY, folder).await {
                return (mine, all.ok().flatten());
            }
        }
    }

    /// `running`: only the file itself counts, since the program may write
    /// others beside it.
    async fn look(&mut self, running: bool) -> Look {
        let (mine, all) = if running && self.used.is_some() { (self.own().await, None) } else { self.folder().await };
        let (file, used) = (self.file.clone(), self.used.clone());
        let now = tokio::task::spawn_blocking(move || {
            let now = match all {
                Some(all) => all,
                None => {
                    let mut now: Stamp = used.iter().flatten().filter(|s| s.0 != file).cloned().chain([mine?]).collect();
                    now.sort();
                    now
                }
            };
            let matters = used.is_none_or(|used| used == now || matters(&file, &used, &now));
            Some((now, matters))
        });
        let now = now.await.ok().flatten();
        let Some((now, matters)) = now else {
            self.last = None;
            return Look::Missing;
        };
        if !matters {
            self.used = Some(now.clone());
        }
        let quiet = self.last.as_ref() == Some(&now) || self.used.is_none();
        self.last = Some(now.clone());
        if self.used.as_ref() == Some(&now) {
            Look::Same
        } else if quiet {
            self.used = Some(now);
            Look::Saved
        } else {
            Look::Changing
        }
    }

    /// What a run wrote beside the script is not the user's change. But a file
    /// that a script in an app uses may have been saved while it ran, by the
    /// user or by itself: then it runs once more, not over and over.
    async fn after_run(&mut self, in_app: bool) {
        let (file, used, once) = (self.file.clone(), self.used.clone(), in_app && !self.again);
        let (_, all) = self.folder().await;
        let now = tokio::task::spawn_blocking(move || {
            let (mut now, used) = (all?, used?);
            now.retain(|s| s.0 != file);
            now.extend(used.iter().filter(|s| s.0 == file).cloned());
            now.sort();
            let again = once && now != used && matters(&file, &used, &now);
            Some((now, again))
        });
        self.again = false;
        if let Some((now, again)) = now.await.ok().flatten() {
            self.again = again;
            if !again {
                self.used = Some(now.clone());
                self.last = Some(now);
            }
        }
    }
}

#[derive(PartialEq)]
enum Look {
    Same,
    Changing,
    Saved,
    Missing,
}

impl Connections {
    pub fn new(hub: HubHandle, file: Option<PathBuf>) -> Arc<Self> {
        Arc::new(Self { hub, file, list: Mutex::new(None), writing: Mutex::default(), running: Mutex::default(), programs: Arc::default(), told: Mutex::new(None), changed: Default::default() })
    }

    /// Call `f` when a connection's state changes.
    pub fn on_change(&self, f: impl Fn() + Send + Sync + 'static) {
        *lock(&self.told) = Some(Arc::new(f));
    }

    fn tell(&self) {
        let f = lock(&self.told).clone();
        if let Some(f) = f {
            f();
        }
    }

    fn with_list<T>(&self, f: impl FnOnce(&mut Vec<Connection>) -> T) -> T {
        let mut list = lock(&self.list);
        let list = list.get_or_insert_with(|| {
            let text = self.file.as_ref().and_then(|p| std::fs::read_to_string(p).ok()).unwrap_or_default();
            serde_json::from_str(&text).unwrap_or_else(|_| {
                // Keep what can't be read, before a new list takes its place.
                if let (Some(p), false) = (&self.file, text.is_empty()) {
                    let _ = std::fs::rename(p, p.with_extension("bad"));
                }
                Vec::new()
            })
        });
        f(list)
    }

    fn write(&self) -> Result<()> {
        let Some(path) = &self.file else { return Ok(()) };
        // One at a time, the newest list last. The list itself stays free: the
        // disk may take a tenth of a second.
        let _turn = lock(&self.writing);
        let text = self.with_list(|l| serde_json::to_vec_pretty(l))?;
        crate::write_private(path, &text).context("couldn't save the connections")
    }

    pub fn views(&self) -> Vec<View> {
        let list = self.with_list(|l| l.clone());
        let running = lock(&self.running);
        list.into_iter()
            .map(|c| {
                let plan = check(&c);
                let now = running.get(&c.id).map(|r| r.now.clone()).unwrap_or_default();
                View { problem: plan.as_ref().err().map(|e| e.to_string()), plan: plan.ok(), now, connection: c }
            })
            .collect()
    }

    pub fn get(&self, id: &str) -> Result<Connection> {
        self.with_list(|l| l.iter().find(|c| c.id == id).cloned()).context("this connection isn't there any more")
    }

    /// Save connections that belong together, new or changed. They may come
    /// from several groups, which then become one. The ones of those groups
    /// that are no longer there go. What didn't change keeps running.
    /// Returns them with their ids.
    pub fn save(&self, mut links: Vec<Connection>) -> Result<Vec<Connection>> {
        ensure!(!links.is_empty(), "Choose the app to connect to");
        ensure!(links.len() <= MAX_GROUP, "One connection can have {MAX_GROUP} links at most, one for each app and each file");
        // What is there now of their groups.
        let mut old: Vec<Connection> = Vec::new();
        for c in links.iter().filter(|c| !c.id.is_empty()) {
            if !old.iter().any(|o| o.id == c.id) {
                let group = self.get(&c.id)?.group;
                old.extend(self.with_list(|l| l.iter().filter(|x| x.id == c.id || (!group.is_empty() && x.group == group)).cloned().collect::<Vec<_>>()));
            }
        }
        let same = |a: &Connection, b: &Connection| (&a.id, &a.from, &a.to, &a.file, &a.unit, &a.up, a.all) == (&b.id, &b.from, &b.to, &b.file, &b.unit, &b.up, b.all);
        for i in 0..links.len() {
            links[i].file = own_path(&links[i].file);
            let (before, rest) = links.split_at_mut(i);
            let c = &mut rest[0];
            let file = Path::new(&c.file).file_name().map_or("The parts".into(), |n| n.to_string_lossy());
            let twice = before.iter().any(|b| (&b.from, &b.to, &b.file) == (&c.from, &c.to, &c.file));
            ensure!(!twice, "{file} would go to {} twice", name(&c.to));
            let back = !c.file.is_empty() && before.iter().any(|b| (&b.from, &b.to, &b.file) == (&c.to, &c.from, &c.file));
            ensure!(!back, "{file} can't go both ways: {} would read again what it saved itself. Choose another file for one direction", name(&c.from));
            // A copy of a link, with another file: a link of its own.
            if before.iter().any(|b| b.id == c.id) {
                c.id.clear();
            }
            if old.iter().any(|o| same(o, &links[i])) {
                continue;
            }
            check(&links[i]).with_context(|| format!("{} → {}", name(&links[i].from), name(&links[i].to)))?;
        }
        let group = old.first().map(|c| c.group.clone()).filter(|g| !g.is_empty()).unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
        for c in &mut links {
            if let Some(o) = old.iter().find(|o| same(o, c)) {
                *c = Connection { group: group.clone(), ..o.clone() };
                continue;
            }
            c.made = None;
            if c.id.is_empty() {
                c.id = uuid::Uuid::new_v4().to_string();
            } else {
                let old = old.iter().find(|o| o.id == c.id).context("this connection isn't there any more")?;
                // Only files it made itself may be replaced, and only for this file.
                if old.file == c.file && old.to == c.to {
                    c.made = old.made.clone();
                }
            }
            c.group = group.clone();
            c.parts.clear();
        }
        for c in old.iter().filter(|o| !links.iter().any(|c| same(o, c))) {
            self.stop(&c.id);
        }
        split(&mut links);
        self.with_list(|l| {
            let at = l.iter().position(|c| old.iter().any(|o| o.id == c.id)).unwrap_or(l.len());
            l.retain(|c| !old.iter().any(|o| o.id == c.id));
            l.splice(at..at, links.iter().cloned());
        });
        self.write()?;
        // Parts went both ways and now go one way: the copies of the other
        // direction go too, or it would add them a second time when it is back.
        for o in old.iter().filter(|o| o.file.is_empty()) {
            let goes = |from: &str, to: &str| links.iter().any(|c| c.file.is_empty() && c.from == from && c.to == to);
            if goes(&o.to, &o.from) && !goes(&o.from, &o.to) && self.hub.live(&o.to).is_some() {
                let (hub, to) = (self.hub.clone(), o.to.clone());
                let none = json!({ "key": o.id, "from": name(&o.from), "scale": 1, "objects": [] });
                tokio::spawn(async move { hub.call(&to, "model_in", none, CALL_LIMIT).await });
            }
        }
        self.tell();
        Ok(links)
    }

    /// Delete a connection, or with the id of a group all of its connections.
    pub fn delete(&self, id: &str) -> Result<()> {
        let gone = |c: &Connection| c.id == id || (!id.is_empty() && c.group == id);
        for c in self.with_list(|l| l.iter().filter(|c| gone(c)).cloned().collect::<Vec<_>>()) {
            self.stop(&c.id);
        }
        self.with_list(|l| {
            l.retain(|c| !gone(c));
            split(l);
        });
        self.write()?;
        self.tell();
        Ok(())
    }

    fn update(&self, id: &str, f: impl FnOnce(&mut Connection)) {
        let changed = self.with_list(|l| l.iter_mut().find(|c| c.id == id).is_some_and(|c| {
            let before = c.clone();
            f(c);
            *c != before
        }));
        if changed {
            let _ = self.write();
        }
    }

    /// Set what the page shows; only while this run of the connection is the current one.
    fn set(&self, id: &str, stop: &Arc<AtomicBool>, f: impl FnOnce(&mut Now)) {
        let changed = lock(&self.running).get_mut(id).filter(|r| Arc::ptr_eq(&r.stop, stop)).is_some_and(|r| {
            let before = r.now.clone();
            f(&mut r.now);
            if r.now.output.len() > SHOWN_OUTPUT {
                let cut = (r.now.output.len() - SHOWN_OUTPUT..).find(|i| r.now.output.is_char_boundary(*i)).unwrap_or(0);
                r.now.output.drain(..cut);
            }
            r.now != before
        });
        if changed {
            self.tell();
        }
    }

    fn say(&self, id: &str, stop: &Arc<AtomicBool>, state: &'static str, message: impl Into<String>) {
        let message = message.into();
        self.set(id, stop, |n| {
            n.state = state;
            n.message = message;
            n.moving = false;
        });
    }

    /// Start it, on the user's click. Must run inside the Tokio runtime.
    pub fn start(self: &Arc<Self>, id: &str) -> Result<()> {
        let c = self.get(id)?;
        check(&c)?;
        let work = step(&c.from, &c.to, &c.file)?;
        self.stop(id);
        let stop = Arc::new(AtomicBool::new(false));
        lock(&self.running).insert(id.into(), Running { stop: stop.clone(), now: Now { state: "waiting", ..Now::default() } });
        self.tell();
        let me = self.clone();
        tokio::spawn(async move {
            match &work {
                Step::Code => me.code(&c, &stop).await,
                Step::Model => me.model(&c, &stop).await,
                Step::Exact => me.exact(&c, &stop).await,
                Step::Read => me.read(&c, &stop).await,
                Step::Run(_) | Step::RunThen(..) => me.run(&c, &stop, &work).await,
            }
        });
        Ok(())
    }

    /// End it. What it made stays.
    pub fn stop(&self, id: &str) {
        let was = lock(&self.running).remove(id);
        if let Some(r) = was {
            r.stop.store(true, Ordering::Relaxed);
            self.tell();
        }
    }

    /// A tool was disconnected: nothing goes in or out of it any more.
    pub fn stop_for(&self, tool: &str) {
        let ids: Vec<String> = self.with_list(|l| l.iter().filter(|c| live_tools(c).iter().any(|t| t == tool)).map(|c| c.id.clone()).collect());
        for id in ids {
            self.stop(&id);
        }
    }

    pub fn stop_all(&self) {
        for (_, r) in lock(&self.running).drain() {
            r.stop.store(true, Ordering::Relaxed);
        }
        self.tell();
    }

    /// Programs of connections that haven't ended yet.
    pub fn busy(&self) -> bool {
        self.programs.load(Ordering::Relaxed) > 0
    }

    /// The app a running connection goes to, when its file is in the folder of
    /// `path` or in one above: a file saved there may run at once.
    pub(crate) fn running_beside(&self, path: &Path) -> Option<String> {
        // As they are on disk: links and capital letters would hide a match.
        let above: Vec<PathBuf> = path.ancestors().skip(1).filter_map(|a| a.canonicalize().ok()).collect();
        let list = self.with_list(|l| l.clone());
        let running = lock(&self.running);
        let beside = |c: &Connection| Path::new(&c.file).parent().and_then(|d| d.canonicalize().ok()).is_some_and(|d| above.contains(&d));
        list.into_iter().find(|c| !c.file.is_empty() && running.contains_key(&c.id) && beside(c)).map(|c| c.to)
    }

    /// Move a slider of a running script.
    pub async fn control(&self, id: &str, name: &str, value: Value) -> Result<()> {
        let c = self.get(id)?;
        let stop = lock(&self.running).get(id).map(|r| r.stop.clone()).context("this connection is off")?;
        ensure!(value.is_boolean() || value.as_f64().is_some_and(f64::is_finite), "a control takes a number");
        let state = self.hub.call(&c.to, "code_set", json!({ "key": id, "name": name, "value": value }), CALL_LIMIT).await?;
        self.show_code(id, &stop, &c, &state);
        Ok(())
    }

    /// Save `seconds` of what a running script moves, beside the script: a .glb
    /// with the animation and a .csv with every part's place and angles.
    pub async fn motion(&self, id: &str, seconds: f64) -> Result<Vec<PathBuf>> {
        let c = self.get(id)?;
        ensure!(lock(&self.running).get(id).is_some_and(|r| r.now.moving), "Start the connection first: the motion is saved while it moves");
        ensure!((0.1..=60.0).contains(&seconds), "Choose 0.1 to 60 seconds");
        let (model, table) = files::two_names(Path::new(&c.file), "-motion", "glb", "csv");
        let ((_, model_there), (_, table_there)) = (Self::paths(&model), Self::paths(&table));
        let ask = json!({ "key": id, "seconds": seconds, "fps": 30, "windows_path": model_there, "path": model, "table_windows_path": table_there, "table_path": table });
        self.hub.call(&c.to, "model_motion", ask, Duration::from_secs(120)).await.map_err(|e| anyhow::anyhow!(old_addon(&c.to, &e)))?;
        Ok(vec![model, table])
    }

    /// The two apps of a running connection that shows FreeCAD's parts in Blender.
    fn sizes_of(&self, id: &str) -> Result<Connection> {
        let c = self.get(id)?;
        ensure!(c.from == "freecad" && c.to == "blender" && c.file.is_empty(), "only a part from FreeCAD in Blender has sizes to find");
        ensure!(lock(&self.running).contains_key(id), "this connection is off");
        Ok(c)
    }

    /// Which number in FreeCAD gives the shape the user made of a copy in
    /// Blender. This only looks: `size_set` changes it, after a click.
    pub async fn size_find(&self, id: &str) -> Result<Sizes> {
        let c = self.sizes_of(id)?;
        let mut ask = self.hub.call(&c.to, "model_size_out", json!({ "key": id }), CALL_LIMIT).await.map_err(|e| anyhow::anyhow!(old_addon(&c.to, &e)))?;
        let per_unit = ask["per_unit"].as_f64().filter(|n| n.is_finite() && *n > 0.0).unwrap_or(1.0);
        ask["scale"] = json!(scale(ask["unit"].as_str().unwrap_or_default(), unit_of(&c.from))? * per_unit);
        ask["key"] = json!(id);
        let part = ask["part"].clone();
        let mut got = self.hub.call(&c.from, "model_size_find", ask, CALL_LIMIT).await.map_err(|e| anyhow::anyhow!(old_addon(&c.from, &e)))?;
        got["part"] = part;
        Ok(serde_json::from_value(got)?)
    }

    /// The user said yes to one of them: FreeCAD builds the part again, and it
    /// comes back over the connection.
    pub async fn size_set(&self, id: &str, part: &str, size: &Size) -> Result<()> {
        let c = self.sizes_of(id)?;
        ensure!(size.value.is_finite(), "a size takes a number");
        let ask = json!({ "key": id, "part": part, "name": size.name, "was": size.was, "value": size.value, "unit": size.unit });
        self.hub.call(&c.from, "model_size_set", ask, CALL_LIMIT).await?;
        self.look_now();
        self.hub.call(&c.to, "model_size_done", json!({ "key": id, "part": part }), CALL_LIMIT).await.map(|_| ())
    }

    pub(crate) fn look_now(&self) {
        self.changed.notify_waiters();
    }

    /*──────────────── The kinds of work ────────────────*/

    fn paths(path: &Path) -> (String, String) {
        (path.to_string_lossy().to_string(), if cfg!(windows) { path.to_string_lossy().to_string() } else { files::windows_path(path) })
    }

    fn waiting(&self, tool: &str) -> String {
        if self.hub.keyless(tool) { older(tool) } else { format!("Waiting for {} to open", name(tool)) }
    }

    async fn code(&self, c: &Connection, stop: &Arc<AtomicBool>) {
        let path = PathBuf::from(&c.file);
        let mut saved = Saved::new(&path);
        let mut link = None; // which start of the app has the script
        let mut asked = Instant::now();
        let mut beside = Instant::now();
        let mut only_it = false; // not the files beside the script this time
        let mut took = Duration::ZERO; // a big folder is looked through less often
        while !stop.load(Ordering::Relaxed) {
            let mut pause = LOOK_EVERY;
            let live = self.hub.live(&c.to).map(|l| l.conn);
            if live.is_none() {
                link = None;
                self.say(&c.id, stop, "waiting", self.waiting(&c.to));
            } else {
                let begun = Instant::now();
                let look = saved.look(only_it).await;
                if stop.load(Ordering::Relaxed) {
                    break; // the look takes a while
                }
                if !only_it {
                    beside = Instant::now();
                    took = begun.elapsed();
                }
                // A change is looked at a second time in the same way.
                if look != Look::Changing {
                    only_it = beside.elapsed() < LOOK_BESIDE.max(took * 5);
                } else {
                    pause = LOOK_AGAIN;
                }
                if look == Look::Missing {
                    self.say(&c.id, stop, "waiting", "Waiting for the file to be saved");
                    tokio::time::sleep(LOOK_EVERY).await;
                    continue;
                }
                if look == Look::Saved || link != live {
                    link = live;
                    self.send_code(c, stop, &path).await;
                    saved.after_run(true).await;
                } else if link.is_some() && asked.elapsed() >= ASK_EVERY {
                    asked = Instant::now();
                    match self.hub.call(&c.to, "code_state", json!({ "key": c.id }), CALL_LIMIT).await {
                        // The app was started again so quickly that nobody noticed.
                        Ok(s) if s["loaded"] == json!(false) => link = None,
                        Ok(s) => self.show_code(&c.id, stop, c, &s),
                        Err(_) => {}
                    }
                }
            }
            tokio::time::sleep(pause).await;
        }
        // Not when it was started again meanwhile: the same script is running then.
        if self.hub.live(&c.to).is_some() && !lock(&self.running).contains_key(&c.id) {
            let _ = self.hub.call(&c.to, "code_stop", json!({ "key": c.id }), CALL_LIMIT).await;
        }
    }

    /// Send a save to the app, and say "working" only when it takes a while.
    async fn give(&self, c: &Connection, stop: &Arc<AtomicBool>, command: &str, what: Value) -> Result<Value> {
        let mut call = std::pin::pin!(self.hub.call(&c.to, command, what, CALL_LIMIT));
        if let Ok(done) = tokio::time::timeout(SHOW_WORKING, &mut call).await {
            return done;
        }
        self.set(&c.id, stop, |n| n.state = "working");
        call.await
    }

    async fn send_code(&self, c: &Connection, stop: &Arc<AtomicBool>, path: &Path) {
        let source = std::fs::metadata(path).map_err(anyhow::Error::from).and_then(|m| {
            ensure!(m.len() <= MAX_SCRIPT, "this script is over 2 MB");
            Ok(std::fs::read_to_string(path)?)
        });
        let source = match source {
            Ok(s) => s.trim_start_matches('\u{feff}').to_string(),
            Err(e) => return self.say(&c.id, stop, "error", format!("Couldn't read the file: {e}")),
        };
        let (own, windows) = Self::paths(path);
        let sent = self.give(c, stop, "code_run", json!({ "key": c.id, "source": source, "path": own, "windows_path": windows })).await;
        match sent {
            Ok(state) => {
                self.set(&c.id, stop, |n| {
                    n.count += 1;
                    n.output.clear();
                });
                self.show_code(&c.id, stop, c, &state);
            }
            Err(e) => self.say(&c.id, stop, "error", old_addon(&c.to, &e)),
        }
    }

    fn show_code(&self, id: &str, stop: &Arc<AtomicBool>, c: &Connection, state: &Value) {
        let file = Path::new(&c.file).file_name().unwrap_or_default().to_string_lossy().to_string();
        let error = state["error"].as_object().map(|e| {
            let line = e["line"].as_u64().map(|l| format!("line {l}: ")).unwrap_or_default();
            let kept = if e.get("kept") == Some(&json!(true)) { ". The version before it is still running" } else { "" };
            format!("{file}, {line}{}{kept}", e["text"].as_str().unwrap_or("error"))
        });
        self.set(id, stop, |n| {
            if let Some(out) = state["out"].as_str() {
                n.output.push_str(out);
            }
            n.controls = state["controls"].clone();
            n.moving = state["running"] == json!(true);
            (n.state, n.message) = match error {
                Some(e) => ("error", e),
                None if state["running"] == json!(true) => ("live", format!("Running in {}", name(&c.to))),
                None => ("live", format!("Up to date in {}", name(&c.to))),
            };
        });
    }

    async fn model(&self, c: &Connection, stop: &Arc<AtomicBool>) {
        let mut names = if c.parts.is_empty() { Value::Null } else { json!(c.parts) };
        let mut sig = Value::Null;
        let mut first = true; // the apps then take the document in front
        let mut link = None;
        while !stop.load(Ordering::Relaxed) {
            let begun = Instant::now();
            let mut moved = false;
            let (a, b) = (self.hub.live(&c.from).map(|l| l.conn), self.hub.live(&c.to).map(|l| l.conn));
            if a.is_none() || b.is_none() {
                self.say(&c.id, stop, "waiting", self.waiting(if a.is_none() { &c.from } else { &c.to }));
                link = None;
            } else {
                if link != b {
                    (link, sig) = (b, Value::Null); // opened again: send everything
                }
                match self.send_parts(c, stop, &names, &sig, first).await {
                    Ok((n, s)) => {
                        first = false;
                        moved = s != sig;
                        if n != names {
                            let list: Vec<String> = serde_json::from_value(n.clone()).unwrap_or_default();
                            self.update(&c.id, |c| c.parts = list);
                        }
                        (names, sig) = (n, s);
                    }
                    Err(e) => self.say(&c.id, stop, "error", e.to_string()),
                }
            }
            // A big model takes its app a moment: leave it time to work, less
            // while the parts move, or they would do it in jerks.
            let pause = if moved { begun.elapsed() / 2 } else { ASK_PARTS.max(begun.elapsed().saturating_sub(ANSWER) * 3) };
            let _ = tokio::time::timeout(pause, self.changed.notified()).await;
        }
    }

    async fn exact(&self, c: &Connection, stop: &Arc<AtomicBool>) {
        let mut names = if c.parts.is_empty() { Value::Null } else { json!(c.parts) };
        let (mut sig, mut document) = (Value::Null, None);
        let mut link = None;
        // How long the last writing took. Parts that are quick go at once, others
        // have to stand still for as long, or FreeCAD would stutter while they move.
        let mut took: Option<Duration> = None;
        while !stop.load(Ordering::Relaxed) {
            let begun = Instant::now();
            let mut pause = ASK_PARTS;
            let live = self.hub.live(&c.from).map(|l| l.conn);
            if live.is_none() {
                link = None;
                self.say(&c.id, stop, "waiting", self.waiting(&c.from));
            } else {
                if link != live {
                    (sig, document) = (Value::Null, None); // it then takes the document in front
                }
                match self.send_step(c, stop, &names, &sig, document.as_deref(), took.is_some_and(|t| t < ANSWER * 2)).await {
                    Ok((n, s, d, wait)) => {
                        link = live;
                        if wait {
                            pause = took.unwrap_or_default().max(LOOK_AGAIN);
                        } else if s != sig {
                            took = Some(begun.elapsed());
                        }
                        if n != names {
                            let list: Vec<String> = serde_json::from_value(n.clone()).unwrap_or_default();
                            self.update(&c.id, |c| c.parts = list);
                        }
                        (names, sig, document) = (n, s, Some(d));
                    }
                    Err(e) => {
                        pause = Duration::from_secs(1); // a file that is in use, or a document that isn't saved
                        self.say(&c.id, stop, "error", old_addon(&c.from, &e));
                    }
                }
            }
            let _ = tokio::time::timeout(pause.max(begun.elapsed().saturating_sub(ANSWER) * 3), self.changed.notified()).await;
        }
    }

    /// One look at the parts, written into the STEP file of `document` if they
    /// changed. Only a file this connection made for that document is replaced.
    async fn send_step(&self, c: &Connection, stop: &Arc<AtomicBool>, names: &Value, sig: &Value, document: Option<&Path>, quick: bool) -> Result<(Value, Value, PathBuf, bool)> {
        let made = self.get(&c.id)?.made.filter(|m| document.is_some_and(|d| files::named_after(&m.path, d)));
        // One that somebody changed gets a new one beside it, but only when the parts change.
        let gone = !made.as_ref().is_some_and(|m| m.path.is_file());
        let own = made.and_then(|m| m.untouched());
        let new = own.is_none();
        let to = document.map(|d| files::Writing::to(own, d, "step"));
        let mut ask = json!({ "key": c.id, "names": names, "all": c.all, "sig": if gone { &Value::Null } else { sig }, "first": document.is_none(), "new": new, "quick": quick });
        if let Some(to) = &to {
            let (own, windows) = Self::paths(&to.0);
            (ask["path"], ask["windows_path"]) = (json!(own), json!(windows));
        }
        let got = self.hub.call(&c.from, "model_step", ask, CALL_LIMIT).await?;
        // It decides where Taricha writes: only beside a document in a folder that is there.
        let document = PathBuf::from(own_path(got["file"].as_str().unwrap_or_default()));
        ensure!(document.is_absolute() && document.file_name().is_some() && document.parent().is_some_and(Path::is_dir), "FreeCAD didn't say where its document is");
        let wait = got.get("wait") == Some(&json!(true));
        let same = got.get("same") == Some(&json!(true));
        if let Some(to) = to.filter(|_| !wait && !(same && new)) {
            if !same {
                let mark = Made::of(&to.0).context("The STEP file isn't where FreeCAD wrote it")?;
                self.update(&c.id, |c| c.made = Some(mark));
                self.set(&c.id, stop, |n| n.count += 1);
            }
            let file = to.0.file_name().unwrap_or_default().to_string_lossy().to_string();
            self.say(&c.id, stop, "live", format!("{file} is up to date, beside your FreeCAD document. Open it in {}", name(&c.to)));
        }
        Ok((got["names"].clone(), got["sig"].clone(), document, wait))
    }

    async fn send_parts(&self, c: &Connection, stop: &Arc<AtomicBool>, names: &Value, sig: &Value, first: bool) -> Result<(Value, Value)> {
        let ask = json!({ "key": c.id, "names": names, "all": c.all, "sig": sig, "first": first });
        let got = self.hub.call(&c.from, "model_out", ask, CALL_LIMIT).await.map_err(|e| anyhow::anyhow!(old_addon(&c.from, &e)))?;
        let result = (got["names"].clone(), got["sig"].clone());
        if got.get("same") == Some(&json!(true)) {
            self.set(&c.id, stop, |n| {
                n.moving = false;
                if n.state != "live" {
                    n.state = "live";
                    n.message = format!("Up to date with {}", name(&c.from));
                }
            });
            return Ok(result);
        }
        if stop.load(Ordering::Relaxed) {
            return Ok(result); // or parts would come back after save() took them out
        }
        let per_unit = got["per_unit"].as_f64().filter(|n| n.is_finite() && *n > 0.0).unwrap_or(1.0);
        let scale = scale(got["unit"].as_str().unwrap_or_default(), unit_of(&c.to))? * per_unit;
        let give = json!({ "key": c.id, "first": first, "from": name(&c.from), "scale": scale, "objects": got["objects"] });
        let count = got["objects"].as_array().map(Vec::len).unwrap_or(0);
        self.hub.call(&c.to, "model_in", give, CALL_LIMIT).await.map_err(|e| anyhow::anyhow!(old_addon(&c.to, &e)))?;
        self.set(&c.id, stop, |n| {
            n.count += 1;
            n.state = "live";
            n.moving = true;
            n.message = format!("Following {count} part{} from {}", if count == 1 { "" } else { "s" }, name(&c.from));
        });
        Ok(result)
    }

    async fn read(&self, c: &Connection, stop: &Arc<AtomicBool>) {
        let path = PathBuf::from(&c.file);
        let mut saved = Saved::new(&path);
        let mut link = None;
        while !stop.load(Ordering::Relaxed) {
            let mut pause = LOOK_EVERY;
            let live = self.hub.live(&c.to).map(|l| l.conn);
            if live.is_none() {
                link = None;
                self.say(&c.id, stop, "waiting", self.waiting(&c.to));
            } else {
                let look = saved.look(false).await;
                if stop.load(Ordering::Relaxed) {
                    break; // the look takes a while
                }
                match look {
                    Look::Changing => pause = QUIET,
                    Look::Missing => self.say(&c.id, stop, "waiting", "Waiting for the file to be saved"),
                    Look::Saved => {
                        link = live;
                        self.send_file(c, stop, &path).await;
                    }
                    Look::Same if link != live => {
                        link = live;
                        self.send_file(c, stop, &path).await;
                    }
                    _ => {}
                }
            }
            tokio::time::sleep(pause).await;
        }
    }

    async fn send_file(&self, c: &Connection, stop: &Arc<AtomicBool>, path: &Path) {
        let (own, windows) = Self::paths(path);
        let unit = if c.unit.is_empty() { "mm" } else { &c.unit };
        // The reader of every other format sets the size and what is up by itself.
        let no_unit = NO_UNIT.contains(&ending(path).as_str());
        let up = if no_unit { c.up.as_str() } else { "" };
        let factor = if no_unit { scale(unit, unit_of(&c.to)) } else { Ok(1.0) };
        let sent = match factor {
            Ok(f) => self.give(c, stop, "file_in", json!({ "key": c.id, "path": own, "windows_path": windows, "scale": f, "up": up })).await,
            Err(e) => Err(e),
        };
        let file = path.file_name().unwrap_or_default().to_string_lossy().to_string();
        match sent {
            Ok(_) => self.set(&c.id, stop, |n| {
                n.count += 1;
                n.state = "live";
                n.message = format!("{} shows the latest {file}", name(&c.to));
            }),
            Err(e) => self.say(&c.id, stop, "error", old_addon(&c.to, &e)),
        }
    }

    async fn run(self: &Arc<Self>, c: &Connection, stop: &Arc<AtomicBool>, work: &Step) {
        let path = PathBuf::from(&c.file);
        let mut saved = Saved::new(&path);
        // (its stop flag, the task) of the program that is running
        let mut now: Option<(Arc<AtomicBool>, tokio::task::JoinHandle<Result<files::RunReport>>)> = None;
        let mut resend: Option<(PathBuf, Option<u64>)> = None; // what went to a live app, and to which start of it
        let mut beside = Instant::now();
        let mut only_it = false; // not the files beside it this time
        let mut took = Duration::ZERO; // a big folder is looked through less often
        while !stop.load(Ordering::Relaxed) {
            if now.as_ref().is_some_and(|(_, t)| t.is_finished()) {
                let (_, task) = now.take().unwrap();
                saved.after_run(false).await;
                let done = task.await.map_err(anyhow::Error::from).and_then(|r| r);
                resend = self.after(c, stop, work, done).await;
            }
            let begun = Instant::now();
            let look = saved.look(only_it || now.is_some()).await;
            if stop.load(Ordering::Relaxed) {
                break; // the look takes a while
            }
            if !only_it {
                beside = Instant::now();
                took = begun.elapsed();
            }
            // A change is looked at a second time in the same way.
            if look != Look::Changing {
                only_it = beside.elapsed() < LOOK_BESIDE.max(took * 10);
            }
            match look {
                Look::Missing if now.is_none() => self.say(&c.id, stop, "waiting", "Waiting for the file to be saved"),
                Look::Saved => {
                    if let Some((flag, task)) = now.take() {
                        flag.store(true, Ordering::Relaxed);
                        self.note_made(c, task.await);
                    }
                    let (Step::Run(id) | Step::RunThen(id, ..)) = work else { return };
                    now = Some(self.launch(c, stop, *id, &path));
                }
                // The other app was closed and opened again.
                Look::Same if now.is_none() => {
                    if let Some((file, seen)) = &resend {
                        let live = self.hub.live(&c.to).map(|l| l.conn);
                        if live != *seen {
                            if live.is_some() {
                                self.send_file(c, stop, &file.clone()).await;
                            } else {
                                self.say(&c.id, stop, "waiting", self.waiting(&c.to));
                            }
                            resend = Some((file.clone(), live));
                        }
                    }
                }
                _ => {}
            }
            tokio::time::sleep(if look == Look::Changing { LOOK_AGAIN } else { LOOK_EVERY }).await;
        }
        if let Some((flag, task)) = now {
            flag.store(true, Ordering::Relaxed);
            self.note_made(c, task.await);
        }
    }

    /// A stopped run may have begun its file: the next one replaces that.
    fn note_made(&self, c: &Connection, done: Result<Result<files::RunReport>, tokio::task::JoinError>) {
        if let Some(made) = done.ok().and_then(|r| r.ok()).and_then(|r| r.made).and_then(|p| Made::of(&p)) {
            self.update(&c.id, |c| c.made = Some(made));
        }
    }

    fn launch(self: &Arc<Self>, c: &Connection, stop: &Arc<AtomicBool>, run: usize, path: &Path) -> (Arc<AtomicBool>, tokio::task::JoinHandle<Result<files::RunReport>>) {
        let what = name(files::run_tool(run));
        self.set(&c.id, stop, |n| {
            n.state = "working";
            n.message = format!("Running in {what}");
            n.output.clear();
            n.count += 1;
        });
        let flag = Arc::new(AtomicBool::new(false));
        let made = self.get(&c.id).ok().and_then(|c| c.made);
        let (me, id, stop, end, path) = (self.clone(), c.id.clone(), stop.clone(), flag.clone(), path.to_path_buf());
        self.programs.fetch_add(1, Ordering::Relaxed);
        let task = tokio::task::spawn_blocking(move || {
            let shown = |out: &str| me.set(&id, &stop, |n| n.output = out.to_string());
            let made = made.and_then(|m| m.untouched());
            let r = files::run_again(run, &path, &end, made, &shown);
            me.programs.fetch_sub(1, Ordering::Relaxed);
            r
        });
        (flag, task)
    }

    /// A program ended: show how, and pass on the file it made.
    async fn after(self: &Arc<Self>, c: &Connection, stop: &Arc<AtomicBool>, work: &Step, done: Result<files::RunReport>) -> Option<(PathBuf, Option<u64>)> {
        let report = match done {
            Ok(r) => r,
            Err(e) => {
                self.say(&c.id, stop, "error", format!("{e:#}"));
                return None;
            }
        };
        let tool = name(report.tool);
        self.set(&c.id, stop, |n| {
            n.output = printed(&report);
            let code = report.exit_code.filter(|_| !report.ok).map(|c| format!(" (exit code {c})")).unwrap_or_default();
            n.state = if report.ok { "live" } else { "error" };
            n.message = format!("{tool} {}{code} after {:.1} s. Save the file to run it again", report.outcome, report.seconds);
        });
        let made = report.made?;
        let mark = Made::of(&made)?;
        self.update(&c.id, |c| c.made = Some(mark));
        let Step::RunThen(_, _, next) = work else { return None };
        if !report.ok {
            return None;
        }
        match &**next {
            Step::Read => {
                let live = self.hub.live(&c.to).map(|l| l.conn);
                if live.is_some() {
                    self.send_file(c, stop, &made).await;
                } else {
                    self.say(&c.id, stop, "waiting", self.waiting(&c.to));
                }
                Some((made, live))
            }
            Step::Run(id) => {
                // The second program's own file keeps its free name: `made` is the first one's.
                let (flag, mut task) = self.launch_next(c, stop, *id, &made);
                let done = loop {
                    if stop.load(Ordering::Relaxed) {
                        flag.store(true, Ordering::Relaxed);
                    }
                    if let Ok(done) = tokio::time::timeout(Duration::from_millis(200), &mut task).await {
                        break done;
                    }
                };
                match done.map_err(anyhow::Error::from).and_then(|r| r) {
                    Ok(r) => self.set(&c.id, stop, |n| {
                        n.output = printed(&r);
                        n.state = if r.ok { "live" } else { "error" };
                        let into = r.made.as_ref().and_then(|p| p.file_name()).map(|f| format!(", made {}", f.to_string_lossy())).unwrap_or_default();
                        n.message = format!("{} {}{into}", name(r.tool), r.outcome);
                    }),
                    Err(e) => self.say(&c.id, stop, "error", format!("{e:#}")),
                }
                None
            }
            _ => None,
        }
    }

    fn launch_next(self: &Arc<Self>, c: &Connection, stop: &Arc<AtomicBool>, run: usize, path: &Path) -> (Arc<AtomicBool>, tokio::task::JoinHandle<Result<files::RunReport>>) {
        let what = name(files::run_tool(run));
        self.say(&c.id, stop, "working", format!("Running in {what}"));
        let flag = Arc::new(AtomicBool::new(false));
        let (me, end, path) = (self.clone(), flag.clone(), path.to_path_buf());
        // It may replace its own earlier file while Taricha stays open.
        let key = path.with_extension("next");
        let made = lock(&NEXT_MADE).as_ref().and_then(|m| m.get(&key).cloned()).and_then(|m| m.untouched());
        self.programs.fetch_add(1, Ordering::Relaxed);
        let task = tokio::task::spawn_blocking(move || {
            let r = files::run_again(run, &path, &end, made, &|_| {});
            if let Some(p) = r.as_ref().ok().and_then(|r| r.made.as_deref()).and_then(Made::of) {
                lock(&NEXT_MADE).get_or_insert_with(HashMap::new).insert(key, p);
            }
            me.programs.fetch_sub(1, Ordering::Relaxed);
            r
        });
        (flag, task)
    }
}

fn printed(r: &files::RunReport) -> String {
    [r.stdout.trim_end(), r.stderr.trim_end()].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join("\n")
}

/// What the second program of a chain made, by the file it was made from.
static NEXT_MADE: Mutex<Option<HashMap<PathBuf, Made>>> = Mutex::new(None);

/// An app that was already open still runs the add-on it started with.
pub(crate) fn old_addon(tool: &str, e: &anyhow::Error) -> String {
    let text = e.to_string();
    if text.contains("has no command") {
        return older(tool);
    }
    text
}

fn older(tool: &str) -> String {
    let n = name(tool);
    format!("{n} is still using an older add-on. Close {n} and open it from Taricha once")
}

/// A script to start from, for apps that have one. Never replaces a file.
pub fn example(tool: &str, folder: &Path) -> Result<PathBuf> {
    let text = match tool {
        "blender" => include_str!("../../../bridges/shared/examples/robot_arm_blender.py"),
        "freecad" => include_str!("../../../bridges/shared/examples/robot_arm_freecad.py"),
        _ => bail!("There is no example for {} yet", name(tool)),
    };
    ensure!(folder.is_absolute() && folder.is_dir(), "Open a folder first: {} isn't one", folder.display());
    for n in 0..100 {
        let more = if n == 0 { String::new() } else { format!("_{}", n + 1) };
        let path = folder.join(format!("robot_arm_{tool}{more}.py"));
        match std::fs::OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(mut f) => {
                std::io::Write::write_all(&mut f, text.as_bytes())?;
                return Ok(path);
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e).with_context(|| format!("couldn't write in {}", folder.display())),
        }
    }
    bail!("There are already many examples in this folder")
}

/// The tools whose window the connection needs.
pub fn live_tools(c: &Connection) -> Vec<String> {
    let model = c.file.is_empty().then(|| c.from.clone());
    model.into_iter().chain([c.to.clone()]).filter(|t| links::link_of(t) == links::Link::Live).collect()
}

#[cfg(test)]
mod tests;
