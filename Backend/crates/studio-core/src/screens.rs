//! Live views: other apps' windows shown and used inside Taricha's page.
//! Windows only (also when Taricha runs under WSL). A small program
//! (`screens_helper.rs`, compiled by `build.rs`) does the window calls, because
//! a Taricha built for WSL is a Linux program and can't make them. It runs
//! twice: once to place windows and once to copy them, so a slow copy never
//! holds up the mouse.
//!
//! It only ever touches windows of the fixed programs in `launch::windows_of`,
//! and only for tools the user connected and took out of Outside.

use crate::connect::{lock, own_path};
use crate::{discover, launch};
use anyhow::{bail, Context, Result};
use base64::Engine;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{channel, Receiver};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Empty when this build couldn't compile it.
const HELPER: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/window-helper.exe"));
const START_WAIT: Duration = Duration::from_secs(30);
const ANSWER_WAIT: Duration = Duration::from_secs(8);

struct Helper {
    child: Child,
    input: Option<ChildStdin>,
    answers: Receiver<String>,
}

impl Drop for Helper {
    fn drop(&mut self) {
        // Closing its input makes the helper put every window back and end.
        drop(self.input.take());
        for _ in 0..50 {
            if matches!(self.child.try_wait(), Ok(Some(_))) {
                return;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// A window of a connected app on the desktop.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Guest {
    pub tool: String,
    pub window: i64,
    pub title: String,
}

/// `tool window title`, the title in base64, from the helper.
fn guest(line: &str, between: char) -> Option<Guest> {
    let mut f = line.trim().split(between);
    let (tool, window) = (f.next()?.to_string(), f.next()?.parse().ok()?);
    let title = base64::engine::general_purpose::STANDARD.decode(f.next()?).ok()?;
    Some(Guest { tool, window, title: String::from_utf8_lossy(&title).into_owned() })
}

type Told = Arc<dyn Fn(Option<Guest>) + Send + Sync>;

#[derive(Default)]
pub struct Screens {
    /// Called when an app's window changed: closed, minimized, maximized...
    /// With a window: the user let that one go over the workspace.
    told: Mutex<Option<Told>>,
    places: Mutex<Option<Helper>>,
    shots: Mutex<Option<Helper>>,
    /// What to copy for each view, from the last `place`: the window and the
    /// part of it that shows. Never taken from the page.
    cuts: Mutex<HashMap<String, String>>,
    /// App icons by tool, as base64 PNGs. None: the app has none to show.
    icons: Mutex<HashMap<String, Option<String>>>,
}

/// A copy of a window, or why there is none.
#[derive(Debug, Serialize, PartialEq)]
pub struct Shot {
    /// "ok", "same" (nothing changed since the last copy), "closed" (not
    /// running or not placed yet), "busy" or "denied".
    pub state: String,
    /// A JPEG, base64.
    pub image: Option<String>,
    /// Of only the part that changed: its left and top edge, and the width and
    /// height of the whole picture.
    pub part: Option<[u32; 4]>,
    /// Width and height of the whole picture on the screen, so nobody stretches it.
    pub size: Option<[u32; 2]>,
}

fn first() -> u32 {
    1
}

/// Where a tool's view is, in the page's own pixels.
#[derive(Debug, Clone, Deserialize)]
pub struct Place {
    pub tool: String,
    /// Which of the tool's views: an app can have several windows here.
    #[serde(default = "first")]
    pub slot: u32,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    /// True while the view is out of sight.
    pub parked: bool,
    /// The user minimized the app.
    #[serde(default)]
    pub min: bool,
    /// Goes up each time the user asks for the app back.
    #[serde(default)]
    pub show: u32,
    /// Only take a window that opens from now on, not one already in use.
    #[serde(default)]
    pub fresh: bool,
    /// The one the user picked on the desktop, or 0. The helper only takes it
    /// when it belongs to the tool.
    #[serde(default)]
    pub window: i64,
    /// The page has made room for the maximized app.
    #[serde(default)]
    pub full: bool,
    /// Where other apps lie over it: x, y, width, height of each.
    #[serde(default)]
    pub holes: Vec<[f64; 4]>,
}

/// Taricha's page, to work out where it is on the screen.
#[derive(Debug, Clone, Deserialize)]
pub struct Page {
    pub w: f64,
    pub h: f64,
    pub scale: f64,
    /// True while a menu or dialog is open over the workspace.
    pub covered: bool,
    /// The whole workspace: x, y, width, height. A maximized app fills it.
    pub room: [f64; 4],
}

pub fn supported() -> bool {
    cfg!(windows) || discover::in_wsl()
}

/// The helper as a file Windows can start: in the user's own settings folder.
/// Written again when it isn't the same.
pub(crate) fn program() -> Result<PathBuf> {
    static ONE: Mutex<Option<PathBuf>> = Mutex::new(None); // both helpers start at the same time
    let mut known = lock(&ONE);
    if let Some(p) = known.as_ref().filter(|p| p.is_file()) {
        return Ok(p.clone());
    }
    anyhow::ensure!(!HELPER.is_empty(), "This build of Taricha can't show apps inside. Use Outside.");
    let settings = if cfg!(windows) {
        std::env::var("LOCALAPPDATA").context("no settings folder")?
    } else {
        // Not on the Linux side: Windows would lose the running program, and
        // with it the way back for the windows, when WSL stops.
        let out = Command::new("/mnt/c/Windows/System32/cmd.exe").args(["/d", "/c", "echo %LOCALAPPDATA%"]).current_dir("/mnt/c/Windows").stdin(Stdio::null()).output();
        own_path(&String::from_utf8_lossy(&out.context("couldn't ask Windows for its folders")?.stdout))
    };
    let folder = PathBuf::from(settings).join("TarichaHelper");
    std::fs::create_dir_all(&folder).context("couldn't write the Windows helper")?;
    // Each version has its own name: an older one may still be running.
    let file = folder.join(format!("window-helper-{:08x}.exe", crc32fast::hash(HELPER)));
    if std::fs::read(&file).ok().as_deref() != Some(HELPER) {
        std::fs::write(&file, HELPER).context("couldn't write the Windows helper")?;
    }
    for old in std::fs::read_dir(&folder).into_iter().flatten().flatten() {
        let name = old.file_name();
        if name.to_string_lossy().starts_with("window-helper-") && old.path() != file {
            let _ = std::fs::remove_file(old.path());
        }
    }
    *known = Some(file.clone());
    Ok(file)
}

fn start(places: bool, told: Option<Told>) -> Result<Helper> {
    if !supported() {
        bail!("Apps can be shown here on Windows only for now. Use Outside.");
    }
    let pid = if cfg!(windows) { std::process::id() } else { 0 };
    let mut cmd = Command::new(program()?);
    cmd.args([pid.to_string(), u8::from(places).to_string()]).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
    if !cfg!(windows) {
        cmd.current_dir("/mnt/c/Windows");
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // no console window
    }
    let mut child = cmd.spawn().context("couldn't start the Windows helper")?;
    let input = child.stdin.take();
    let output = child.stdout.take().context("the Windows helper has no output")?;
    let (tx, answers) = channel();
    std::thread::spawn(move || {
        for line in BufReader::new(output).lines().map_while(|l| l.ok()) {
            let dropped = line.strip_prefix("dropped\t");
            if line == "event" || dropped.is_some() {
                if let Some(told) = &told {
                    told(dropped.and_then(|d| guest(d, '\t')));
                }
            } else if tx.send(line).is_err() {
                break;
            }
        }
    });
    let helper = Helper { child, input, answers };
    match helper.answers.recv_timeout(START_WAIT) {
        Ok(line) if line.trim() == "ready" => Ok(helper),
        _ => bail!("the Windows helper didn't start"),
    }
}

/// Blocking: one request, one answer. A helper that stops answering is ended,
/// and the next request starts a new one.
fn ask(slot: &Mutex<Option<Helper>>, places: bool, told: Option<Told>, request: &str) -> Result<String> {
    let mut slot = lock(slot);
    if slot.is_none() {
        *slot = Some(start(places, told)?);
    }
    let helper = slot.as_mut().context("no helper")?;
    let sent = helper.input.as_mut().map(|i| i.write_all(format!("{request}\n").as_bytes()).and_then(|_| i.flush()));
    let answer = match sent {
        Some(Ok(())) => helper.answers.recv_timeout(ANSWER_WAIT).ok(),
        _ => None,
    };
    let Some(answer) = answer else {
        *slot = None;
        bail!("the app's window didn't answer in time");
    };
    match answer.strip_prefix("error\t") {
        Some(e) => bail!("{e}"),
        None => Ok(answer),
    }
}

impl Screens {
    pub fn on_change(&self, f: impl Fn(Option<Guest>) + Send + Sync + 'static) {
        *lock(&self.told) = Some(Arc::new(f));
    }

    fn ask_places(&self, request: &str) -> Result<String> {
        let told = lock(&self.told).clone();
        ask(&self.places, true, told, request)
    }

    /// Blocking: start both helpers, so the first app doesn't wait for them.
    /// They touch no window until a tool is placed.
    pub fn warm(&self) {
        if !supported() {
            return;
        }
        let told = lock(&self.told).clone();
        for (slot, places, told) in [(&self.places, true, told), (&self.shots, false, None)] {
            let mut slot = lock(slot);
            if slot.is_none() {
                *slot = start(places, told).ok();
            }
        }
    }

    /// Blocking: a picture of the part of the tool's window that shows. With
    /// `again` also when nothing changed, with `parts` only what did.
    pub fn shot(&self, tool: &str, slot: u32, again: bool, parts: bool) -> Result<Shot> {
        let cut = lock(&self.cuts).get(&view_name(tool, slot)).cloned();
        let Some(cut) = cut else {
            return Ok(Shot { state: "closed".into(), image: None, part: None, size: None });
        };
        let answer = ask(&self.shots, false, None, &format!("shot\t{cut}\t{}\t{}", u8::from(again), u8::from(parts)))?;
        let mut f = answer.split('\t');
        let state = f.next().unwrap_or_default().to_string();
        let size = f.next().and_then(numbers);
        let part = if state == "part" { f.next().and_then(numbers) } else { None };
        Ok(Shot { state, image: f.next().map(str::to_string), part, size })
    }

    /// Blocking: fit these windows to their views and put every other one back
    /// where it was. One state per place:
    /// "ok", "live" (the user is in it), "parked", "wanted" (reached while
    /// parked), "minimized", "closed", "busy" or "denied". A maximized app
    /// says "ok+full" or "live+full", one the user works in "live+used".
    /// "drag:x:y:dx:dy" while the user drags the window by its title bar and
    /// "drop:x:y:dx:dy" once when it is let go: the mouse, and how far the
    /// window went, in page pixels.
    pub fn place(&self, page: &Page, places: &[Place]) -> Result<Vec<String>> {
        if places.is_empty() && lock(&self.places).is_none() {
            return Ok(vec![]); // nothing was moved
        }
        let numbers = [page.w, page.h, page.scale].into_iter().chain(page.room).chain(places.iter().flat_map(|p| [p.x, p.y, p.w, p.h].into_iter().chain(p.holes.iter().flatten().copied())));
        anyhow::ensure!(numbers.into_iter().all(|n| n.is_finite() && n.abs() < 100_000.0), "bad window position");
        let items = places
            .iter()
            .map(|p| Ok({
                let sight = if p.min { 2 } else { u8::from(p.parked) };
                let holes = p.holes.iter().map(|h| h.map(|n| n.to_string()).join(",")).collect::<Vec<_>>().join("/");
                format!("{}|{sight}|{}|{}|{}|{}|{}|{}|{}|{holes}|{}", names(&p.tool, p.slot)?, p.x, p.y, p.w, p.h, p.show, u8::from(p.fresh), u8::from(p.full), p.window)
            }))
            .collect::<Result<Vec<_>>>()?;
        let request = format!("place\t{}\t{}\t{}\t{}\t{}\t{}", page.w, page.h, page.scale, u8::from(page.covered), items.join(";"), page.room.map(|n| n.to_string()).join("|"));
        let answer = self.ask_places(&request)?;
        let Some(("ok", list)) = answer.split_once('\t') else {
            bail!("Taricha couldn't find its own window on the screen");
        };
        let mut cuts = HashMap::new();
        let mut states = Vec::new();
        for (p, item) in places.iter().zip(list.split(';')) {
            let (state, cut) = item.split_once(',').unwrap_or((item, ""));
            if !matches!(state, "closed" | "busy" | "minimized") {
                cuts.insert(view_name(&p.tool, p.slot), cut.replace(',', "\t"));
            }
            states.push(state.to_string());
        }
        *lock(&self.cuts) = cuts;
        Ok(states)
    }

    /// Blocking: the windows these tools have on the desktop. The helper then
    /// also tells when the user lets one go over the workspace.
    pub fn outside(&self, page: &Page, tools: &[String]) -> Result<Vec<Guest>> {
        let known: Vec<String> = tools.iter().filter_map(|t| names(t, 1).ok()).collect();
        if !supported() || known.is_empty() && lock(&self.places).is_none() {
            return Ok(vec![]);
        }
        anyhow::ensure!([page.w, page.h, page.scale].iter().chain(&page.room).all(|n| n.is_finite() && n.abs() < 100_000.0), "bad window position");
        let room = page.room.map(|n| n.to_string()).join("|");
        let answer = self.ask_places(&format!("watch\t{}\t{}\t{}\t{room}\t{}", page.w, page.h, page.scale, known.join(";")))?;
        Ok(answer.strip_prefix("ok\t").unwrap_or_default().split(';').filter_map(|g| guest(g, ',')).collect())
    }

    /// Blocking: the icon of the tool's program, for the taskbar.
    pub fn icon(&self, tool: &str) -> Result<Option<String>> {
        if let Some(known) = lock(&self.icons).get(tool) {
            return Ok(known.clone());
        }
        let program = if supported() { launch::windows_program(tool) } else { None };
        let icon = match program {
            Some(path) => {
                let path = base64::engine::general_purpose::STANDARD.encode(path);
                ask(&self.shots, false, None, &format!("icon\t{path}"))?.strip_prefix("ok\t").map(str::to_string)
            }
            None => None,
        };
        lock(&self.icons).insert(tool.to_string(), icon.clone());
        Ok(icon)
    }

    /// Blocking: where the tool's view is on the screen, for an app that can
    /// start right there (see `launch::open`).
    pub fn spot(&self, tool: &str, slot: u32) -> Option<[i32; 4]> {
        names(tool, slot).ok()?;
        let answer = self.ask_places(&format!("spot\t{}", view_name(tool, slot))).ok()?;
        numbers(answer.strip_prefix("ok\t")?)
    }

    /// Blocking: bring the tool's window to the front, or this one of them.
    pub fn focus(&self, tool: &str, slot: u32, window: i64) -> Result<bool> {
        Ok(self.ask_places(&format!("focus\t{}|{window}", names(tool, slot)?))? == "ok")
    }

    /// Put every window back and end the helpers.
    pub fn close(&self) {
        *lock(&self.places) = None;
        *lock(&self.shots) = None;
    }
}

/// `1,2,3,4` from the helper.
fn numbers<T: std::str::FromStr, const N: usize>(s: &str) -> Option<[T; N]> {
    s.split(',').map_while(|n| n.trim().parse().ok()).collect::<Vec<T>>().try_into().ok()
}

/// The helper's name for one of a tool's views: `blender`, `blender#2`...
fn view_name(tool: &str, slot: u32) -> String {
    if slot <= 1 { tool.to_string() } else { format!("{tool}#{slot}") }
}

/// The view, its programs and what its window's title must hold, for the helper.
fn names(tool: &str, slot: u32) -> Result<String> {
    let (programs, title) = launch::windows_of(tool);
    anyhow::ensure!(!programs.is_empty(), "This one has no window of its own to show here.");
    Ok(format!("{}|{}|{title}", view_name(tool, slot), programs.join(",")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_known_programs_reach_the_helper() {
        assert!(names("blender", 1).unwrap().starts_with("blender|"));
        assert!(names("blender", 2).unwrap().starts_with("blender#2|blender"));
        assert!(names("numpy", 1).is_err());
        assert!(names("no\tsuch|tool", 1).is_err());
        for (id, _) in crate::KNOWN_TOOLS {
            let (programs, title) = launch::windows_of(id);
            for n in programs.iter().chain([&title, id]) {
                assert!(!n.contains(['\t', '|', ',', ';', '\n']), "{n}");
            }
        }
    }

    #[test]
    fn a_dropped_window_is_read() {
        let g = guest("blender\t66\tYSxi", '\t').unwrap();
        assert_eq!((g.tool.as_str(), g.window, g.title.as_str()), ("blender", 66, "a,b"));
        assert!(guest("blender\tx\tYSxi", '\t').is_none() && guest("", ',').is_none());
        let page = Page { w: 10.0, h: 10.0, scale: 1.0, covered: false, room: [0.0; 4] };
        assert!(Screens::default().outside(&page, &["numpy".into()]).unwrap().is_empty());
    }

    #[test]
    fn nothing_to_place_starts_nothing() {
        let s = Screens::default();
        let page = Page { w: 10.0, h: 10.0, scale: 1.0, covered: false, room: [0.0; 4] };
        assert!(s.place(&page, &[]).unwrap().is_empty());
        let bad = Place { tool: "blender".into(), slot: 1, x: f64::NAN, y: 0.0, w: 1.0, h: 1.0, parked: false, min: false, show: 0, fresh: false, window: 0, full: false, holes: vec![] };
        assert!(s.place(&page, &[bad]).is_err());
        // A window is only copied once it was placed.
        assert_eq!(s.shot("blender", 1, true, true).unwrap().state, "closed");
        assert!(s.places.lock().unwrap().is_none() && s.shots.lock().unwrap().is_none());
    }

    /// Needs Windows; run by hand: both helpers start and answer.
    #[test]
    #[ignore]
    fn helpers_answer() {
        assert_eq!(ask(&Screens::default().places, true, None, "focus\tnatron|natron|").unwrap(), "closed");
        assert_eq!(ask(&Screens::default().shots, false, None, "shot\t1\t0\t0\t9\t9\t0\t0").unwrap(), "closed");
    }
}
