//! Live views of other apps' windows: a small Windows program that `build.rs`
//! compiles from this one file and `screens.rs` starts. Taricha's page
//! shows a picture of the window; the window itself waits in exactly that
//! spot, all but invisible, and becomes visible while the user points at it or
//! types in it, so mouse and keyboard reach the real app.
//! One request per line on stdin, one answer per line on stdout, fields split
//! by tabs. It ends, and puts every window back, when stdin closes.
//! Started with Taricha's process id (0 under WSL) and 1 for the helper
//! that places windows, 0 for the one that copies them. The one that places
//! goes on as a process of its own (`apart`).

#![allow(clippy::upper_case_acronyms)]

use std::collections::{HashMap, HashSet};
use std::ffi::c_void;
use std::io::{BufRead, Write};
use std::sync::{Mutex, MutexGuard};
use std::time::Instant;

mod recycle_bin;

/*──────────────── Windows ────────────────*/

type HWND = isize;
#[repr(C)]
#[derive(Clone, Copy, Default, PartialEq)]
struct Rect { l: i32, t: i32, r: i32, b: i32 }
#[repr(C)]
#[derive(Clone, Copy, Default, PartialEq)]
struct Pt { x: i32, y: i32 }
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Placement { length: u32, flags: u32, show: u32, min: Pt, max: Pt, normal: Rect }
#[repr(C)]
#[derive(Default)]
struct Msg { h: HWND, m: u32, w: usize, l: isize, time: u32, p: Pt, x: u32 }
#[repr(C)]
struct ProcessEntry { size: u32, usage: u32, pid: u32, heap: usize, module: u32, threads: u32, parent: u32, base: i32, flags: u32, exe: [u16; 260] }
#[repr(C)]
#[derive(Default)]
struct BitmapInfo { size: u32, w: i32, h: i32, planes: u16, bits: u16, compression: u32, image: u32, xppm: i32, yppm: i32, used: u32, important: u32, colors: [u32; 3] }
#[repr(C)]
#[derive(Default)]
struct IconInfo { icon: i32, x: u32, y: u32, mask: isize, color: isize }

type EnumProc = extern "system" fn(HWND, isize) -> i32;
type EventProc = extern "system" fn(isize, u32, HWND, i32, i32, u32, u32);

#[link(name = "user32")]
unsafe extern "system" {
    fn EnumWindows(f: EnumProc, p: isize) -> i32;
    fn IsWindow(h: HWND) -> i32;
    fn IsWindowVisible(h: HWND) -> i32;
    fn IsIconic(h: HWND) -> i32;
    fn IsZoomed(h: HWND) -> i32;
    fn IsHungAppWindow(h: HWND) -> i32;
    fn GetWindow(h: HWND, c: u32) -> HWND;
    fn GetAncestor(h: HWND, c: u32) -> HWND;
    fn GetWindowRect(h: HWND, r: *mut Rect) -> i32;
    fn GetClientRect(h: HWND, r: *mut Rect) -> i32;
    fn ClientToScreen(h: HWND, p: *mut Pt) -> i32;
    fn GetCursorPos(p: *mut Pt) -> i32;
    fn WindowFromPoint(p: Pt) -> HWND;
    fn GetWindowThreadProcessId(h: HWND, pid: *mut u32) -> u32;
    fn GetWindowTextW(h: HWND, s: *mut u16, n: i32) -> i32;
    fn ShowWindow(h: HWND, c: i32) -> i32;
    fn SetWindowPos(h: HWND, after: HWND, x: i32, y: i32, w: i32, t: i32, f: u32) -> i32;
    fn GetWindowPlacement(h: HWND, p: *mut Placement) -> i32;
    fn SetWindowPlacement(h: HWND, p: *const Placement) -> i32;
    fn GetForegroundWindow() -> HWND;
    fn SwitchToThisWindow(h: HWND, alt: i32);
    fn GetAsyncKeyState(k: i32) -> i16;
    fn PrintWindow(h: HWND, dc: isize, f: u32) -> i32;
    fn GetWindowLongW(h: HWND, i: i32) -> i32;
    fn SetWindowLongW(h: HWND, i: i32, v: i32) -> i32;
    fn SetLayeredWindowAttributes(h: HWND, key: u32, alpha: u8, f: u32) -> i32;
    fn SetWindowRgn(h: HWND, rgn: isize, redraw: i32) -> i32;
    fn GetWindowRgnBox(h: HWND, r: *mut Rect) -> i32;
    fn SetPropW(h: HWND, name: *const u16, v: isize) -> i32;
    fn GetPropW(h: HWND, name: *const u16) -> isize;
    fn RemovePropW(h: HWND, name: *const u16) -> isize;
    fn SetThreadDpiAwarenessContext(c: isize) -> isize;
    fn GetDpiForWindow(h: HWND) -> u32;
    fn PrivateExtractIconsW(file: *const u16, i: i32, w: i32, h: i32, icon: *mut isize, id: *mut u32, n: u32, f: u32) -> u32;
    fn GetIconInfo(icon: isize, i: *mut IconInfo) -> i32;
    fn DestroyIcon(icon: isize) -> i32;
    fn GetSystemMetrics(i: i32) -> i32;
    fn SystemParametersInfoW(a: u32, b: u32, r: *mut Rect, c: u32) -> i32;
    fn SetWinEventHook(min: u32, max: u32, module: isize, f: EventProc, pid: u32, thread: u32, flags: u32) -> isize;
    fn UnhookWinEvent(hook: isize) -> i32;
    fn PeekMessageW(m: *mut Msg, h: HWND, min: u32, max: u32, remove: u32) -> i32;
    fn MsgWaitForMultipleObjects(n: u32, handles: *const isize, all: i32, ms: u32, mask: u32) -> u32;
    fn SendMessageTimeoutW(h: HWND, m: u32, w: usize, l: isize, f: u32, ms: u32, result: *mut usize) -> isize;
    fn GetDC(h: HWND) -> isize;
    fn ReleaseDC(h: HWND, dc: isize) -> i32;
}
#[link(name = "gdi32")]
unsafe extern "system" {
    fn CreateRoundRectRgn(l: i32, t: i32, r: i32, b: i32, w: i32, h: i32) -> isize;
    fn CombineRgn(to: isize, a: isize, b: isize, how: i32) -> i32;
    fn DeleteObject(o: isize) -> i32;
    fn CreateCompatibleDC(dc: isize) -> isize;
    fn DeleteDC(dc: isize) -> i32;
    fn SelectObject(dc: isize, o: isize) -> isize;
    fn CreateDIBSection(dc: isize, info: *const BitmapInfo, usage: u32, bits: *mut *mut u8, section: isize, offset: u32) -> isize;
    fn GetDIBits(dc: isize, bitmap: isize, from: u32, lines: u32, bits: *mut u8, info: *mut BitmapInfo, usage: u32) -> i32;
    fn GdiFlush() -> i32;
}
#[link(name = "kernel32")]
unsafe extern "system" {
    fn OpenProcess(access: u32, inherit: i32, pid: u32) -> isize;
    fn CloseHandle(h: isize) -> i32;
    fn QueryFullProcessImageNameW(p: isize, f: u32, s: *mut u16, n: *mut u32) -> i32;
    fn CreateToolhelp32Snapshot(f: u32, pid: u32) -> isize;
    fn Process32FirstW(s: isize, e: *mut ProcessEntry) -> i32;
    fn Process32NextW(s: isize, e: *mut ProcessEntry) -> i32;
    fn GetCurrentProcess() -> isize;
    fn WaitForSingleObject(h: isize, ms: u32) -> u32;
    fn SetPriorityClass(p: isize, class: u32) -> i32;
    fn LoadLibraryW(name: *const u16) -> isize;
    fn GetProcAddress(module: isize, name: *const u8) -> *const c_void;
    fn GlobalLock(h: isize) -> *const u8;
    fn GlobalUnlock(h: isize) -> i32;
}
#[link(name = "ole32")]
unsafe extern "system" {
    fn CreateStreamOnHGlobal(h: isize, free: i32, stream: *mut *mut Stream) -> i32;
    fn GetHGlobalFromStream(s: *mut Stream, h: *mut isize) -> i32;
}
/// A COM stream: only the calls used here have a type.
#[repr(C)]
struct Stream { calls: *const StreamCalls }
#[repr(C)]
struct StreamCalls {
    query: usize,
    add: usize,
    release: unsafe extern "system" fn(*mut Stream) -> u32,
    read: usize,
    write: usize,
    seek: unsafe extern "system" fn(*mut Stream, i64, u32, *mut u64) -> i32,
}

/// Calls of libraries that Rust brings no link file for.
macro_rules! late {
    ($lib:literal: $($name:ident($($a:ident: $t:ty),*);)*) => { $(
        #[allow(non_snake_case, clippy::too_many_arguments)]
        fn $name($($a: $t),*) -> i32 {
            static AT: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
            let at = *AT.get_or_init(|| unsafe { GetProcAddress(LoadLibraryW(wide($lib).as_ptr()), concat!(stringify!($name), "\0").as_ptr()) as usize });
            if at == 0 {
                return -1;
            }
            let f: unsafe extern "system" fn($($t),*) -> i32 = unsafe { std::mem::transmute(at) };
            unsafe { f($($a),*) }
        }
    )* };
}
late! { "dwmapi.dll":
    DwmSetWindowAttribute(h: HWND, a: u32, v: *const i32, s: u32);
    DwmGetWindowAttribute(h: HWND, a: u32, v: *mut i32, s: u32);
}
late! { "gdiplus.dll":
    GdiplusStartup(token: *mut usize, input: *const [usize; 3], out: *mut usize);
    GdipCreateBitmapFromScan0(w: i32, h: i32, stride: i32, format: i32, bits: *const u8, bitmap: *mut isize);
    GdipCreateBitmapFromHICON(icon: isize, bitmap: *mut isize);
    GdipSaveImageToStream(image: isize, stream: *mut Stream, encoder: *const [u8; 16], params: *const c_void);
    GdipDisposeImage(image: isize);
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
fn text(s: &[u16]) -> String {
    String::from_utf16_lossy(&s[..s.iter().position(|c| *c == 0).unwrap_or(s.len())])
}

const NO_SIZE: u32 = 1;
const NO_MOVE: u32 = 2;
const NO_Z: u32 = 4;
const NO_ACTIVATE: u32 = 16;
const NO_ASK: u32 = 0x400;
const ASYNC: u32 = 0x4000;
const STAY: u32 = NO_SIZE | NO_MOVE | NO_ACTIVATE | ASYNC;
const TITLE_BAR: i32 = 0xC00000;
const MINIMIZE_BOX: i32 = 0x20000;
const STYLE: i32 = -16;
const EX_STYLE: i32 = -20;
const ON_TOP: i32 = 8;
const LAYERED: i32 = 0x80000;
const THROUGH: i32 = 0x20;
const TOPMOST: HWND = -1;
const NOT_TOPMOST: HWND = -2;
const MARK: &str = "TarichaView"; // on a window we changed: its own style + 1
const BACK_MARK: &str = "TarichaViewBack"; // its own window background + 1
const BACKDROP: u32 = 38;
const BORDER: u32 = 34;
const CORNERS: u32 = 33;
const NO_EFFECTS: u32 = 3;

// The calls used most, in Rust's own terms.
fn is_window(h: HWND) -> bool { unsafe { IsWindow(h) != 0 } }
fn visible(h: HWND) -> bool { unsafe { IsWindowVisible(h) != 0 } }
fn iconic(h: HWND) -> bool { unsafe { IsIconic(h) != 0 } }
fn zoomed(h: HWND) -> bool { unsafe { IsZoomed(h) != 0 } }
fn hung(h: HWND) -> bool { unsafe { IsHungAppWindow(h) != 0 } }
fn near_window(h: HWND, c: u32) -> HWND { unsafe { GetWindow(h, c) } }
fn long(h: HWND, i: i32) -> i32 { unsafe { GetWindowLongW(h, i) } }
fn set_long(h: HWND, i: i32, v: i32) { unsafe { SetWindowLongW(h, i, v); } }
fn show(h: HWND, c: i32) { unsafe { ShowWindow(h, c); } }
fn alpha(h: HWND, a: u8) { unsafe { SetLayeredWindowAttributes(h, 0, a, 2); } }
/// Above all other windows, but not kept there.
fn raise(h: HWND) { stack(h, TOPMOST); stack(h, NOT_TOPMOST); }
fn stack(h: HWND, after: HWND) { unsafe { SetWindowPos(h, after, 0, 0, 0, 0, STAY); } }
fn rect(h: HWND) -> Rect { let mut r = Rect::default(); unsafe { GetWindowRect(h, &mut r); } r }
fn prop(h: HWND, name: &str) -> isize { unsafe { GetPropW(h, wide(name).as_ptr()) } }
fn set_prop(h: HWND, name: &str, v: isize) { unsafe { SetPropW(h, wide(name).as_ptr(), v); } }
fn drop_prop(h: HWND, name: &str) { unsafe { RemovePropW(h, wide(name).as_ptr()); } }
fn dwm(h: HWND, a: u32, v: i32) { DwmSetWindowAttribute(h, a, &v, 4); }
fn dpi(h: HWND) -> u32 { unsafe { GetDpiForWindow(h) } }
fn pid(h: HWND) -> u32 { let mut p = 0; unsafe { GetWindowThreadProcessId(h, &mut p); } p }
fn title(h: HWND) -> String { let mut s = [0u16; 512]; unsafe { GetWindowTextW(h, s.as_mut_ptr(), 512); } text(&s) }
fn cloaked(h: HWND) -> bool { let mut v = 0; DwmGetWindowAttribute(h, 14, &mut v, 4) == 0 && v != 0 }
/// A window of its own, not a dialog or panel of another.
fn own_window(h: HWND) -> bool { near_window(h, 4) == 0 && long(h, STYLE) & MINIMIZE_BOX != 0 }
fn round(n: f64) -> i32 { n.round_ties_even() as i32 }

/// All windows from the top down, until `f` answers false.
fn each_window(mut f: impl FnMut(HWND) -> bool) {
    extern "system" fn step(h: HWND, p: isize) -> i32 {
        let f = unsafe { &mut *(p as *mut &mut dyn FnMut(HWND) -> bool) };
        f(h) as i32
    }
    let mut f: &mut dyn FnMut(HWND) -> bool = &mut f;
    unsafe { EnumWindows(step, &mut f as *mut _ as isize); }
}
fn all_windows() -> HashSet<HWND> {
    let mut all = HashSet::new();
    each_window(|h| { if visible(h) { all.insert(h); } true });
    all
}

/// The name of a window's program, without .exe.
fn program_of(h: HWND) -> String {
    static KNOWN: Mutex<Option<HashMap<HWND, (u32, String)>>> = Mutex::new(None);
    let id = pid(h);
    let mut known = lock(&KNOWN);
    let known = known.get_or_insert_default();
    if let Some((p, name)) = known.get(&h) {
        if *p == id {
            return name.clone();
        }
    }
    if known.len() > 500 {
        known.clear();
    }
    let Some(name) = process_name(id) else { return String::new() };
    known.insert(h, (id, name.clone()));
    name
}
fn process_name(id: u32) -> Option<String> {
    let bare = |s: &str| { let n = s.rsplit('\\').next().unwrap_or(s); if n.to_ascii_lowercase().ends_with(".exe") { n[..n.len() - 4].to_string() } else { n.to_string() } };
    unsafe {
        let p = OpenProcess(0x1000, 0, id);
        if p != 0 {
            let (mut s, mut n) = ([0u16; 1024], 1024u32);
            let ok = QueryFullProcessImageNameW(p, 0, s.as_mut_ptr(), &mut n);
            CloseHandle(p);
            if ok != 0 {
                return Some(bare(&text(&s)));
            }
        }
        // Windows' own programs can't be opened: the list of all has their names.
        let list = CreateToolhelp32Snapshot(2, 0);
        if list == -1 {
            return None;
        }
        let mut e: ProcessEntry = std::mem::zeroed();
        e.size = size_of::<ProcessEntry>() as u32;
        let mut more = Process32FirstW(list, &mut e);
        let mut found = None;
        while more != 0 && found.is_none() {
            if e.pid == id {
                found = Some(bare(&text(&e.exe)));
            }
            more = Process32NextW(list, &mut e);
        }
        CloseHandle(list);
        found
    }
}

/// A short wait, since every other view waits with it.
fn answers(h: HWND) -> bool {
    let mut answer = 0;
    !hung(h) && unsafe { SendMessageTimeoutW(h, 0, 0, 0, 2, 30, &mut answer) } != 0
}
fn above(h: HWND, other: HWND) -> bool {
    let mut w = near_window(other, 3);
    while w != 0 {
        if w == h {
            return true;
        }
        w = near_window(w, 3);
    }
    false
}
fn on_maximize(h: HWND, p: Pt) -> bool {
    let mut hit = 0;
    let at = ((p.y << 16) | (p.x & 0xFFFF)) as isize;
    unsafe { SendMessageTimeoutW(h, 0x84, 0, at, 2, 50, &mut hit) != 0 && hit == 9 }
}
fn paint(h: HWND, backdrop: i32, border: i32, corners: i32) {
    dwm(h, BACKDROP, backdrop);
    dwm(h, BORDER, border);
    dwm(h, CORNERS, corners);
}
/// The window as it was, but for its place.
fn plain(h: HWND, style: i32) {
    if zoomed(h) {
        show(h, 4);
    }
    let back = prop(h, BACK_MARK);
    paint(h, if back > 0 { (back - 1) as i32 } else { 0 }, -1, 0);
    drop_prop(h, BACK_MARK);
    dwm(h, NO_EFFECTS, 0);
    unsafe { SetWindowRgn(h, 0, 1); }
    alpha(h, 255);
    set_long(h, EX_STYLE, style);
    drop_prop(h, MARK);
}
/// Windows a helper left behind when it was ended by force.
fn recover() {
    let mut left = Vec::new();
    each_window(|h| { if prop(h, MARK) != 0 { left.push(h); } true });
    in_reading_order(&mut left);
    for (i, h) in left.iter().enumerate() {
        plain(*h, (prop(*h, MARK) - 1) as i32);
        medium(*h, (i, left.len()));
    }
}
/// From left to right, then from top to bottom, as they are on the screen now.
fn in_reading_order(windows: &mut [HWND]) {
    windows.sort_by_key(|h| { let r = rect(*h); (r.l, r.t) });
}

/*──────────────── The views ────────────────*/

type When = Option<Instant>;
/// Seconds since then; endless when it never was.
fn since(t: When) -> f64 {
    t.map_or(f64::INFINITY, |t| t.elapsed().as_secs_f64())
}

#[derive(Default)]
struct View {
    tool: String,
    programs: String,
    title: String,
    parked: bool,                 // it is scrolled out of sight
    moved_at: When,               // when its sheet last went somewhere else
    x: f64, y: f64, w: f64, h: f64, // the sheet, in page pixels
    small_at_page: [f64; 4],      // the same, before it filled the workspace
    full: bool, page_full: bool,  // it is maximized; the page made room for that
    undo: bool,                   // to be put back from maximized
    hush_at: When, changed_at: When, // unseen while it changes size
    window: HWND,
    coming: HWND,                 // its window, while the app is still loading
    quiet_at: When,               // when that last didn't answer
    style: i32,
    alpha: i32,
    through: bool,
    edge: Rect,                   // what is cut off around the content
    has_edge: bool,
    placed: bool,                 // it has the size and place its sheet asks for
    clip: String, asked: String,
    holes: String, holes_cut: String, // where other views lie over it: x,y,w,h/...
    used: bool,                   // the user works in it
    asked_at: When,
    state: String,
    cut_w: i32, cut_h: i32,
    show: String,                 // changes when the user wants it back
    before: HashSet<HWND>,        // windows that were there before Open
    skip: HashSet<HWND>,          // windows that stay on the desktop
    want: HWND,                   // the one the user picked, or 0
    old: HashSet<HWND>, now: HashSet<HWND>, // windows a few seconds ago, to tell new ones
    since: When, small_at: When, back_at: When, now_at: When, left_at: When, show_at: When, drop_at: When,
    grab: bool, dragged: bool,    // the mouse went down on it; it moves with the mouse
    grab_at: Rect,
    drop: String,                 // where it was let go, until the page knows
    min: bool, small: bool, swept: bool, call: bool,
}

#[derive(Default)]
struct Screens {
    views: Vec<View>,
    studio_pid: u32,
    studio_window: HWND,
    places: bool, // this is the helper that places windows, not the one that copies them
    page: [f64; 2],
    scale: f64,
    covered: bool,
    was_down: bool,
    room: [f64; 4], // the whole workspace
    shielded: bool,
    page_at: Pt, // where Taricha was, and when it last moved
    page_moved: When,
    dragging: bool,
    looked_at: When,
    guests: Vec<Guest>,
    carried: bool,        // the user is moving or resizing Taricha itself
    lifted: (HWND, Rect), // the window the user is moving, and where it was
}

fn px(n: f64) -> i32 { n as i32 }

/// A connected app: its windows on the desktop may be put inside.
struct Guest { tool: String, programs: Vec<String>, title: String }
impl Guest {
    fn owns(&self, h: HWND) -> bool { belongs(h, &self.programs, &self.title) }
}

/// A main window of one of these programs. All in small letters.
fn belongs(h: HWND, programs: &[String], wanted: &str) -> bool {
    if !visible(h) || !own_window(h) {
        return false;
    }
    let t = title(h);
    !t.is_empty() && t.to_lowercase().contains(wanted) && !cloaked(h) && programs.contains(&program_of(h).to_lowercase())
}

/// Gives a window a medium size in the middle of the screen: three quarters as
/// wide and high as the screen without the taskbar. A step further when
/// another window is exactly there, or it would cover that one. Of several that
/// leave together (`spot`: which one, of how many) each gets a place beside the
/// others: at the medium size the front one would hide the rest.
fn medium(h: HWND, spot: (usize, usize)) {
    let mut s = Rect::default();
    unsafe { SystemParametersInfoW(0x30, 0, &mut s, 0); }
    let (x, y) = ((s.r - s.l) / 8, (s.b - s.t) / 8);
    let mut there = Vec::new();
    each_window(|o| { if o != h && visible(o) && !iconic(o) { there.push(rect(o)); } true });
    let mut step = 0;
    while step < 160 && there.iter().any(|r| r.l == s.l + x + step && r.t == s.t + y + step) {
        step += 40;
    }
    let mut p = Placement { length: size_of::<Placement>() as u32, ..Default::default() };
    unsafe { GetWindowPlacement(h, &mut p); }
    (p.flags, p.show) = (0, if visible(h) { 1 } else { 0 });
    p.normal = if spot.1 < 2 {
        Rect { l: x + step, t: y + step, r: s.r - s.l - x + step, b: s.b - s.t - y + step }
    } else {
        beside(s.r - s.l, s.b - s.t, spot)
    };
    unsafe { SetWindowPlacement(h, &p); }
}

/// One of `of` equal places on a screen of this size, in rows of the same length.
fn beside(w: i32, h: i32, (i, of): (usize, usize)) -> Rect {
    let across = (of as f64).sqrt().ceil() as i32;
    let down = (of as i32 + across - 1) / across;
    let gap = w / 80;
    let top = if down == 1 { h / 8 } else { gap };
    let (wide, high) = ((w - gap) / across - gap, (h - 2 * top + gap) / down - gap);
    let (l, t) = (gap + (i as i32 % across) * (wide + gap), top + (i as i32 / across) * (high + gap));
    Rect { l, t, r: l + wide, b: t + high }
}

impl Screens {
    fn held(&self, h: HWND) -> bool {
        self.views.iter().any(|v| v.window == h)
    }

    /// The windows on the desktop that may be put inside, with their app.
    fn outside(&self) -> Vec<(&str, HWND)> {
        let mut all = Vec::new();
        each_window(|h| {
            if !self.held(h) && let Some(g) = self.guests.iter().find(|g| g.owns(h)) {
                all.push((g.tool.as_str(), h));
            }
            true
        });
        all
    }

    /// A window of a connected app was let go over the workspace: the page asks
    /// whether it goes inside. Taricha comes up, or the window hides the question.
    fn dropped(&mut self) -> Option<String> {
        let mut news = None;
        for (end, h) in std::mem::take(&mut *lock(&MOVES)) {
            if h == self.studio_window && h != 0 {
                self.carried = !end;
                self.page_moved = Some(Instant::now());
                continue;
            }
            if !end {
                self.lifted = (h, rect(h));
                continue;
            }
            let (lifted, a) = std::mem::take(&mut self.lifted);
            let (b, studio) = (rect(h), self.studio());
            let (dx, dy, ex, ey) = (b.l - a.l, b.t - a.t, b.r - a.r, b.b - a.b);
            // A side that stays where it was means resizing.
            let moved = dx.abs() + dy.abs() > 10 && (dx == 0 || ex != 0) && (dy == 0 || ey != 0);
            if lifted != h || !moved || self.held(h) || studio == 0 || iconic(studio) {
                continue;
            }
            let Some(tool) = self.guests.iter().find(|g| g.owns(h)).map(|g| g.tool.clone()) else { continue };
            let (origin, mut p) = (self.page_origin(studio), Pt::default());
            unsafe { GetCursorPos(&mut p); }
            let [x, y] = [p.x - origin.x, p.y - origin.y].map(|n| f64::from(n) / self.scale);
            let [l, t, w, t2] = self.room;
            if x < l || y < t || x > l + w || y > t + t2 || !self.shows_at(studio, h, p) {
                continue;
            }
            raise(studio);
            news = Some(format!("dropped\t{tool}\t{h}\t{}", base64(title(h).as_bytes())));
        }
        news
    }

    /// Nothing but `h` and apps inside lies over Taricha at this place.
    fn shows_at(&self, studio: HWND, h: HWND, p: Pt) -> bool {
        let mut top = 0;
        each_window(|w| {
            let r = rect(w);
            let there = w != h && !self.held(w) && visible(w) && !iconic(w) && !cloaked(w) && long(w, EX_STYLE) & THROUGH == 0
                && p.x >= r.l && p.x < r.r && p.y >= r.t && p.y < r.b;
            if there { top = w; }
            !there
        });
        top == studio
    }

    /// The named programs' main window: the one used last, or else the
    /// biggest. A splash screen has no minimize button.
    fn find(&self, programs: &str, wanted: &str, skip: &HashSet<HWND>) -> HWND {
        let programs: Vec<String> = programs.split(',').map(str::to_lowercase).collect();
        let wanted = wanted.to_lowercase();
        let (mut best, mut size) = (0, -1i64);
        each_window(|h| {
            if self.held(h) || skip.contains(&h) || !belongs(h, &programs, &wanted) {
                return true;
            }
            let r = rect(h);
            let small = iconic(h);
            if !small && r.r - r.l >= 400 && r.b - r.t >= 300 {
                best = h;
                return false;
            }
            let s = if small { 0 } else { i64::from(r.r - r.l) * i64::from(r.b - r.t) };
            if s > size {
                size = s;
                best = h;
            }
            true
        });
        best
    }

    /// The window the user picked, if it is still one of this app's.
    fn chosen(&self, h: HWND, programs: &str, wanted: &str) -> HWND {
        let programs: Vec<String> = programs.split(',').map(str::to_lowercase).collect();
        if is_window(h) && !self.held(h) && belongs(h, &programs, &wanted.to_lowercase()) { h } else { 0 }
    }

    /// Taricha's window. Under WSL it is drawn by msrdc.exe.
    fn studio(&mut self) -> HWND {
        if self.studio_window != 0 && is_window(self.studio_window) {
            return self.studio_window;
        }
        let mut found = 0;
        each_window(|h| {
            if !visible(h) || !title(h).starts_with("Taricha") {
                return true;
            }
            if if self.studio_pid != 0 { pid(h) != self.studio_pid } else { program_of(h) != "msrdc" } {
                return true;
            }
            found = h;
            false
        });
        // Left on top by a helper that was ended by force. (The copying helper
        // would undo `shield` with this.)
        if found != 0 && self.places && long(found, EX_STYLE) & ON_TOP != 0 {
            stack(found, NOT_TOPMOST);
        }
        self.studio_window = found;
        found
    }

    /// Where Taricha's page starts on the screen. A Windows build draws the
    /// page in the client area. Under WSL the window also holds a title bar and
    /// a shadow: equal left and right, and 3 pixels more at the bottom.
    fn page_origin(&self, studio: HWND) -> Pt {
        if self.studio_pid != 0 {
            let mut p = Pt::default();
            unsafe { ClientToScreen(studio, &mut p); }
            return p;
        }
        let r = rect(studio);
        let side = round((f64::from(r.r - r.l) - self.page[0] * self.scale) / 2.0).max(0);
        Pt { x: r.l + side, y: r.b - if side > 0 { side + 3 } else { 0 } - round(self.page[1] * self.scale) }
    }

    fn adopt(&mut self, i: usize, h: HWND) {
        let v = &mut self.views[i];
        v.window = h;
        v.since = Some(Instant::now());
        v.now_at = v.since;
        v.moved_at = v.since;
        v.left_at = None;
        v.now = all_windows();
        v.old = v.now.clone();
        (v.small, v.swept, v.call, v.full, v.undo, v.grab, v.dragged) = Default::default();
        v.drop.clear();
        v.hush_at = None;
        (v.alpha, v.through, v.has_edge) = (-1, false, false);
        v.clip.clear();
        v.asked.clear();
        let style = long(h, EX_STYLE);
        self.views[i].style = style;
        set_prop(h, MARK, style as isize + 1);
        // Windows 11 paints a background, border and shadow for the whole
        // window, also where the window is cut off: a gray box beside the view.
        let mut back = 0;
        if DwmGetWindowAttribute(h, BACKDROP, &mut back, 4) != 0 {
            back = 0;
        }
        set_prop(h, BACK_MARK, back as isize + 1);
        paint(h, 1, -2, 1);
        dwm(h, NO_EFFECTS, 1);
        if iconic(h) || zoomed(h) {
            show(h, 4);
        }
    }

    fn release(&mut self, i: usize, spot: (usize, usize)) {
        let v = &mut self.views[i];
        let h = std::mem::take(&mut v.window);
        v.full = false;
        v.undo = false;
        if h == 0 || !is_window(h) {
            return;
        }
        alpha(h, 255);
        if long(h, EX_STYLE) & ON_TOP != 0 && v.style & ON_TOP == 0 {
            stack(h, NOT_TOPMOST);
        }
        plain(h, v.style);
        medium(h, spot);
    }

    fn look(&mut self, i: usize, a: i32, through: bool) {
        let v = &mut self.views[i];
        if v.alpha == a && v.through == through {
            return;
        }
        let style = v.style | LAYERED | if through { THROUGH } else { 0 };
        if long(v.window, EX_STYLE) != style {
            set_long(v.window, EX_STYLE, style);
        }
        alpha(v.window, a as u8);
        v.alpha = a;
        v.through = through;
    }

    fn take(&mut self, i: usize) {
        let v = &mut self.views[i];
        if v.window != 0 {
            v.coming = 0;
            return;
        }
        let v = &self.views[i];
        let mut h = if v.want == 0 { self.find(&v.programs, &v.title, &v.skip) } else { self.chosen(v.want, &v.programs, &v.title) };
        // Windows shows a copy of a window that hangs, and hides the real one.
        if h == 0 && v.coming != 0 && is_window(v.coming) && hung(v.coming) {
            h = v.coming;
        }
        let v = &mut self.views[i];
        v.coming = 0;
        if h == 0 {
            v.state = "closed".into();
            return;
        }
        // Not while it is still loading: moving it would wait for it. An app
        // that didn't answer has to for a moment: Blender does once and then
        // goes on loading for 10 seconds.
        if !answers(h) {
            v.quiet_at = Some(Instant::now());
        } else if since(v.quiet_at) > 0.25 {
            self.adopt(i, h);
            return;
        }
        v.state = "busy".into();
        v.coming = h;
    }

    /// An app that is loading can't be moved yet (Blender: up to 20 seconds).
    /// Taricha stays above its window until then, so it doesn't show
    /// outside. Not when the user goes on to another app.
    fn shield(&mut self, studio: HWND, front: HWND, front_pid: u32, away: bool) {
        let coming = self.views.iter().filter(|v| v.coming != 0 && since(v.show_at) < 90.0).next_back().map_or(0, |v| v.coming);
        let other = front != 0 && front != studio && !self.held(front) && (coming == 0 || front_pid != pid(coming)) && program_of(front) != "dwm";
        let on = coming != 0 && !away && !other;
        if on == self.shielded {
            return;
        }
        self.shielded = on;
        if on {
            stack(studio, TOPMOST);
            return;
        }
        // Back among the others: below the app the user went to.
        let below = if other { front } else { NOT_TOPMOST };
        stack(studio, below);
        for v in self.views.iter().filter(|v| v.window != 0) {
            stack(v.window, below);
        }
    }

    fn tick(&mut self) {
        if self.views.is_empty() {
            return;
        }
        let studio = self.studio();
        if studio == 0 {
            return;
        }
        // An app that is opening: take its window before it shows outside.
        if since(self.looked_at) > 0.025 {
            self.looked_at = Some(Instant::now());
            for i in 0..self.views.len() {
                if since(self.views[i].left_at) < 60.0 || since(self.views[i].show_at) < 60.0 {
                    self.take(i);
                }
            }
        }
        let away = iconic(studio);
        let down = |k| unsafe { GetAsyncKeyState(k) < 0 };
        self.dragging = down(1) || down(2) || down(4);
        let origin = self.page_origin(studio);
        let mut cursor = Pt::default();
        let (under, front) = unsafe {
            GetCursorPos(&mut cursor);
            (GetAncestor(WindowFromPoint(cursor), 2), GetForegroundWindow())
        };
        let front_pid = if front == 0 { 0 } else { pid(front) };
        self.shield(studio, front, front_pid, away);
        let now = Some(Instant::now());
        if origin != self.page_at {
            self.page_at = origin;
            self.page_moved = now;
        }
        if self.carried && !self.dragging && since(self.page_moved) > 1.0 {
            self.carried = false; // nobody said that it ended
        }
        let settled = since(self.page_moved) > 0.2 && !self.carried;
        // Taricha is on its way: the pictures move with it, the windows would
        // stay behind. All at once, before anything here waits for an app.
        // Minimized: out of sight too.
        if !settled || away {
            for v in self.views.iter_mut().filter(|v| v.window != 0 && v.alpha > 1) {
                alpha(v.window, 1);
                v.alpha = 1;
            }
        }
        let pressed = down(1);
        let press = pressed && !self.was_down;
        self.was_down = pressed;
        for i in 0..self.views.len() {
            let h = self.views[i].window;
            if h != 0 {
                self.follow(i, h, &Now { studio, away, origin, cursor, under, front, front_pid, settled, pressed, press, now });
            }
        }
    }

    /// One view and its window, many times a second.
    fn follow(&mut self, i: usize, h: HWND, n: &Now) {
        let Now { studio, away, origin, cursor, under, front, front_pid, settled, pressed, press, now } = *n;
        if !is_window(h) || !visible(h) {
            // Closed by the user, or hidden. It takes its place again when it
            // comes back, and so does a window that opens later, but not one
            // that was on the desktop beside it. An app that just started may
            // have shown a welcome screen, with its real window behind it.
            self.release(i, (0, 1));
            let v = &mut self.views[i];
            v.want = 0;
            v.state = "closed".into();
            if since(v.since) > 3.0 {
                v.skip = if since(v.show_at) < 30.0 { v.before.clone() } else { v.old.clone() };
                v.skip.remove(&h);
                v.left_at = now;
            }
            return;
        }
        let (scale, covered) = (self.scale, self.covered);
        let v = &mut self.views[i];
        if since(v.now_at) > 3.0 {
            v.old = std::mem::replace(&mut v.now, all_windows());
            v.now_at = now;
        }
        // Also while the mouse is down: the user may be about to drag it.
        if v.has_edge && v.holes != v.holes_cut && !v.parked && !away && answers(h) {
            self.cut(i);
        }
        let v = &mut self.views[i];
        // This comes first: an app that is being dragged may not answer.
        // Dragged by its own title bar: the page shows where it would go.
        if press && under == h && !covered && !v.parked && !away && !zoomed(h) {
            v.grab = true;
            v.dragged = false;
            v.grab_at = rect(h);
        }
        if v.grab {
            let g = rect(h);
            let (dx, dy) = (g.l - v.grab_at.l, g.t - v.grab_at.t);
            let page = |n: i32| px(f64::from(n) / scale);
            let at = format!("{}:{}:{}:{}", page(cursor.x - origin.x), page(cursor.y - origin.y), page(dx), page(dy));
            if pressed {
                // Some apps grow to their smallest size while they move, so the
                // size may change; but a side that stays where it was means
                // resizing.
                let (ex, ey) = (g.r - v.grab_at.r, g.b - v.grab_at.b);
                let moved = dx.abs() + dy.abs() > 10 && !zoomed(h) && !iconic(h);
                v.dragged = moved && (v.dragged || (dx == 0 || ex != 0) && (dy == 0 || ey != 0));
                if v.dragged {
                    v.state = format!("drag:{at}");
                    self.look(i, 255, false);
                    return;
                }
            } else {
                v.grab = false;
                if v.dragged {
                    v.drop = at;
                    v.drop_at = now;
                }
                v.dragged = false;
            }
        }
        if !v.drop.is_empty() && since(v.drop_at) < 1.0 {
            v.state = format!("drop:{}", v.drop);
            return;
        }
        v.drop.clear();
        // The page needs a moment to rearrange.
        if since(v.drop_at) < 0.12 {
            v.state = "live".into();
            return;
        }
        if hung(h) {
            v.state = "busy".into();
            return;
        }
        // The calls below wait for the app: not while it is at work.
        if !answers(h) {
            return;
        }
        if iconic(h) {
            // Minimized together with Taricha, here or by Windows+D: comes
            // back with it. The page may have been told already (call).
            if away && !v.swept && (!v.small || since(v.small_at) < 0.6) {
                v.swept = true;
                v.call = v.small;
            }
            if !away && v.swept {
                v.swept = false;
                v.small = false;
                show(h, if v.full { 9 } else { 4 });
                return;
            }
            // Minimized while it fills the workspace: back beside the others.
            if v.full && !v.min && !away {
                v.full = false;
                v.undo = true;
                v.changed_at = now;
                v.back_at = now;
                show(h, 4);
                return;
            }
            // It was still minimizing when it was put back.
            if !v.min && !away && since(v.back_at) < 0.3 {
                show(h, 4);
                return;
            }
            if !v.small {
                v.small = true;
                v.small_at = now;
            }
            v.grab = false;
            v.dragged = false;
            v.state = if v.swept && !v.call { "parked" } else { "minimized" }.into();
            return;
        }
        // Windows gives the focus to the next window when Taricha is minimized,
        // which is an app inside: it has to go down too, or it is in the front
        // with nothing around it.
        if away {
            v.state = "parked".into();
            if v.small {
                show(studio, 9); // the user brought it back, as from the taskbar: Taricha too
            } else {
                v.swept = true;
                v.call = false;
                self.look(i, 1, true);
                show(h, if unsafe { GetForegroundWindow() } == h { 6 } else { 7 });
            }
            return;
        }
        v.small = false;
        v.swept = false;
        let using = front == h || front_pid != 0 && front != studio && front_pid == pid(h) && !self.held(front) && !own_window(front) && {
            let top = unsafe { GetAncestor(front, 3) };
            !self.held(top) || top == h
        };
        let v = &mut self.views[i];
        v.used = using;
        if v.parked {
            // Reached another way, such as Alt+Tab: ask the page to show it.
            v.state = if using || v.call { "wanted" } else { "parked" }.into();
            self.look(i, 1, true);
            return;
        }
        let live = !covered && (using || under == h);
        v.call = false;
        if press && live && under == h && on_maximize(h, cursor) {
            v.hush_at = now;
            v.changed_at = None;
        }
        let big = zoomed(h);
        // Let go at the top of the screen, where Windows maximizes it.
        if big && !v.full && since(v.drop_at) < 1.0 {
            v.undo = true;
        }
        if v.undo {
            if big {
                show(h, 4);
            } else if since(v.back_at) > 0.3 {
                v.undo = false;
            }
        } else if big != v.full {
            // Its maximize button. An app that starts maximized is put back.
            let new = since(v.since) < 2.0;
            if big && (!live || new) {
                v.undo = true;
                show(h, 4);
            } else {
                v.full = big;
                v.changed_at = now;
            }
        }
        let v = &self.views[i];
        // While the user drags its edge in the page (covered) it follows, but
        // not faster than an app can draw.
        if !self.dragging || covered && since(v.asked_at) > 0.1 || !v.has_edge || v.full != v.page_full {
            self.fit(i, origin);
        }
        // Its own window shows, smooth as ever; the picture is for when the
        // Taricha has something over it, or either of them is on its way.
        let dragged = self.views.iter().any(|v| v.dragged);
        let v = &self.views[i];
        let there = since(v.moved_at) > if v.placed { 0.06 } else { 0.5 };
        let shows = settled && (live || !covered && !dragged && there);
        let hushed = shows && hush(&mut self.views[i], pressed);
        self.look(i, if shows && !hushed { 255 } else { 1 }, covered);
        if self.shielded {
            if !above(h, studio) {
                stack(h, TOPMOST);
            }
        } else if front == studio && !covered && !above(h, studio) {
            stack(h, TOPMOST);
            stack(h, NOT_TOPMOST);
        } else if front == h {
            self.under(h, studio);
        }
        let v = &mut self.views[i];
        if v.state != "denied" {
            v.state = if live { "live" } else { "ok" }.into();
        }
    }

    /// The app was brought to the front: bring Taricha up right behind it.
    fn under(&self, h: HWND, studio: HWND) {
        let mut w = near_window(h, 2);
        while w != 0 {
            if w == studio {
                return;
            }
            if !(!visible(w) || self.held(w) || iconic(w) || cloaked(w) || title(w).is_empty() || pid(w) == pid(h) && !own_window(w)) {
                stack(studio, h);
                return;
            }
            w = near_window(w, 2);
        }
    }

    /// Size and move the window so its content covers the sheet, and cut off
    /// the rest.
    fn fit(&mut self, i: usize, origin: Pt) {
        let (scale, room) = (self.scale, self.room);
        let v = &mut self.views[i];
        let h = v.window;
        let w = rect(h);
        let (mut p, mut inner) = (Pt::default(), Rect::default());
        unsafe {
            GetClientRect(h, &mut inner);
            ClientToScreen(h, &mut p);
        }
        inner = Rect { l: p.x, t: p.y, r: inner.r + p.x, b: inner.b + p.y };
        if iconic(h) || v.undo && zoomed(h) || inner.r <= inner.l {
            return;
        }
        // The page needs a moment to make room, or to take it back.
        let [sx, sy, sw, sh] = if v.full && !v.page_full {
            room
        } else if !v.full && v.page_full && v.small_at_page[2] > 0.0 {
            v.small_at_page
        } else {
            [v.x, v.y, v.w, v.h]
        };
        let style = long(h, STYLE);
        // Only what the app draws itself. Windows keeps an edge around it that
        // nobody paints while the window is cut: old bits of picture stay there.
        // The title bar stays, for its buttons. So does the size border, out of
        // sight: without it Windows draws the bar wider than the app.
        if v.full || style & TITLE_BAR == TITLE_BAR && inner.t - w.t > 12 {
            inner.t = w.t; // the title bar starts at the very top, also when maximized
        }
        v.edge = Rect { l: inner.l - w.l, t: inner.t - w.t, r: w.r - inner.r, b: w.b - inner.b };
        v.has_edge = true;
        let (cx, cy) = (round(sw * scale).max(1), round(sh * scale).max(1));
        let (x, y) = (origin.x + round(sx * scale) - v.edge.l, origin.y + round(sy * scale) - v.edge.t);
        let (ww, wh) = (cx + v.edge.l + v.edge.r, cy + v.edge.t + v.edge.b);
        v.cut_w = cx;
        v.cut_h = cy;
        let v = &mut self.views[i];
        v.placed = w.l == x && w.t == y && w.r - w.l == ww && w.b - w.t == wh;
        if !v.placed {
            // NO_ASK: also below the smallest size the app wants, or it sticks out.
            let ask = format!("{x},{y},{ww},{wh}");
            if ask != v.asked || since(v.asked_at) > 1.0 {
                v.asked = ask;
                v.asked_at = Some(Instant::now());
                if unsafe { SetWindowPos(h, 0, x, y, ww, wh, NO_Z | NO_ACTIVATE | NO_ASK | ASYNC) } == 0 {
                    v.state = "denied".into();
                } else if v.state == "denied" {
                    v.state = "ok".into();
                }
            }
        }
        self.cut(i);
    }

    /// Below 1 for an app that Windows enlarges for a sharp screen: it counts
    /// and draws in its own, bigger pixels.
    fn own_scale(&mut self, h: HWND) -> f64 {
        let studio = self.studio();
        (f64::from(dpi(h)) / f64::from(dpi(studio).max(1))).min(1.0)
    }

    /// What shows of the window: the size of its view, without the places where
    /// other views lie over it. The mouse goes to those there.
    fn cut(&mut self, i: usize) {
        let h = self.views[i].window;
        let own = self.own_scale(h);
        let scale = self.scale;
        let v = &mut self.views[i];
        let (cx, cy, edge) = (v.cut_w, v.cut_h, v.edge);
        let holes = if v.full || v.page_full { "" } else { v.holes.as_str() };
        v.holes_cut = v.holes.clone();
        let clip = format!("{},{},{cx},{cy},{holes}", edge.l, edge.t);
        let mut had = Rect::default();
        if clip == v.clip && unsafe { GetWindowRgnBox(h, &mut had) } != 0 { // some apps drop it
            return;
        }
        let corner = px(14.0 * scale * own); // the corners of its view: --radius-panel in style.css, less the border
        let area = |l: f64, t: f64, w: f64, b: f64, round: i32| unsafe {
            CreateRoundRectRgn(px(l * own), px(t * own), px((l + w) * own) + 1, px((t + b) * own) + 1, round, round)
        };
        let region = area(edge.l.into(), edge.t.into(), cx.into(), cy.into(), corner);
        for hole in holes.split('/').filter(|h| !h.is_empty()) {
            let n: Vec<f64> = hole.split(',').map(num).collect();
            let part = area(f64::from(edge.l) + (n[0] - v.x) * scale, f64::from(edge.t) + (n[1] - v.y) * scale, n[2] * scale, n[3] * scale, 2 * corner);
            unsafe {
                CombineRgn(region, region, part, 4); // without it
                DeleteObject(part);
            }
        }
        v.clip = clip;
        unsafe {
            if SetWindowRgn(h, region, 1) == 0 { // Windows only keeps it when it took it
                DeleteObject(region);
            }
        }
    }

    /// watch <page width> <page height> <scale> <workspace x|y|w|h> <tool|programs|title;...>
    /// The connected apps. Answers their windows on the desktop, as
    /// <tool,window,title in base64;...>, and from now on "dropped" is told.
    fn watch(&mut self, a: &[&str]) -> String {
        (self.page, self.scale) = ([num(a[1]), num(a[2])], num(a[3]));
        let room: Vec<f64> = a[4].split('|').map(num).collect();
        self.room = [room[0], room[1], room[2], room[3]];
        self.guests = a[5].split(';').filter(|s| !s.is_empty()).map(|item| {
            let f: Vec<&str> = item.split('|').collect();
            Guest { tool: f[0].into(), programs: f[1].split(',').map(str::to_lowercase).collect(), title: f[2].to_lowercase() }
        }).collect();
        let all: Vec<String> = self.outside().iter().map(|(tool, h)| format!("{tool},{h},{}", base64(title(*h).as_bytes()))).collect();
        format!("ok\t{}", all.join(";"))
    }

    /// place <page width> <page height> <scale> <covered 0|1> <tool|programs|title|parked|x|y|w|h|show|fresh|full|holes|window;...> <workspace x|y|w|h>
    /// parked: 0 in sight, 1 out of sight, 2 minimized. A new number in show
    /// asks for the window back; with fresh 1 only a window opened from now on
    /// counts, and with a window only that one. Answers one <state, with +full when maximized,window,left,top,
    /// width,height> per tool: what to copy.
    fn place(&mut self, a: &[&str]) -> String {
        self.page = [num(a[1]), num(a[2])];
        self.scale = num(a[3]);
        self.covered = a[4] == "1";
        let room: Vec<f64> = a[6].split('|').map(num).collect();
        self.room = [room[0], room[1], room[2], room[3]];
        let mut order = Vec::new();
        for item in a[5].split(';').filter(|s| !s.is_empty()) {
            let f: Vec<&str> = item.split('|').collect();
            let at = self.views.iter().position(|v| v.tool == f[0]);
            let i = at.unwrap_or_else(|| {
                self.views.push(View { alpha: -1, state: "closed".into(), ..Default::default() });
                self.views.len() - 1
            });
            let v = &mut self.views[i];
            (v.tool, v.programs, v.title, v.holes) = (f[0].into(), f[1].into(), f[2].into(), f[11].into());
            (v.parked, v.page_full) = (f[3] != "0", f[10] == "1");
            if at.is_none() || f[8] != v.show {
                v.show = f[8].into();
                v.show_at = Some(Instant::now());
                v.before = all_windows();
                v.want = f.get(12).and_then(|w| w.parse().ok()).unwrap_or(0);
                (v.small, v.swept) = Default::default();
                v.left_at = None;
                if v.full && !v.page_full {
                    v.full = false;
                    v.undo = true;
                    v.changed_at = v.show_at;
                }
                if v.window == 0 {
                    v.skip = if f[9] == "1" { v.before.clone() } else { HashSet::new() };
                } else if iconic(v.window) {
                    show(v.window, 4);
                }
            }
            let min = f[3] == "2";
            if min && !v.min && v.window != 0 && !iconic(v.window) {
                show(v.window, 7);
                v.small = true;
                v.small_at = Some(Instant::now());
            }
            v.min = min;
            if !v.parked {
                let at = (num(f[4]), num(f[5]), num(f[6]), num(f[7]));
                if at != (v.x, v.y, v.w, v.h) {
                    v.moved_at = Some(Instant::now());
                }
                (v.x, v.y, v.w, v.h) = at;
                if !v.page_full && !v.full {
                    v.small_at_page = [v.x, v.y, v.w, v.h];
                }
            }
            order.push(f[0].to_string());
        }
        for i in (0..self.views.len()).rev() {
            if !order.contains(&self.views[i].tool) {
                // The user wants it on the desktop.
                let h = self.views[i].window;
                self.release(i, (0, 1));
                if h != 0 && is_window(h) && self.views[i].style & ON_TOP == 0 { // and not behind Taricha
                    raise(h);
                }
                self.views.remove(i);
            }
        }
        if !order.is_empty() && self.studio() == 0 {
            return "no-studio".into();
        }
        for i in 0..self.views.len() {
            self.take(i);
        }
        self.tick();
        let mut states = Vec::new();
        for tool in &order {
            let Some(v) = self.views.iter_mut().find(|v| v.tool == *tool) else { continue };
            let more = if v.full && (v.state == "ok" || v.state == "live") { "+full" } else { "" };
            let used = if v.used && v.state == "live" { "+used" } else { "" };
            states.push(format!("{}{more}{used},{},{},{},{},{}", v.state, v.window, v.edge.l, v.edge.t, v.cut_w, v.cut_h));
            if v.state.starts_with("drop:") {
                v.drop.clear();
                v.drop_at = Some(Instant::now());
                v.state = "live".into();
            }
        }
        format!("ok\t{}", states.join(";"))
    }

    /// spot <tool>: where its view is, as Blender takes it: left and bottom
    /// edge counted from the bottom of the screen, width and height without
    /// title bar.
    fn spot(&mut self, tool: &str) -> String {
        let studio = self.studio();
        let scale = self.scale;
        let Some(v) = self.views.iter().find(|v| studio != 0 && v.tool == tool && !v.parked && v.w * scale >= 200.0 && v.h * scale >= 200.0) else { return "closed".into() };
        let o = self.page_origin(studio);
        let (w, h, bar) = (px(v.w * scale), px(v.h * scale), (31 * dpi(studio) / 96) as i32);
        let screen = unsafe { GetSystemMetrics(1) };
        format!("ok\t{},{},{w},{}", o.x + px(v.x * scale), screen - o.y - px(v.y * scale) - h, h - bar)
    }

    fn focus(&self, tool: &str) -> String {
        let f: Vec<&str> = tool.split('|').collect();
        let picked = f.get(3).and_then(|w| w.parse().ok()).unwrap_or(0);
        let h = match self.views.iter().find(|v| v.tool == f[0] && v.window != 0) {
            _ if picked != 0 => self.chosen(picked, f[1], f[2]),
            Some(v) => v.window,
            None => self.find(f[1], f[2], &HashSet::new()),
        };
        if h == 0 {
            return "closed".into();
        }
        if iconic(h) {
            show(h, 9);
        }
        unsafe { SwitchToThisWindow(h, 1); }
        "ok".into()
    }

    /// Every window back on the desktop.
    fn end(&mut self) {
        // First make all of them visible, which waits for none; the rest of it
        // can wait for an app that is at work, so those go last.
        for v in self.views.iter().filter(|v| v.window != 0) {
            alpha(v.window, 255);
        }
        let mut all: Vec<HWND> = self.views.iter().map(|v| v.window).filter(|h| *h != 0 && is_window(*h)).collect();
        in_reading_order(&mut all);
        for busy in [false, true] {
            for i in 0..self.views.len() {
                let h = self.views[i].window;
                if h != 0 && (busy || answers(h)) {
                    self.release(i, (all.iter().position(|o| *o == h).unwrap_or(0), all.len()));
                }
            }
        }
        self.views.clear();
        let studio = self.studio();
        if self.shielded {
            self.shield(studio, 0, 0, false);
        }
        // When Taricha's window goes, Windows brings the program used before
        // it to the front, over these.
        for _ in 0..40 {
            if !is_window(studio) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        std::thread::sleep(std::time::Duration::from_millis(150));
        all.iter().filter(|h| long(**h, EX_STYLE) & ON_TOP == 0).for_each(|h| raise(*h));
    }
}

/// How things stand on the screen in one round of `tick`.
struct Now { studio: HWND, away: bool, origin: Pt, cursor: Pt, under: HWND, front: HWND, front_pid: u32, settled: bool, pressed: bool, press: bool, now: When }

/// Windows first makes the app as big as the screen. From the press on its
/// maximize button until it has its new size, only the picture shows.
fn hush(v: &mut View, pressed: bool) -> bool {
    if v.hush_at.is_none() {
        return false;
    }
    let done = if v.changed_at.is_some() {
        let s = since(v.changed_at);
        s > 0.06 && v.full == v.page_full || s > 0.4
    } else {
        !pressed && since(v.hush_at) > 0.4
    };
    if done {
        v.hush_at = None;
    }
    !done
}

/*──────────────── Pictures ────────────────*/

/// A picture in memory that Windows can draw in: four bytes a dot, top row first.
struct Canvas { dc: isize, bitmap: isize, before: isize, bits: *mut u8, w: i32, h: i32 }
impl Canvas {
    fn new(w: i32, h: i32) -> Option<Self> {
        let info = BitmapInfo { size: 40, w, h: -h, planes: 1, bits: 32, ..Default::default() };
        let mut bits = std::ptr::null_mut();
        unsafe {
            let dc = CreateCompatibleDC(0);
            let bitmap = CreateDIBSection(dc, &info, 0, &mut bits, 0, 0);
            if bitmap == 0 || bits.is_null() {
                DeleteDC(dc);
                return None;
            }
            Some(Self { dc, bitmap, before: SelectObject(dc, bitmap), bits, w, h })
        }
    }
    fn bytes(&mut self) -> &mut [u8] {
        unsafe { std::slice::from_raw_parts_mut(self.bits, self.w as usize * self.h as usize * 4) }
    }
}
impl Drop for Canvas {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.before);
            DeleteObject(self.bitmap);
            DeleteDC(self.dc);
        }
    }
}

const JPEG: [u8; 16] = [0x01, 0xF4, 0x7C, 0x55, 0x04, 0x1A, 0xD3, 0x11, 0x9A, 0x73, 0x00, 0x00, 0xF8, 0x1E, 0xF3, 0x2E];
const PNG: [u8; 16] = [0x06, 0xF4, 0x7C, 0x55, 0x04, 0x1A, 0xD3, 0x11, 0x9A, 0x73, 0x00, 0x00, 0xF8, 0x1E, 0xF3, 0x2E];
#[repr(C)]
struct Quality { count: usize, id: [u8; 16], values: u32, kind: u32, value: *const u32 }

/// The file of a picture that GDI+ holds; the picture is let go.
fn encode(image: isize, encoder: &[u8; 16]) -> Option<Vec<u8>> {
    let quality = 85u32;
    let id = [0xB5, 0xE4, 0x5B, 0x1D, 0x4A, 0xFA, 0x2D, 0x45, 0x9C, 0xDD, 0x5D, 0xB3, 0x51, 0x05, 0xE7, 0xEB];
    let params = Quality { count: 1, id, values: 1, kind: 4, value: &quality };
    let mut stream = std::ptr::null_mut();
    unsafe {
        if CreateStreamOnHGlobal(0, 1, &mut stream) != 0 {
            GdipDisposeImage(image);
            return None;
        }
        let params = if *encoder == JPEG { (&params as *const Quality).cast() } else { std::ptr::null() };
        let saved = GdipSaveImageToStream(image, stream, encoder, params);
        GdipDisposeImage(image);
        let (mut len, mut memory) = (0u64, 0isize);
        let calls = &*(*stream).calls;
        (calls.seek)(stream, 0, 1, &mut len);
        let mut out = None;
        if saved == 0 && GetHGlobalFromStream(stream, &mut memory) == 0 {
            let from = GlobalLock(memory);
            if !from.is_null() {
                out = Some(std::slice::from_raw_parts(from, len as usize).to_vec());
                GlobalUnlock(memory);
            }
        }
        (calls.release)(stream);
        out
    }
}
fn start_pictures() {
    let mut token = 0;
    GdiplusStartup(&mut token, &[1, 0, 0], std::ptr::null_mut());
}

/// What the last picture of a window looked like: a number for each tile.
struct Seen { w: usize, h: usize, tiles: Vec<u64> }
const TILE: usize = 64;

fn tiles(bytes: &[u8], stride: usize, l: usize, t: usize, w: usize, h: usize) -> Seen {
    let across = w.div_ceil(TILE);
    let mut tiles = vec![0u64; across * h.div_ceil(TILE)];
    for y in 0..h {
        let from = (t + y) * stride + l * 4;
        let sums = &mut tiles[y / TILE * across..][..across];
        for (sum, dots) in sums.iter_mut().zip(bytes[from..from + w * 4].chunks(TILE * 4)) {
            for two in dots.chunks(8) {
                let mut b = [0; 8];
                b[..two.len()].copy_from_slice(two);
                *sum = sum.wrapping_mul(1_000_003).wrapping_add(u64::from_le_bytes(b));
            }
        }
    }
    Seen { w, h, tiles }
}
/// The part that differs: left, top, width, height. None: nothing does.
fn changed(a: &Seen, b: &Seen) -> Option<[usize; 4]> {
    let across = b.w.div_ceil(TILE);
    let mut part: Option<[usize; 4]> = None;
    for (i, _) in a.tiles.iter().zip(&b.tiles).enumerate().filter(|(_, (a, b))| a != b) {
        let (x, y) = (i % across, i / across);
        let p = part.get_or_insert([x, y, x, y]);
        *p = [p[0].min(x), p[1].min(y), p[2].max(x), p[3].max(y)];
    }
    part.map(|p| [p[0] * TILE, p[1] * TILE, ((p[2] + 1) * TILE).min(b.w) - p[0] * TILE, ((p[3] + 1) * TILE).min(b.h) - p[1] * TILE])
}

#[derive(Default)]
struct Camera { canvas: Option<Canvas>, last: HashMap<HWND, Seen> }

impl Camera {
    /// shot <window> <left> <top> <width> <height> <again 0|1> <parts 0|1>:
    /// "same" when nothing changed, else "ok <its size on the screen>". With
    /// parts, "part <the same> <x,y,width,height of the whole>" and only what
    /// changed, when that is less than half of it.
    fn shot(&mut self, screens: &mut Screens, a: &[&str]) -> String {
        let h: HWND = a[1].parse().unwrap_or(0);
        if !is_window(h) {
            return "closed".into();
        }
        if iconic(h) || hung(h) {
            return "busy".into();
        }
        let w = rect(h);
        let (ww, wh) = (w.r - w.l, w.b - w.t);
        let own = screens.own_scale(h);
        let at = |i: usize| px(f64::from(a[i].parse::<i32>().unwrap_or(0)) * own);
        let (l, t) = (at(2).max(0), at(3).max(0));
        let (r, b) = ((at(2) + at(4)).min(px(f64::from(ww) * own)), (at(3) + at(5)).min(px(f64::from(wh) * own)));
        if r - l < 1 || b - t < 1 || ww > 16384 || wh > 16384 {
            return "busy".into();
        }
        if self.canvas.as_ref().is_none_or(|c| c.w != ww || c.h != wh) {
            self.canvas = None; // the old one goes first
            self.canvas = Canvas::new(ww, wh);
        }
        let Some(canvas) = &mut self.canvas else { return "busy".into() };
        canvas.bytes().fill(0);
        unsafe {
            if PrintWindow(h, canvas.dc, 2) == 0 {
                return "denied".into();
            }
            GdiFlush();
        }
        let stride = ww as usize * 4;
        let now = tiles(canvas.bytes(), stride, l as usize, t as usize, (r - l) as usize, (b - t) as usize);
        let whole = [0, 0, now.w, now.h];
        let mut part = whole;
        if let Some(last) = self.last.get(&h).filter(|s| a[6] == "0" && s.w == now.w && s.h == now.h) {
            match changed(last, &now) {
                None => return "same".into(),
                Some(p) if a[7] == "1" && p[2] * p[3] * 2 < now.w * now.h => part = p,
                Some(_) => {}
            }
        }
        let from = (t as usize + part[1]) * stride + (l as usize + part[0]) * 4;
        let mut image = 0;
        GdipCreateBitmapFromScan0(part[2] as i32, part[3] as i32, stride as i32, 0x22009, canvas.bytes()[from..].as_ptr(), &mut image);
        let Some(jpeg) = encode(image, &JPEG) else { return "busy".into() };
        let size = (now.w, now.h);
        if self.last.len() > 50 {
            self.last.clear();
        }
        self.last.insert(h, now);
        // How big it is on the screen: an app that Windows enlarges has fewer dots.
        let real = |n: usize| round(n as f64 / own);
        let real = format!("{},{}", real(size.0), real(size.1));
        if part == whole {
            format!("ok\t{real}\t{}", base64(&jpeg))
        } else {
            format!("part\t{real}\t{},{},{},{}\t{}", part[0], part[1], size.0, size.1, base64(&jpeg))
        }
    }
}

/// icon <the program's path, base64>: its icon as a PNG.
fn icon_of(path: &str) -> String {
    let path = String::from_utf8(unbase64(path)).unwrap_or_default();
    let (mut icon, mut id) = (0, 0);
    if unsafe { PrivateExtractIconsW(wide(&path).as_ptr(), 0, 48, 48, &mut icon, &mut id, 1, 0) } != 1 || icon == 0 {
        return "none".into();
    }
    const SIDE: usize = 48;
    let mut dots = vec![0u8; SIDE * SIDE * 4];
    let mut image = 0;
    unsafe {
        let mut parts = IconInfo::default();
        if GetIconInfo(icon, &mut parts) != 0 {
            let mut info = BitmapInfo { size: 40, w: SIDE as i32, h: -(SIDE as i32), planes: 1, bits: 32, ..Default::default() };
            let dc = GetDC(0);
            if parts.color != 0 {
                GetDIBits(dc, parts.color, 0, SIDE as u32, dots.as_mut_ptr(), &mut info, 0);
            }
            ReleaseDC(0, dc);
            DeleteObject(parts.color);
            DeleteObject(parts.mask);
        }
    }
    // An old icon has no see-through dots of its own: Windows works them out.
    if dots.chunks(4).any(|d| d[3] != 0) {
        GdipCreateBitmapFromScan0(SIDE as i32, SIDE as i32, SIDE as i32 * 4, 0x26200A, dots.as_ptr(), &mut image);
    } else {
        GdipCreateBitmapFromHICON(icon, &mut image);
    }
    let png = encode(image, &PNG);
    unsafe { DestroyIcon(icon); }
    png.map_or("none".into(), |p| format!("ok\t{}", base64(&p)))
}

const ABC: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
fn base64(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for c in bytes.chunks(3) {
        let n = c.iter().fold(0u32, |n, b| (n << 8) | u32::from(*b)) << (8 * (3 - c.len()));
        for i in 0..4 {
            out.push(if i <= c.len() { ABC[(n >> (18 - 6 * i)) as usize & 63] as char } else { '=' });
        }
    }
    out
}
fn unbase64(s: &str) -> Vec<u8> {
    let (mut out, mut n, mut bits) = (Vec::new(), 0u32, 0);
    for v in s.bytes().filter_map(|c| ABC.iter().position(|a| *a == c)) {
        n = (n << 6) | v as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((n >> bits) as u8);
        }
    }
    out
}

/*──────────────── Requests ────────────────*/

fn num(s: &str) -> f64 {
    s.parse().expect("not a number")
}
/// Also after a panic: the next round looks at everything again.
fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}
/// A strange request or window must not end the helper: it holds windows.
fn safely<T>(f: impl FnOnce() -> T) -> Option<T> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).ok()
}
fn send(line: &str) {
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{line}");
    let _ = out.flush();
}

static SCREENS: Mutex<Option<Screens>> = Mutex::new(None);
fn screens<T>(f: impl FnOnce(&mut Screens) -> T) -> T {
    f(lock(&SCREENS).get_or_insert_default())
}

/// Windows says at once when a held window moves, closes or is minimized.
fn listen(hooks: &mut HashMap<u32, [isize; 3]>) {
    extern "system" fn woken(_: isize, _: u32, _: HWND, _: i32, _: i32, _: u32, _: u32) {}
    let pids: HashSet<u32> = screens(|s| s.views.iter().filter(|v| v.window != 0).map(|v| pid(v.window)).collect());
    hooks.retain(|p, h| {
        let stays = pids.contains(p);
        if !stays {
            h.iter().for_each(|h| unsafe { UnhookWinEvent(*h); });
        }
        stays
    });
    for p in pids.into_iter().filter(|p| *p != 0) {
        hooks.entry(p).or_insert_with(|| [(0x16, 0x17), (0x8001, 0x8003), (0x800B, 0x800B)].map(|(a, b)| unsafe { SetWinEventHook(a, b, 0, woken, p, 0, 0) }));
    }
}

/// Windows the user started (false) or stopped (true) moving or resizing.
static MOVES: Mutex<Vec<(bool, HWND)>> = Mutex::new(Vec::new());
extern "system" fn moving(_: isize, event: u32, h: HWND, _: i32, _: i32, _: u32, _: u32) {
    lock(&MOVES).push((event == 0x0B, h));
}

/// Keeps the windows in their places for as long as the helper runs.
fn keep_placing() {
    unsafe { SetThreadDpiAwarenessContext(-4); }
    let (mut hooks, mut told, mut door) = (HashMap::new(), String::new(), 0);
    loop {
        safely(|| {
            if let Some(news) = screens(Screens::dropped) {
                send(&news);
            }
            screens(Screens::tick);
            // "event" on a line of its own: something changed, ask again now.
            let news: String = screens(|s| s.views.iter().map(|v| format!("{}{}{}{};", v.state, v.full, v.used, v.window)).collect());
            if news != told {
                told = news;
                send("event");
            }
        });
        safely(|| listen(&mut hooks));
        safely(|| {
            let watch = screens(|s| !s.guests.is_empty() || !s.views.is_empty());
            if watch && door == 0 {
                door = unsafe { SetWinEventHook(0x0A, 0x0B, 0, moving, 0, 0, 0) };
            } else if !watch && door != 0 {
                unsafe { UnhookWinEvent(door); }
                door = 0;
            }
        });
        let wait = if screens(|s| s.views.is_empty()) { 250 } else { 15 };
        let mut m = Msg::default();
        unsafe {
            MsgWaitForMultipleObjects(0, std::ptr::null(), 0, wait, 0x4FF);
            while PeekMessageW(&mut m, 0, 0, 0, 1) != 0 {}
        }
    }
}

/// Starts this program again as a process that doesn't belong to Taricha.
/// Whatever ends Taricha by force (Task Manager, a closed terminal) ends
/// what it started too, and then nobody would put the windows back. This way
/// the helper lives on, sees its input close, and does. `false`: it couldn't.
fn apart(studio_pid: u32, step: &str) -> bool {
    use std::os::windows::process::CommandExt;
    const NO_CONSOLE: u32 = 0x0800_0000;
    const OUT_OF_JOB: u32 = 0x0100_0000;
    let Ok(me) = std::env::current_exe() else { return false };
    let start = |flags| std::process::Command::new(&me).args([&studio_pid.to_string(), step]).creation_flags(flags).spawn();
    let Ok(mut child) = start(NO_CONSOLE | OUT_OF_JOB).or_else(|_| start(NO_CONSOLE)) else { return false };
    if step == "placing" {
        std::process::exit(child.id() as i32); // now the new one has no parent, and `1` knows its id
    }
    // `1` stays until the new one is done: that is what Taricha waits for.
    let Some(id) = child.wait().ok().and_then(|s| s.code()).filter(|c| *c != 0) else { return false };
    unsafe {
        let p = OpenProcess(0x0010_0000, 0, id as u32);
        WaitForSingleObject(p, u32::MAX);
        CloseHandle(p);
    }
    true
}

fn main() {
    let mut all = std::env::args_os().skip(1);
    if let (Some(what), Some(path)) = (all.next(), all.next()) && what == "bin" {
        std::process::exit(recycle_bin::put(&path));
    }
    let mut args = std::env::args().skip(1);
    let studio_pid = args.next().and_then(|a| a.parse().ok()).unwrap_or(0);
    let step = args.next().unwrap_or_default();
    match step.as_str() {
        "1" if apart(studio_pid, "leaving") => return,
        "leaving" => {
            apart(studio_pid, "placing");
            return; // 0: it couldn't, and `1` does the work itself
        }
        _ => {}
    }
    let places = step != "0";
    std::panic::set_hook(Box::new(|_| {}));
    unsafe { SetThreadDpiAwarenessContext(-4); }
    screens(|s| (s.studio_pid, s.places, s.scale) = (studio_pid, places, 1.0));
    if places {
        unsafe { SetPriorityClass(GetCurrentProcess(), 0x8000); }
        recover();
        std::thread::spawn(keep_placing);
    } else {
        start_pictures();
    }
    send("ready");
    let mut camera = Camera::default();
    for line in std::io::stdin().lock().lines().map_while(Result::ok) {
        let a: Vec<&str> = line.trim_end_matches('\r').split('\t').collect();
        let answer = safely(|| match a[0] {
            "shot" => screens(|s| camera.shot(s, &a)),
            "place" => screens(|s| s.place(&a)),
            "watch" => screens(|s| s.watch(&a)),
            "focus" => screens(|s| s.focus(a[1])),
            "icon" => icon_of(a[1]),
            "spot" => screens(|s| s.spot(a[1])),
            _ => "error\tunknown request".into(),
        });
        send(&answer.unwrap_or_else(|| "error\tthe window helper couldn't do that".into()));
    }
    // An app that hangs must not keep this helper: a new one may be at work.
    std::thread::spawn(|| {
        std::thread::sleep(std::time::Duration::from_secs(10));
        std::process::exit(1);
    });
    screens(Screens::end);
}
