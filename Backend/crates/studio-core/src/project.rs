//! The user's project folder: make, copy, rename and delete files, search in
//! them, pack them. Only the page calls this, on the user's click (a new file
//! of the AI comes here after a click on Allow, see agent.rs): no other AI or
//! bridge message gets here. Everything that changes stays inside the folder
//! open in the Explorer (`root`), and nothing replaces a file that is there.

use anyhow::{bail, ensure, Context, Result};
use serde::Serialize;
use std::io::{BufWriter, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::{connect::lock, files, par_map};

/*──────────────── What may be changed ────────────────*/

/// A name that works on Windows, macOS and Linux.
fn good_name(name: &str) -> Result<&str> {
    let n = name.trim();
    ensure!(!n.is_empty(), "Type a name first");
    ensure!(n != "." && n != ".." && n.chars().count() <= 200, "That name can't be used");
    if let Some(c) = n.chars().find(|c| c.is_control() || "/\\:*?\"<>|".contains(*c)) {
        bail!("A name can't have {} in it", if c.is_control() { "a line break".into() } else { c.to_string() });
    }
    ensure!(!n.ends_with('.'), "A name can't end with a dot");
    let stem = n.split('.').next().unwrap_or_default().trim().to_uppercase();
    let taken = ["CON", "PRN", "AUX", "NUL"].contains(&stem.as_str())
        || (stem.len() == 4 && (stem.starts_with("COM") || stem.starts_with("LPT")) && stem.ends_with(|c: char| c.is_ascii_digit()));
    ensure!(!taken, "Windows keeps the name {stem} for itself");
    Ok(n)
}

/// The open folder. The top of a drive is too much to work in by accident.
fn open_root(root: &str) -> Result<PathBuf> {
    let real = Path::new(root).canonicalize().with_context(|| format!("{root} isn't there any more"))?;
    ensure!(real.is_dir(), "{root} isn't a folder");
    let deep = real.components().filter(|c| matches!(c, std::path::Component::Normal(_))).count();
    let least = if real.starts_with("/mnt") { 3 } else { 1 }; // /mnt/c/...
    ensure!(deep >= least, "Open your project folder first. Taricha doesn't change files at the top of a drive");
    Ok(real)
}

/// `path` as given, once its folder is known to be inside the open one.
pub(crate) fn inside(root: &str, path: &str) -> Result<PathBuf> {
    let real = open_root(root)?;
    let p = Path::new(path);
    let (Some(folder), Some(_)) = (p.parent(), p.file_name()) else { bail!("{path} can't be changed") };
    let folder = folder.canonicalize().with_context(|| format!("{path} isn't there any more"))?;
    ensure!(folder.starts_with(&real), "That is outside the folder open in the Explorer");
    ensure!(p.symlink_metadata().is_ok(), "{} isn't there any more", name_of(p));
    Ok(p.to_path_buf())
}

/// The same for a file that is read or written. A link that came with the
/// project may lead to any other file of the user.
pub(crate) fn real_file(root: &str, path: &str) -> Result<PathBuf> {
    let p = inside(root, path)?;
    ensure!(!p.is_symlink(), "{} is a link to another file. Open that file itself", name_of(&p));
    Ok(p)
}

/// A path inside the open folder where nothing is yet.
fn new_place(root: &str, path: &str) -> Result<PathBuf> {
    let p = Path::new(path);
    let folder = folder_inside(root, &p.parent().context("no folder")?.to_string_lossy())?;
    let to = folder.join(good_name(&name_of(p))?);
    ensure!(!there(&to), "{} is there already", name_of(p));
    Ok(to)
}

fn folder_inside(root: &str, folder: &str) -> Result<PathBuf> {
    let real = open_root(root)?;
    let f = Path::new(folder).canonicalize().with_context(|| format!("{folder} isn't there any more"))?;
    ensure!(f.is_dir() && f.starts_with(&real), "That is outside the folder open in the Explorer");
    Ok(PathBuf::from(folder))
}

pub(crate) fn name_of(p: &Path) -> String {
    p.file_name().unwrap_or_default().to_string_lossy().to_string()
}

pub(crate) fn there(p: &Path) -> bool {
    p.symlink_metadata().is_ok()
}

/// `part.stl`, or `part (2).stl` when that is taken.
pub(crate) fn free(folder: &Path, name: &str) -> PathBuf {
    let first = folder.join(name);
    if !there(&first) {
        return first;
    }
    let (stem, end) = match name.rfind('.').filter(|i| *i > 0 && !first.is_dir()) {
        Some(i) => name.split_at(i),
        None => (name, ""),
    };
    (2..).map(|n| folder.join(format!("{stem} ({n}){end}"))).find(|p| !there(p)).expect("a free number")
}

/*──────────────── New files and folders ────────────────*/

struct Starter {
    id: &'static str,
    /// The app it is for: a bridge id.
    app: &'static str,
    label: &'static str,
    file: &'static str,
    text: &'static str,
}

macro_rules! starter {
    ($id:literal, $app:literal, $label:literal, $file:literal) => {
        Starter { id: $id, app: $app, label: $label, file: $file, text: include_str!(concat!("../../../templates/", $file)) }
    };
}

const STARTERS: &[Starter] = &[
    starter!("cube", "blender", "A cube that turns", "spinning_cube.py"),
    Starter { id: "arm-blender", app: "blender", label: "A robot arm that moves", file: "robot_arm_blender.py", text: include_str!("../../../bridges/shared/examples/robot_arm_blender.py") },
    Starter { id: "arm-freecad", app: "freecad", label: "A robot arm made of solid parts", file: "robot_arm_freecad.py", text: include_str!("../../../bridges/shared/examples/robot_arm_freecad.py") },
    starter!("outline", "kicad", "A board outline", "kicad_outline.py"),
    starter!("layer", "krita", "A layer with one colour", "krita_layer.py"),
    starter!("points", "qgis", "Places on a map", "qgis_points.py"),
    starter!("swing", "python", "A swing, with a table for a graph", "swing.py"),
    starter!("box", "openscad", "A box with a lid", "box_with_lid.scad"),
    starter!("ball", "octave", "A bouncing ball (MATLAB too)", "bouncing_ball.m"),
    starter!("cooling", "scilab", "A cup of tea that cools down", "cooling.sce"),
    starter!("filter", "ngspice", "A low-pass filter", "low_pass.cir"),
    starter!("heating", "openmodelica", "Water that warms up", "Heating.mo"),
    starter!("block", "calculix", "A steel block under a load", "block.inp"),
    starter!("truss", "opensees", "Two bars that carry a load", "truss.tcl"),
    starter!("melt", "lammps", "A crystal that melts", "melt.lmp"),
    starter!("talker", "ros2", "Two nodes that talk", "talker.launch.py"),
    starter!("sign", "inkscape", "A sign with text", "sign.svg"),
    starter!("table", "", "A table for a graph", "table.csv"),
];

#[derive(Debug, Serialize)]
pub struct StarterInfo {
    pub id: &'static str,
    pub app: &'static str,
    pub label: &'static str,
    pub file: &'static str,
}

pub fn starters() -> Vec<StarterInfo> {
    STARTERS.iter().map(|s| StarterInfo { id: s.id, app: s.app, label: s.label, file: s.file }).collect()
}

/// A new file: empty, or from a starter (which adds its ending when the name has none).
pub fn new_file(root: &str, folder: &str, name: &str, starter: &str) -> Result<PathBuf> {
    let folder = folder_inside(root, folder)?;
    let mut name = good_name(name)?.to_string();
    let mut text = "";
    if !starter.is_empty() {
        let s = STARTERS.iter().find(|s| s.id == starter).context("There is no such starter")?;
        let end = &s.file[s.file.find('.').unwrap_or(0)..];
        if !name.to_lowercase().ends_with(end) {
            name = format!("{}{end}", name.strip_suffix(".py").unwrap_or(&name));
        }
        text = s.text;
    }
    let path = folder.join(&name);
    let mut f = match std::fs::OpenOptions::new().write(true).create_new(true).open(&path) {
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => bail!("{name} is there already. Choose another name"),
        r => r.with_context(|| format!("Couldn't make {name}"))?,
    };
    f.write_all(text.as_bytes())?;
    Ok(path)
}

pub fn new_folder(root: &str, folder: &str, name: &str) -> Result<PathBuf> {
    let path = folder_inside(root, folder)?.join(good_name(name)?);
    make_folder(&path)?;
    Ok(path)
}

fn make_folder(path: &Path) -> Result<()> {
    match std::fs::create_dir(path) {
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => bail!("{} is there already. Choose another name", name_of(path)),
        r => r.with_context(|| format!("Couldn't make {}", name_of(path))),
    }
}

/// A project: a folder in `parent` with a place for each kind of file.
pub fn new_project(parent: &str, name: &str) -> Result<PathBuf> {
    open_root(parent)?;
    let path = Path::new(parent).join(good_name(name)?);
    make_folder(&path)?;
    for part in ["models", "code", "drawings", "exports"] {
        std::fs::create_dir(path.join(part))?;
    }
    Ok(path)
}

/*──────────────── Copy and rename ────────────────*/

/// Copy a file, or a folder with all that is in it. Links are left out. `to` is free.
fn copy(from: &Path, to: &Path) -> Result<()> {
    let result = copy_all(from, to);
    if result.is_err() {
        // Half a copy is worse than none. `to` didn't exist before.
        let _ = if to.is_dir() { std::fs::remove_dir_all(to) } else { std::fs::remove_file(to) };
    }
    result.with_context(|| format!("Couldn't copy {}", name_of(from)))
}

/// In pieces of 4 MB, four at a time: through WSL that is much faster than
/// one small piece after the other.
fn copy_file(from: &Path, to: &Path) -> Result<()> {
    const PIECE: u64 = 4 << 20;
    let size = from.metadata()?.len();
    let target = std::fs::OpenOptions::new().write(true).create_new(true).open(to)?;
    drop(target);
    let pieces: Vec<u64> = (0..size.div_ceil(PIECE)).collect();
    let mut done = 0;
    for some in pieces.chunks(4) {
        for r in par_map(some.to_vec(), |i| -> Result<u64> {
            let (mut a, mut b) = (std::fs::File::open(from)?, std::fs::OpenOptions::new().write(true).open(to)?);
            a.seek(SeekFrom::Start(i * PIECE))?;
            b.seek(SeekFrom::Start(i * PIECE))?;
            let mut buf = Vec::with_capacity(PIECE.min(size - i * PIECE) as usize);
            a.take(PIECE).read_to_end(&mut buf)?;
            b.write_all(&buf)?;
            Ok(buf.len() as u64)
        }) {
            done += r?;
        }
    }
    ensure!(done == size, "it changed while it was copied");
    Ok(())
}

fn copy_all(from: &Path, to: &Path) -> Result<()> {
    if !from.is_dir() {
        copy_file(from, to)?;
        return Ok(());
    }
    std::fs::create_dir(to)?;
    let mut level = vec![(from.to_path_buf(), to.to_path_buf())];
    while !level.is_empty() {
        let mut next = Vec::new();
        let mut copies = Vec::new();
        for (a, b) in level {
            for e in std::fs::read_dir(&a)? {
                let e = e?;
                let kind = e.file_type()?;
                let target = b.join(e.file_name());
                if kind.is_dir() {
                    std::fs::create_dir(&target)?;
                    next.push((e.path(), target));
                } else if kind.is_file() {
                    copies.push((e.path(), target));
                }
            }
        }
        for r in par_map(copies, |(a, b)| copy_file(&a, &b)) {
            r?;
        }
        level = next;
    }
    Ok(())
}

/// Copy files or folders from anywhere into a folder of the project.
pub fn add(root: &str, folder: &str, sources: &[String]) -> Result<Vec<PathBuf>> {
    let folder = folder_inside(root, folder)?;
    let real = folder.canonicalize()?;
    let mut out = Vec::new();
    for s in sources {
        let from = std::path::absolute(crate::connect::own_path(s))?;
        ensure!(from.exists() && from.file_name().is_some(), "{} isn't there any more", from.display());
        ensure!(!from.is_dir() || !real.starts_with(from.canonicalize()?), "{} can't be copied into itself", name_of(&from));
        let to = free(&folder, &name_of(&from));
        copy(&from, &to)?;
        out.push(to);
    }
    Ok(out)
}

pub fn duplicate(root: &str, path: &str) -> Result<PathBuf> {
    let from = inside(root, path)?;
    let to = free(from.parent().context("no folder")?, &name_of(&from));
    copy(&from, &to)?;
    Ok(to)
}

pub fn rename(root: &str, path: &str, name: &str) -> Result<PathBuf> {
    let from = inside(root, path)?;
    let name = good_name(name)?;
    let to = from.with_file_name(name);
    // With other capital letters Windows finds the same file: then the folder
    // has no second one of exactly that name.
    let same = name.to_lowercase() == name_of(&from).to_lowercase()
        && !std::fs::read_dir(from.parent().context("no folder")?)?.flatten().any(|e| e.file_name() == name);
    ensure!(same || !there(&to), "{name} is there already. Choose another name");
    std::fs::rename(&from, &to).with_context(|| format!("Couldn't rename {}. Is it open in an app?", name_of(&from)))?;
    crate::versions::moved(&from, &to);
    Ok(to)
}

/// To exactly this place, which must be free.
pub fn move_to(root: &str, path: &str, to: &str) -> Result<PathBuf> {
    let from = inside(root, path)?;
    let to = new_place(root, to)?;
    ensure!(!from.is_dir() || !to.parent().context("no folder")?.canonicalize()?.starts_with(from.canonicalize()?), "{} can't go into itself", name_of(&from));
    std::fs::rename(&from, &to).with_context(|| format!("Couldn't move {}. Is it open in an app?", name_of(&from)))?;
    crate::versions::moved(&from, &to);
    Ok(to)
}

/// Into another folder of the project, with a free name.
pub fn move_into(root: &str, folder: &str, path: &str) -> Result<PathBuf> {
    let to = folder_inside(root, folder)?;
    let from = inside(root, path)?;
    if from.parent().context("no folder")?.canonicalize()? == to.canonicalize()? {
        return Ok(from);
    }
    move_to(root, path, &free(&to, &name_of(&from)).to_string_lossy())
}

/*──────────────── Delete, which can be undone ────────────────*/

fn windows_side(path: &Path) -> bool {
    cfg!(windows) || (path.starts_with("/mnt") && files::windows_path(path).get(1..2) == Some(":") && Path::new("/mnt/c/Windows").is_dir())
}

/// The path as Windows writes it.
fn windows_name(p: &Path) -> String {
    if cfg!(windows) { p.to_string_lossy().to_string() } else { files::windows_path(p) }
}

/// Take the last thing that was deleted at `p` out of the Windows recycle bin.
/// Each has a file `$I…` that says where it was, and is itself in `$R…`.
fn from_windows_bin(p: &Path) -> Result<bool> {
    let name = windows_name(p);
    let mut records = Vec::new();
    // One folder for each user; those of the others can't be read.
    for user in std::fs::read_dir(crate::connect::own_path(&format!("{}\\$Recycle.Bin", name.get(..2).unwrap_or_default())))?.flatten() {
        for e in std::fs::read_dir(user.path()).into_iter().flatten().flatten() {
            if e.file_name().to_string_lossy().starts_with("$I") {
                records.push((e.metadata().and_then(|m| m.modified()).unwrap_or(UNIX_EPOCH), e.path()));
            }
        }
    }
    records.sort_by(|a, b| b.cmp(a));
    for (_, record) in records {
        let bytes = std::fs::read(&record).unwrap_or_default();
        let at = if bytes.first() == Some(&2) { 28 } else { 24 };
        let was: Vec<u16> = bytes.get(at..).unwrap_or_default().as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).take_while(|c| *c != 0).collect();
        let kept = record.with_file_name(name_of(&record).replacen("$I", "$R", 1));
        if String::from_utf16_lossy(&was) == name && there(&kept) {
            std::fs::rename(&kept, p)?;
            let _ = std::fs::remove_file(&record);
            return Ok(true);
        }
    }
    Ok(false)
}

/// Move a file or folder to the recycle bin. The answer is for `untrash`.
pub fn trash(root: &str, path: &str) -> Result<String> {
    let p = std::path::absolute(inside(root, path)?)?;
    let name = name_of(&p);
    if windows_side(&p) {
        #[cfg(windows)]
        let code = Some(crate::recycle_bin::put(p.as_os_str()));
        #[cfg(not(windows))]
        let code = crate::quiet(crate::screens::program()?).current_dir("/mnt/c/Windows").arg("bin").arg(windows_name(&p)).stdin(std::process::Stdio::null()).status()?.code();
        ensure!(code != Some(1223), "{name} wasn't deleted");
        ensure!(code == Some(0) && !there(&p), "Couldn't delete {name}. Is it open in an app?");
        return Ok(String::new());
    }
    #[cfg(target_os = "macos")]
    return mac_bin(&p).with_context(|| format!("Couldn't move {name} to the bin"));
    #[cfg(not(target_os = "macos"))]
    linux_bin(&p, &name)
}

/// The system does it, so it also works for files on other drives, and with
/// "Put Back". Returns where the file is now.
#[cfg(target_os = "macos")]
fn mac_bin(p: &Path) -> Result<String> {
    use objc2_foundation::{NSFileManager, NSString, NSURL};
    let mut now = None;
    let url = NSURL::fileURLWithPath(&NSString::from_str(&p.to_string_lossy()));
    NSFileManager::defaultManager().trashItemAtURL_resultingItemURL_error(&url, Some(&mut now)).map_err(|e| anyhow::anyhow!("{}", e.localizedDescription()))?;
    Ok(now.and_then(|u| u.path()).map(|s| s.to_string()).unwrap_or_default())
}

/// The bin of Linux desktops (freedesktop.org trash specification).
#[cfg(not(target_os = "macos"))]
fn linux_bin(p: &Path, name: &str) -> Result<String> {
    let home = PathBuf::from(crate::home_dir().context("no home folder")?);
    let bin = home.join(".local/share/Trash");
    std::fs::create_dir_all(bin.join("files"))?;
    std::fs::create_dir_all(bin.join("info"))?;
    let to = free(&bin.join("files"), name);
    let info = bin.join("info").join(format!("{}.trashinfo", name_of(&to)));
    let from: String = p.to_string_lossy().bytes().map(|b| if b.is_ascii_alphanumeric() || b"/-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect();
    let [y, m, d, h, min, s] = date_of(SystemTime::now());
    std::fs::write(&info, format!("[Trash Info]\nPath={from}\nDeletionDate={y:04}-{m:02}-{d:02}T{h:02}:{min:02}:{s:02}\n"))?;
    std::fs::rename(p, &to).map_err(|e| {
        let _ = std::fs::remove_file(&info);
        anyhow::anyhow!("Couldn't move {name} to the bin: {e}")
    })?;
    Ok(to.to_string_lossy().to_string())
}

/// Take back what `trash` put away. `from` is its answer.
pub fn untrash(root: &str, path: &str, from: &str) -> Result<()> {
    let p = std::path::absolute(new_place(root, path)?)?;
    let name = name_of(&p);
    if windows_side(&p) {
        ensure!(from_windows_bin(&p)? && there(&p), "{name} isn't in the recycle bin any more");
        return Ok(());
    }
    let home = PathBuf::from(crate::home_dir().context("no home folder")?);
    let bin = home.join(if cfg!(target_os = "macos") { ".Trash" } else { ".local/share/Trash/files" });
    let from = Path::new(from);
    ensure!(from.parent() == Some(&bin) && from.file_name().is_some() && there(from), "{name} isn't in the bin any more");
    std::fs::rename(from, &p).with_context(|| format!("Couldn't get {name} back"))?;
    let _ = std::fs::remove_file(home.join(".local/share/Trash/info").join(format!("{}.trashinfo", name_of(from))));
    Ok(())
}

/// Year, month, day, hour, minute and second (UTC). The date is Howard
/// Hinnant's civil_from_days, for years after 1970.
fn date_of(time: SystemTime) -> [u64; 6] {
    let s = time.duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();
    let z = s / 86400 + 719_468;
    let (era, doe) = (z / 146_097, z % 146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let (d, m) = (doy - (153 * mp + 2) / 5 + 1, if mp < 10 { mp + 3 } else { mp - 9 });
    [yoe + era * 400 + u64::from(m <= 2), m, d, s / 3600 % 24, s / 60 % 60, s % 60]
}

/*──────────────── Where a file is ────────────────*/

/// The path as the user's other apps know it (a Windows path, also under WSL).
pub fn path_text(path: &str) -> String {
    if cfg!(unix) && Path::new("/mnt/c/Windows/explorer.exe").exists() {
        return files::windows_path(Path::new(path));
    }
    path.to_string()
}

/// Show it selected in the system's file manager.
pub fn reveal(path: &str) -> Result<()> {
    let p = Path::new(path);
    ensure!(there(p), "{} isn't there any more", name_of(p));
    #[cfg(windows)]
    {
        // Explorer wants the quotes around the path alone. No name can hold one.
        use std::os::windows::process::CommandExt;
        crate::quiet("explorer.exe").raw_arg(format!("/select,\"{}\"", path_text(path))).spawn().context("couldn't open the folder")?;
        Ok(())
    }
    #[cfg(not(windows))]
    {
        if cfg!(target_os = "macos") {
            return crate::launch::start(Path::new("open"), &["-R".into(), path.into()]);
        }
        let explorer = Path::new("/mnt/c/Windows/explorer.exe");
        if explorer.exists() {
            return crate::launch::start(explorer, &[format!("/select,{}", path_text(path))]);
        }
        files::hand_to_system(&p.parent().unwrap_or(p).to_string_lossy())
    }
}

#[derive(Debug, Serialize)]
pub struct Place {
    pub name: String,
    pub path: String,
}

/// Where the user's files usually are, for the window that picks a file or folder.
pub fn places() -> Vec<Place> {
    let mut homes: Vec<PathBuf> = Vec::new();
    // Under WSL the user's own folder is on the Windows side.
    if cfg!(unix) && Path::new("/mnt/c/Users").is_dir() {
        homes.extend(std::fs::read_dir("/mnt/c/Users").into_iter().flatten().flatten().map(|e| e.path())
            .filter(|p| !["Public", "Default", "Default User", "All Users"].contains(&name_of(p).as_str()) && p.join("AppData").is_dir()));
    }
    homes.extend(crate::home_dir().map(PathBuf::from));
    let mut out = Vec::new();
    let mut put = |name: String, p: PathBuf| {
        if p.is_dir() {
            out.push(Place { name, path: p.to_string_lossy().to_string() });
        }
    };
    for (i, h) in homes.iter().enumerate() {
        put(if i == 0 { "Home".into() } else { format!("Home ({})", name_of(h)) }, h.clone());
        if i == 0 {
            for part in ["Desktop", "Documents", "Downloads", "OneDrive"] {
                put(part.into(), h.join(part));
            }
        }
    }
    for d in 'C'..='Z' {
        let p = if cfg!(windows) { format!("{d}:\\") } else { format!("/mnt/{}", d.to_ascii_lowercase()) };
        put(format!("{d}: drive"), PathBuf::from(p));
    }
    out
}

/*──────────────── Search ────────────────*/

/// Folders that programs fill, not the user.
pub(crate) fn machine_made(p: &Path) -> bool {
    let n = name_of(p);
    n.starts_with('.') || ["node_modules", "__pycache__", "venv"].contains(&n.as_str()) || p.join("CACHEDIR.TAG").is_file()
}

const MOST_HITS: usize = 300;
const MOST_FILES: usize = 50_000;
const MOST_TEXT: u64 = 2 * 1024 * 1024;

#[derive(Debug, Clone, Serialize)]
pub struct Hit {
    pub path: String,
    pub name: String,
    pub is_dir: bool,
    pub size: u64,
    /// The line with the text, when the text is in the file and not in its name.
    pub line: Option<usize>,
    pub text: String,
}

#[derive(Debug, Default, Serialize)]
pub struct Found {
    pub hits: Vec<Hit>,
    pub done: bool,
    pub looked: usize,
    /// It stopped before the end: too many hits or files.
    pub cut: bool,
}

#[derive(Default)]
pub struct Search {
    /// A new search ends the one before it.
    turn: AtomicU64,
    found: Mutex<Found>,
}

impl Search {
    /// Start looking and return at once. `more` gets what was found.
    pub fn start(self: &Arc<Self>, root: &str, text: &str) -> Result<u64> {
        let words = text.trim().to_lowercase();
        ensure!(!words.is_empty(), "Type what to look for");
        let root = PathBuf::from(root);
        ensure!(root.is_dir(), "Open a folder first");
        let mut found = lock(&self.found);
        let turn = self.turn.fetch_add(1, Ordering::SeqCst) + 1;
        *found = Found::default();
        drop(found);
        let me = self.clone();
        std::thread::spawn(move || me.look(turn, root, &words));
        Ok(turn)
    }

    pub fn stop(&self) {
        self.turn.fetch_add(1, Ordering::SeqCst);
    }

    /// Hits from number `from` on, as soon as there are any, or after 200 ms.
    pub fn more(&self, turn: u64, from: usize) -> Found {
        let end = Instant::now() + Duration::from_millis(200);
        loop {
            let f = lock(&self.found);
            if self.turn.load(Ordering::SeqCst) != turn {
                return Found { done: true, ..Found::default() };
            }
            if f.done || f.hits.len() > from || Instant::now() > end {
                return Found { hits: f.hits.iter().skip(from).cloned().collect(), done: f.done, looked: f.looked, cut: f.cut };
            }
            drop(f);
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    /// False when this search is over.
    fn add(&self, turn: u64, hits: Vec<Hit>, looked: usize) -> bool {
        let mut f = lock(&self.found);
        if self.turn.load(Ordering::SeqCst) != turn {
            return false;
        }
        f.looked += looked;
        let room = MOST_HITS - f.hits.len();
        f.cut |= hits.len() > room || f.looked >= MOST_FILES;
        f.hits.extend(hits.into_iter().take(room));
        !f.cut
    }

    /// Nearest folders first: names, then what is in the files.
    fn look(&self, turn: u64, root: PathBuf, words: &str) {
        let mut level = vec![root];
        'all: while !level.is_empty() {
            let mut next = Vec::new();
            for some in level.chunks(64) {
                let lists = par_map(some.to_vec(), |d: PathBuf| {
                    let entries = std::fs::read_dir(d).into_iter().flatten().flatten();
                    entries.filter_map(|e| Some((e.path(), e.file_type().ok()?))).filter(|(p, k)| if k.is_dir() { !machine_made(p) } else { k.is_file() && !name_of(p).starts_with('.') }).collect::<Vec<_>>()
                });
                let mut read = Vec::new();
                let mut hits = Vec::new();
                for (p, kind) in lists.into_iter().flatten() {
                    let name = name_of(&p);
                    if name.to_lowercase().contains(words) {
                        let size = if kind.is_dir() { 0 } else { p.metadata().map(|m| m.len()).unwrap_or(0) };
                        hits.push(Hit { path: p.to_string_lossy().to_string(), name, is_dir: kind.is_dir(), size, line: None, text: String::new() });
                    } else if kind.is_file() {
                        read.push(p.clone());
                    }
                    if kind.is_dir() {
                        next.push(p);
                    }
                }
                hits.sort_by_key(|h| h.path.to_lowercase());
                if !self.add(turn, hits, 0) {
                    break 'all;
                }
                for files in read.chunks(256) {
                    // Each hit shows at once, not when all of them are read.
                    par_map(files.to_vec(), |p| {
                        if self.turn.load(Ordering::SeqCst) == turn {
                            if let Some(hit) = in_file(&p, words) {
                                self.add(turn, vec![hit], 0);
                            }
                        }
                    });
                    if !self.add(turn, Vec::new(), files.len()) {
                        break 'all;
                    }
                }
            }
            level = next;
        }
        let mut f = lock(&self.found);
        if self.turn.load(Ordering::SeqCst) == turn {
            f.done = true;
        }
    }
}

/// The first line of a text file that has the words.
fn in_file(p: &Path, words: &str) -> Option<Hit> {
    // Not even opened: Windows first looks through a big file for viruses.
    if p.metadata().ok()?.len() > MOST_TEXT {
        return None;
    }
    let mut bytes = Vec::with_capacity(64 * 1024);
    std::fs::File::open(p).ok()?.take(MOST_TEXT + 1).read_to_end(&mut bytes).ok()?;
    let size = bytes.len() as u64;
    if size > MOST_TEXT || bytes.iter().take(4096).any(|b| *b == 0) {
        return None; // too long, or not text
    }
    let text = String::from_utf8_lossy(&bytes);
    let (i, line) = text.lines().enumerate().find(|(_, l)| l.to_lowercase().contains(words))?;
    Some(Hit { path: p.to_string_lossy().to_string(), name: name_of(p), is_dir: false, size, line: Some(i + 1), text: line.trim().chars().take(160).collect() })
}

/*──────────────── Pack as a ZIP ────────────────*/

/// Files made for passwords and keys, as lines of a .gitignore: they stay out
/// of a ZIP and of source control. `!` takes one back.
pub(crate) const SECRETS: &[&str] = &[
    ".env*", "!.env*.example", "*.env", ".npmrc", ".netrc", "_netrc", ".pypirc", ".git-credentials",
    "id_rsa", "id_dsa", "id_ecdsa", "id_ed25519", "*.pem", "*.key", "*.pfx", "*.p12", "*.ppk", "*.jks", "*.keystore",
];

/// True for a file name that may hold passwords or keys.
pub(crate) fn secret(name: &str) -> bool {
    let low = name.to_lowercase();
    let fits = |line: &str| match line.split_once('*') {
        Some((start, end)) => low.len() >= line.len() - 1 && low.starts_with(start) && low.ends_with(end),
        None => low == line,
    };
    // As in a .gitignore, the last line that fits decides.
    SECRETS.iter().rev().find(|l| fits(l.trim_start_matches('!'))).is_some_and(|l| !l.starts_with('!'))
}

#[derive(Debug, Serialize)]
pub struct Packed {
    pub path: String,
    pub files: usize,
    pub size: u64,
    /// Files with passwords in them, by their name, which stay out.
    pub left_out: Vec<String>,
}

struct Entry {
    name: String,
    time: u32,
    crc: u32,
    packed: u64,
    size: u64,
    at: u64,
}

/// All files of the folder in `<its name>.zip`, inside the folder. Folders that
/// programs fill, earlier packs and files made for passwords stay out.
pub fn zip(root: &str) -> Result<Packed> {
    let real = open_root(root)?;
    let project = name_of(&real);
    let to = free(Path::new(root), &format!("{project}.zip"));
    let part = Path::new(root).join(format!(".{project}.zip.part"));
    let done = write_zip(&real, &project, &part).and_then(|r| {
        std::fs::rename(&part, &to)?;
        Ok(r)
    });
    if done.is_err() {
        let _ = std::fs::remove_file(&part);
    }
    let (files, size, left_out) = done.context("Couldn't pack the project")?;
    Ok(Packed { path: to.to_string_lossy().to_string(), files, size, left_out })
}

fn write_zip(real: &Path, project: &str, part: &Path) -> Result<(usize, u64, Vec<String>)> {
    let mut todo = Vec::new();
    let mut left_out = Vec::new();
    let mut folders = vec![real.to_path_buf()];
    while let Some(d) = folders.pop() {
        for e in std::fs::read_dir(&d)? {
            let e = e?;
            let (p, kind, name) = (e.path(), e.file_type()?, e.file_name().to_string_lossy().to_string());
            let low = name.to_lowercase();
            if kind.is_dir() {
                if !machine_made(&p) {
                    folders.push(p);
                }
            } else if !kind.is_file() || p == part || (d == *real && name.starts_with(project) && low.ends_with(".zip")) {
            } else if secret(&name) {
                left_out.push(name);
            } else {
                todo.push(p);
            }
        }
    }
    ensure!(!todo.is_empty(), "There are no files in this folder");
    ensure!(todo.len() < 65_000, "There are more than 65,000 files in this folder");
    todo.sort();
    // One from a run that was cut off, or a link to another file.
    let _ = std::fs::remove_file(part);
    let mut out = BufWriter::with_capacity(1 << 20, std::fs::OpenOptions::new().write(true).create_new(true).open(part)?);
    let mut all = Vec::new();
    let rel = |p: &Path| -> Result<String> {
        let parts: Vec<_> = p.strip_prefix(real)?.components().map(|c| c.as_os_str().to_string_lossy().to_string()).collect();
        Ok(format!("{project}/{}", parts.join("/")))
    };
    // Small files are read and packed many at a time: opening them is what
    // takes long. Large ones go through one by one.
    for some in todo.chunks(256) {
        let small = par_map(some.to_vec(), |p: PathBuf| -> Result<Option<(Entry, Vec<u8>)>> {
            let meta = p.metadata()?;
            if meta.len() > 4 * 1024 * 1024 {
                return Ok(None);
            }
            let bytes = std::fs::read(&p).with_context(|| format!("{} can't be read", name_of(&p)))?;
            let mut deflate = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::fast());
            deflate.write_all(&bytes)?;
            let packed = deflate.finish()?;
            Ok(Some((Entry { name: rel(&p)?, time: dos_time(&meta), crc: crc32fast::hash(&bytes), packed: packed.len() as u64, size: bytes.len() as u64, at: 0 }, packed)))
        });
        for (p, small) in some.iter().zip(small) {
            let at = out.stream_position()?;
            if let Some((mut e, packed)) = small? {
                e.at = at;
                local(&mut out, &e)?;
                out.write_all(&packed)?;
                all.push(e);
            } else {
                all.push(large(&mut out, p, rel(p)?, at)?);
            }
            ensure!(out.stream_position()? < 0xF000_0000, "It gets larger than 4 GB, which a ZIP file can't hold");
        }
    }
    let list = out.stream_position()?;
    for e in &all {
        out.write_all(b"PK\x01\x02\x14\x00")?;
        facts(&mut out, e)?;
        out.write_all(&[0; 10])?; // no comment, first disk, no attributes
        out.write_all(&(e.at as u32).to_le_bytes())?;
        out.write_all(e.name.as_bytes())?;
    }
    let end = out.stream_position()?;
    let n = (all.len() as u16).to_le_bytes();
    out.write_all(b"PK\x05\x06\0\0\0\0")?;
    out.write_all(&[n, n].concat())?;
    out.write_all(&((end - list) as u32).to_le_bytes())?;
    out.write_all(&(list as u32).to_le_bytes())?;
    out.write_all(&[0, 0])?;
    out.flush()?;
    Ok((all.len(), end + 22, left_out))
}

fn large(out: &mut BufWriter<std::fs::File>, p: &Path, name: String, at: u64) -> Result<Entry> {
    let mut f = std::fs::File::open(p).with_context(|| format!("{name} can't be read"))?;
    let mut e = Entry { name, time: dos_time(&f.metadata()?), crc: 0, packed: 0, size: 0, at };
    local(out, &e)?;
    let from = out.stream_position()?;
    let mut deflate = flate2::write::DeflateEncoder::new(&mut *out, flate2::Compression::fast());
    let mut crc = crc32fast::Hasher::new();
    let mut buf = vec![0; 1 << 20];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        crc.update(&buf[..n]);
        deflate.write_all(&buf[..n])?;
        e.size += n as u64;
    }
    deflate.finish()?;
    let end = out.stream_position()?;
    ensure!(end < 0xF000_0000 && e.size < 0xF000_0000, "It gets larger than 4 GB, which a ZIP file can't hold");
    (e.crc, e.packed) = (crc.finalize(), end - from);
    // Its sizes are known only now.
    out.seek(SeekFrom::Start(at))?;
    local(out, &e)?;
    out.seek(SeekFrom::Start(end))?;
    Ok(e)
}

/// The time as a ZIP keeps it.
fn dos_time(meta: &std::fs::Metadata) -> u32 {
    let [y, m, d, h, min, s] = date_of(meta.modified().unwrap_or(UNIX_EPOCH));
    if y < 1980 {
        return 0x0021_0000; // the first day it knows
    }
    (((y - 1980) << 25) | (m << 21) | (d << 16) | (h << 11) | (min << 5) | (s / 2)) as u32
}

fn local(out: &mut impl Write, e: &Entry) -> Result<()> {
    out.write_all(b"PK\x03\x04")?;
    facts(out, e)?;
    out.write_all(e.name.as_bytes())?;
    Ok(())
}

/// What both headers of a file have: version 2.0, UTF-8 names, deflated.
fn facts(out: &mut impl Write, e: &Entry) -> Result<()> {
    out.write_all(&[20, 0, 0, 8, 8, 0])?;
    out.write_all(&e.time.to_le_bytes())?;
    out.write_all(&e.crc.to_le_bytes())?;
    out.write_all(&(e.packed as u32).to_le_bytes())?;
    out.write_all(&(e.size as u32).to_le_bytes())?;
    out.write_all(&(e.name.len() as u16).to_le_bytes())?;
    out.write_all(&[0, 0])?;
    Ok(())
}

#[cfg(test)]
mod tests;
