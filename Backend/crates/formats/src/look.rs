//! What is in an app's own file, for comparing two versions of it: its parts
//! by name, each with a text that changes when the part does, and a picture.
//! Blender, FreeCAD, Krita, QGIS, KiCad, Godot, 3MF, spreadsheets, and the
//! preview picture that many other apps keep in their files. The files can be
//! broken or hostile: every length and offset is checked.

use anyhow::{Context, Result};
use std::collections::{BTreeMap, HashMap};
use std::io::{Read, Write};
use std::path::Path;

use crate::inspect::{inspect_bytes, readable};

const MAX_PICTURE: usize = 6 * 1024 * 1024;
const MAX_ENTRY: u64 = 64 * 1024 * 1024;
const MAX_PARTS: usize = 3000;

#[derive(Debug, Default)]
pub struct Look {
    pub kind: String,
    pub facts: Vec<(String, String)>,
    /// Name and what it is like now, in words where there are any.
    pub parts: BTreeMap<String, String>,
    pub picture: Option<(&'static str, Vec<u8>)>,
}

impl Look {
    fn part(&mut self, name: &str, like: String) {
        if name.is_empty() || self.parts.len() >= MAX_PARTS {
            return;
        }
        let mut key = name.to_string();
        let mut n = 2;
        while self.parts.contains_key(&key) {
            key = format!("{name} ({n})");
            n += 1;
        }
        self.parts.insert(key, like);
    }
    fn fact(&mut self, label: &str, value: impl ToString) {
        self.facts.push((label.into(), value.to_string()));
    }
}

pub fn look(name: &str, bytes: &[u8]) -> Look {
    let path = Path::new(name);
    let ext = crate::inspect::ext(path);
    let mut out = Look::default();
    if readable(path) {
        if let Ok(s) = inspect_bytes(&ext, bytes) {
            out.kind = s.kind;
            out.facts = s.facts;
        }
    }
    let picture = match ext.as_str() {
        "png" => Some("image/png"),
        "jpg" | "jpeg" => Some("image/jpeg"),
        "gif" => Some("image/gif"),
        "webp" => Some("image/webp"),
        "svg" => Some("image/svg+xml"),
        _ => None,
    };
    if let Some(mime) = picture {
        if bytes.len() <= MAX_PICTURE {
            out.picture = Some((mime, bytes.to_vec()));
        }
        return out;
    }
    let text = || String::from_utf8_lossy(bytes);
    // What can't be read is left out; sizes are shown for every file anyway.
    let _ = match ext.as_str() {
        "blend" => blend(bytes, &mut out),
        "kicad_pcb" => { kicad(&text(), "footprint", &mut out); Ok(()) }
        "kicad_sch" => { kicad(&text(), "symbol", &mut out); Ok(()) }
        "tscn" => { godot(&text(), &mut out); Ok(()) }
        "qgs" => { qgis(&text(), &mut out); Ok(()) }
        _ if bytes.starts_with(b"PK\x03\x04") => zipped(&ext, bytes, &mut out),
        _ => Ok(()),
    };
    if out.picture.is_none() {
        out.picture = png_inside(bytes).map(|p| ("image/png", p.to_vec()));
    }
    out
}

/// A short code for a text, to see whether two are the same.
fn mark(bytes: &[u8]) -> String {
    let mut c = flate2::Crc::new();
    c.update(bytes);
    format!("#{:08x}{:x}", c.sum(), bytes.len())
}

/*──────────────── XML, as far as it is needed ────────────────*/

fn attr(tag: &str, name: &str) -> Option<String> {
    let head = tag.split('>').next()?;
    let mut rest = head;
    let want = format!("{name}=\"");
    loop {
        let at = rest.find(&want)?;
        let value = &rest[at + want.len()..];
        if rest[..at].ends_with(char::is_whitespace) {
            let v = &value[..value.find('"')?];
            return Some(v.replace("&quot;", "\"").replace("&lt;", "<").replace("&gt;", ">").replace("&apos;", "'").replace("&amp;", "&"));
        }
        rest = value;
    }
}

/*──────────────── ZIP ────────────────*/

struct Entry {
    name: String,
    crc: u32,
    method: u16,
    packed: usize,
    size: u64,
    at: usize,
}

struct Zip<'a> {
    bytes: &'a [u8],
    entries: Vec<Entry>,
}

fn num(b: &[u8], at: usize, n: usize) -> Result<u64> {
    let s = b.get(at..at.checked_add(n).context("too far")?).context("the file ends too early")?;
    Ok(s.iter().rev().fold(0, |v, x| (v << 8) | u64::from(*x)))
}

impl<'a> Zip<'a> {
    fn open(bytes: &'a [u8]) -> Result<Self> {
        let from = bytes.len().saturating_sub(66_000);
        let end = from + bytes[from..].windows(4).rposition(|w| w == b"PK\x05\x06").context("not a complete ZIP")?;
        let mut at = num(bytes, end + 16, 4)? as usize;
        let mut entries = Vec::new();
        while entries.len() < 20_000 && bytes.get(at..at.saturating_add(4)) == Some(b"PK\x01\x02") {
            let (n, x, c) = (num(bytes, at + 28, 2)? as usize, num(bytes, at + 30, 2)? as usize, num(bytes, at + 32, 2)? as usize);
            entries.push(Entry {
                name: String::from_utf8_lossy(bytes.get(at + 46..at + 46 + n).context("the file ends too early")?).to_string(),
                crc: num(bytes, at + 16, 4)? as u32,
                method: num(bytes, at + 10, 2)? as u16,
                packed: num(bytes, at + 20, 4)? as usize,
                size: num(bytes, at + 24, 4)?,
                at: num(bytes, at + 42, 4)? as usize,
            });
            at += 46 + n + x + c;
        }
        Ok(Self { bytes, entries })
    }
    fn find(&self, test: impl Fn(&str) -> bool) -> Option<&Entry> {
        self.entries.iter().find(|e| test(&e.name))
    }
    fn read(&self, e: &Entry) -> Result<Vec<u8>> {
        let from = e.at.checked_add(30).context("too far")? + num(self.bytes, e.at.checked_add(26).context("too far")?, 2)? as usize + num(self.bytes, e.at + 28, 2)? as usize;
        let data = self.bytes.get(from..from.checked_add(e.packed).context("too far")?).context("the file ends too early")?;
        if e.method == 0 {
            return Ok(data.to_vec());
        }
        anyhow::ensure!(e.method == 8 && e.size <= MAX_ENTRY, "can't unpack it");
        let mut out = Vec::new();
        flate2::read::DeflateDecoder::new(data).take(MAX_ENTRY).read_to_end(&mut out)?;
        Ok(out)
    }
    fn text(&self, test: impl Fn(&str) -> bool) -> Result<String> {
        Ok(String::from_utf8_lossy(&self.read(self.find(test).context("not in the file")?)?).to_string())
    }
}

fn zipped(ext: &str, bytes: &[u8], out: &mut Look) -> Result<()> {
    let zip = Zip::open(bytes)?;
    // The best preview there is: Krita's whole picture, else a small one.
    let picture = zip.find(|n| n == "mergedimage.png").filter(|e| e.size <= MAX_PICTURE as u64)
        .or_else(|| zip.entries.iter().filter(|e| {
            let n = e.name.to_lowercase();
            (n.ends_with(".png") || n.ends_with(".jpg") || n.ends_with(".jpeg")) && (n.contains("thumbnail") || n.contains("preview") || n.starts_with("metadata/")) && e.size <= MAX_PICTURE as u64
        }).max_by_key(|e| e.size));
    if let Some(p) = picture {
        let mime = if p.name.to_lowercase().ends_with("png") { "image/png" } else { "image/jpeg" };
        out.picture = zip.read(p).ok().map(|b| (mime, b));
    }
    match ext {
        "fcstd" => freecad(&zip, out),
        "kra" | "ora" => krita(&zip, out),
        "qgz" => { qgis(&zip.text(|n| n.ends_with(".qgs"))?, out); Ok(()) }
        "xlsx" | "xlsm" => {
            let book = zip.text(|n| n == "xl/workbook.xml")?;
            // The sheets' files are numbered in the order they were made, which is nearly always this one.
            for (i, t) in book.split("<sheet ").skip(1).take(MAX_PARTS).enumerate() {
                let file = format!("xl/worksheets/sheet{}.xml", i + 1);
                let code = zip.find(|n| n == file).map(|e| format!("#{:08x}", e.crc)).unwrap_or_default();
                out.part(&attr(&format!(" {t}"), "name").unwrap_or_default(), code);
            }
            out.kind = "Spreadsheet".into();
            out.fact("Sheets", out.parts.len());
            Ok(())
        }
        "3mf" => {
            let t = zip.text(|n| n.ends_with(".model"))?;
            out.kind = "3MF model".into();
            out.fact("Parts", t.matches("<object ").count());
            out.fact("Triangles", t.matches("<triangle ").count());
            Ok(())
        }
        _ => Ok(()),
    }
}

/*──────────────── FreeCAD ────────────────*/

fn freecad(zip: &Zip, out: &mut Look) -> Result<()> {
    let doc = zip.text(|n| n == "Document.xml")?;
    out.kind = "FreeCAD model".into();
    let crc: HashMap<&str, u32> = zip.entries.iter().map(|e| (e.name.as_str(), e.crc)).collect();
    let data = doc.split("<ObjectData").nth(1).unwrap_or("");
    for chunk in data.split("<Object ").skip(1).take(MAX_PARTS) {
        let name = attr(&format!(" {chunk}"), "name").unwrap_or_default();
        let label = chunk.split("<Property name=\"Label\"").nth(1).and_then(|p| p.split("<String").nth(1)).and_then(|s| attr(s, "value")).unwrap_or_else(|| name.clone());
        // A shape is a file of its own, whose name changes from save to save: what is in it counts.
        let mut like = String::new();
        let mut rest = chunk;
        while let Some(at) = rest.find(" file=\"") {
            like.push_str(&rest[..at]);
            let file = &rest[at + 7..];
            let end = file.find('"').unwrap_or(0);
            like.push_str(&crc.get(&file[..end]).map(|c| c.to_string()).unwrap_or_default());
            rest = &file[end..];
        }
        like.push_str(rest);
        // Sizes in words, when it has them.
        let size: Vec<String> = ["Length", "Width", "Height", "Radius", "Radius1", "Radius2", "Angle"].iter().filter_map(|k| {
            let p = chunk.split(&format!("<Property name=\"{k}\"")).nth(1)?;
            let v: f64 = attr(p.split("<Float").nth(1)?, "value")?.parse().ok()?;
            Some(format!("{k} {}", tidy(v)))
        }).collect();
        out.part(&label, format!("{}{}", size.join(", "), mark(like.as_bytes())));
    }
    out.fact("Objects", out.parts.len());
    Ok(())
}

fn tidy(v: f64) -> f64 {
    let r = (v * 1000.0).round() / 1000.0;
    if r == 0.0 { 0.0 } else { r }
}

/*──────────────── Krita, OpenRaster ────────────────*/

/// The last part of a path, up to its first dot: `data/layer1.png` is `layer1`.
fn stem(path: &str) -> &str {
    let last = path.rsplit('/').next().unwrap_or(path);
    last.split('.').next().unwrap_or(last)
}

fn krita(zip: &Zip, out: &mut Look) -> Result<()> {
    let doc = zip.text(|n| n == "maindoc.xml" || n == "stack.xml")?;
    out.kind = "Layered picture".into();
    if let Some(image) = doc.split("<IMAGE").nth(1).or(doc.split("<image").nth(1)) {
        let get = |a: &str, b: &str| attr(image, a).or(attr(image, b)).unwrap_or_default();
        out.fact("Size", format!("{} × {} px", get("width", "w"), get("height", "h")));
    }
    // The entries a layer's file may be, grouped once by the stem of their last
    // part. Looking each layer up in the whole list took 24 s for a file made of
    // 3,000 layers and 19,000 entries; the file keeps its own stem either way.
    let mut by_stem: HashMap<&str, Vec<&Entry>> = HashMap::new();
    for e in &zip.entries {
        by_stem.entry(stem(&e.name)).or_default().push(e);
    }
    // A real file looks at each entry about once. In one made to take long, all
    // entries and layers have the same name, so there is an end to it.
    let mut looks = 0;
    for tag in doc.split("<layer").skip(1).filter(|t| t.starts_with(char::is_whitespace)).take(MAX_PARTS) {
        let file = attr(tag, "filename").or(attr(tag, "src")).unwrap_or_default();
        let near = by_stem.get(stem(&file)).map_or(&[][..], Vec::as_slice);
        looks += near.len();
        let paint = if file.is_empty() || looks > 1_000_000 { String::new() } else {
            // The layer's own file, and the side files Krita puts beside it (`layer2.defaultpixel`).
            let like = |e: &&Entry| e.name.ends_with(&file) || e.name.rsplit('/').next().is_some_and(|n| n.strip_prefix(&file).is_some_and(|r| r.starts_with('.')));
            near.iter().copied().filter(like).fold(1u32, |all, e| all.rotate_left(5) ^ e.crc).to_string()
        };
        let shown = |k: &str| attr(tag, k).unwrap_or_default();
        let hidden = if shown("visible") == "0" || shown("visibility") == "hidden" { "hidden" } else { "" };
        out.part(&shown("name"), format!("{hidden}#{}{}{}{}{paint}", shown("opacity"), shown("compositeop"), shown("x"), shown("y")));
    }
    out.fact("Layers", out.parts.len());
    Ok(())
}

/*──────────────── QGIS, KiCad, Godot ────────────────*/

fn qgis(text: &str, out: &mut Look) {
    out.kind = "QGIS project".into();
    for tag in text.split("<layer-tree-layer").skip(1).take(MAX_PARTS) {
        let hidden = if attr(tag, "checked").as_deref() == Some("Qt::Unchecked") { "hidden" } else { "" };
        out.part(&attr(tag, "name").unwrap_or_default(), format!("{hidden}#{}", attr(tag, "source").unwrap_or_default()));
    }
    out.fact("Layers", out.parts.len());
}

/// Parts by their reference (R1, U3), with value and place.
fn kicad(text: &str, what: &str, out: &mut Look) {
    let board = what == "footprint";
    out.kind = if board { "KiCad board" } else { "KiCad schematic" }.into();
    let mut lines = text.lines().peekable();
    while let Some(line) = lines.next() {
        // Only those of the drawing itself: they are one step in.
        let deep = line.len() - line.trim_start().len();
        let head = line.trim_start();
        let starts = if board { head.starts_with("(footprint ") || head.starts_with("(module ") } else { head == "(symbol" || head.starts_with("(symbol (lib_id") };
        if !starts || deep == 0 || deep > 2 {
            continue;
        }
        let (mut place, mut name, mut value) = (String::new(), String::new(), String::new());
        while let Some(next) = lines.peek() {
            let d = next.len() - next.trim_start().len();
            if d <= deep {
                break;
            }
            let t = lines.next().unwrap_or("").trim();
            let quoted = |n: usize| t.split('"').nth(n).unwrap_or("").to_string();
            if place.is_empty() && t.starts_with("(at ") {
                place = t.trim_start_matches("(at ").split(')').next().unwrap_or("").to_string();
            } else if t.starts_with("(property \"Reference\"") {
                name = quoted(3);
            } else if t.starts_with("(property \"Value\"") {
                value = quoted(3);
            } else if t.starts_with("(fp_text reference ") {
                name = quoted(1);
            } else if t.starts_with("(fp_text value ") {
                value = quoted(1);
            }
        }
        out.part(&name, format!("{value}{}at {place}", if value.is_empty() { "" } else { ", " }));
    }
    let count = |k: &str| text.lines().filter(|l| l.trim_start().starts_with(k)).count();
    out.fact("Parts", out.parts.len());
    if board {
        out.fact("Tracks", count("(segment"));
        out.fact("Vias", count("(via"));
    } else {
        out.fact("Wires", count("(wire"));
    }
}

fn godot(text: &str, out: &mut Look) {
    for chunk in text.split("\n[node").skip(1) {
        out.part(&attr(chunk.split(']').next().unwrap_or(""), "name").unwrap_or_default(), mark(chunk.split("\n[").next().unwrap_or("").trim().as_bytes()));
    }
}

/*──────────────── Blender ────────────────*/

/// The names and places of a struct's fields, as the file itself lists them.
struct Dna {
    structs: Vec<(String, HashMap<String, usize>)>,
}

fn dna(b: &[u8], pointer: usize) -> Result<Dna> {
    // Blender's own is about 0.1 MB. Each byte of a made-up one can take 24 in the memory.
    anyhow::ensure!(b.len() <= 2 << 20, "too long for a Blender list");
    let mut at = 0;
    let tag = |at: &mut usize, want: &[u8]| -> Result<()> {
        *at = (*at + 3) & !3;
        anyhow::ensure!(b.get(*at..*at + 4) == Some(want), "not a Blender list");
        *at += 4;
        Ok(())
    };
    let strings = |at: &mut usize| -> Result<Vec<String>> {
        let n = num(b, *at, 4)? as usize;
        *at += 4;
        let mut out = Vec::new();
        for _ in 0..n {
            let rest = b.get(*at..).context("the file ends too early")?;
            // Real names are short; a long one would be copied for every field.
            let end = rest.iter().take(256).position(|c| *c == 0).context("not a Blender list")?;
            out.push(String::from_utf8_lossy(&rest[..end]).to_string());
            *at += end + 1;
        }
        Ok(out)
    };
    tag(&mut at, b"SDNA")?;
    tag(&mut at, b"NAME")?;
    let names = strings(&mut at)?;
    tag(&mut at, b"TYPE")?;
    let types = strings(&mut at)?;
    tag(&mut at, b"TLEN")?;
    let sizes: Vec<usize> = (0..types.len()).map(|i| Ok(num(b, at + 2 * i, 2)? as usize)).collect::<Result<_>>()?;
    at += 2 * types.len();
    tag(&mut at, b"STRC")?;
    let n = num(b, at, 4)? as usize;
    at += 4;
    let mut structs = Vec::new();
    for _ in 0..n {
        let kind = types.get(num(b, at, 2)? as usize).context("not a Blender list")?.clone();
        let fields = num(b, at + 2, 2)? as usize;
        at += 4;
        let (mut places, mut place) = (HashMap::new(), 0);
        for _ in 0..fields {
            let (t, f) = (num(b, at, 2)? as usize, num(b, at + 2, 2)? as usize);
            at += 4;
            let name = names.get(f).context("not a Blender list")?;
            let many: usize = name.split('[').skip(1).filter_map(|d| d.split(']').next()?.parse::<usize>().ok()).fold(1, usize::saturating_mul);
            let one = if name.starts_with('*') || name.starts_with("(*") { pointer } else { *sizes.get(t).context("not a Blender list")? };
            places.insert(name.trim_start_matches('*').split('[').next().unwrap_or("").to_string(), place);
            place = one.saturating_mul(many).saturating_add(place);
        }
        structs.push((kind, places));
    }
    Ok(Dna { structs })
}

struct Block<'a> {
    code: &'a [u8],
    old: u64,
    dna: usize,
    data: &'a [u8],
}

fn blend(bytes: &[u8], out: &mut Look) -> Result<()> {
    out.kind = "Blender file".into();
    let unpacked;
    let mut b = bytes;
    if b.starts_with(&[0x1f, 0x8b]) {
        let mut v = Vec::new();
        flate2::read::GzDecoder::new(b).take(crate::inspect::MAX_BYTES).read_to_end(&mut v)?;
        unpacked = v;
        b = &unpacked;
    } else if b.starts_with(&[0x28, 0xb5, 0x2f, 0xfd]) {
        // shortcut: files saved with Blender's Compress option show sizes only; add a zstd reader when people use it.
        out.fact("Saved", "compressed, so Taricha can't look inside");
        return Ok(());
    }
    anyhow::ensure!(b.starts_with(b"BLENDER"), "not a Blender file");
    // Up to 4.x: BLENDER-v405. Since 5.0: BLENDER17-01v0500, with the size of this head.
    let new = b.get(7).is_some_and(u8::is_ascii_digit);
    let (mut at, pointer) = if new {
        (std::str::from_utf8(b.get(7..9).context("too short")?)?.parse::<usize>()?, 8)
    } else {
        anyhow::ensure!(b.get(8) == Some(&b'v'), "from a computer with another byte order");
        (12, if b[7] == b'_' { 4 } else { 8 })
    };
    let mut blocks = Vec::new();
    let mut list = None;
    while let Some(code) = b.get(at..at.saturating_add(4)) {
        if code == b"ENDB" {
            break;
        }
        let (len, old, index, head) = if new {
            (num(b, at + 16, 8)? as usize, num(b, at + 8, 8)?, num(b, at + 4, 4)? as usize, 32)
        } else {
            (num(b, at + 4, 4)? as usize, num(b, at + 8, pointer)?, num(b, at + 8 + pointer, 4)? as usize, 16 + pointer)
        };
        let from = at + head;
        let data = b.get(from..from.checked_add(len).context("too far")?).context("the file ends too early")?;
        match code {
            b"DNA1" => list = Some(dna(data, pointer)?),
            b"TEST" => out.picture = thumbnail(data).map(|p| ("image/png", p)),
            _ => blocks.push(Block { code, old, dna: index, data }),
        }
        at = from + len;
    }
    let list = list.context("the file has no list of its fields")?;
    let field = |s: &str, f: &str| list.structs.iter().find(|x| x.0 == s).and_then(|x| x.1.get(f)).copied();
    let name_at = field("ID", "name").context("no names")?;
    let name = |d: &[u8]| d.get(name_at + 2..).map(|n| String::from_utf8_lossy(&n[..n.iter().take(256).position(|c| *c == 0).unwrap_or(0)]).to_string()).unwrap_or_default();
    let known: std::collections::HashSet<u64> = blocks.iter().map(|x| x.old).collect();
    // How many points each mesh has, to say when a shape changed.
    let points = field("Mesh", "verts_num").or(field("Mesh", "totvert"));
    let meshes: HashMap<u64, u64> = blocks.iter().filter(|x| x.code == b"ME\0\0").filter_map(|x| Some((x.old, num(x.data, points?, 4).ok()?))).collect();
    // The shape itself: the raw numbers that follow a mesh, in any order, since
    // Blender turns them around. Their names, lists of places in memory and
    // on/off marks (what is selected) are left out: they change by themselves.
    let mut shapes: HashMap<u64, u32> = HashMap::new();
    let mut mesh = None;
    for x in &blocks {
        if x.code == b"ME\0\0" {
            mesh = Some(x.old);
            continue;
        }
        if x.code != b"DATA" {
            mesh = None;
        }
        let Some(m) = mesh else { continue };
        let kind = list.structs.get(x.dna).map_or("", |s| s.0.as_str());
        if !matches!(kind, "raw_data" | "vec2f" | "vec3f" | "MVert" | "MLoop" | "MLoopUV") {
            continue;
        }
        let label = x.data.len() < 100 && x.data.split_last().is_some_and(|(end, text)| *end == 0 && text.iter().all(|c| (32..127).contains(c)));
        let places = x.data.len() >= 8 && x.data.len() % 8 == 0 && num(x.data, 0, 8).is_ok_and(|v| v != 0 && known.contains(&v));
        if !label && !places && !x.data.iter().all(|c| *c <= 1) {
            let mut c = flate2::Crc::new();
            c.update(x.data);
            let sum = shapes.entry(m).or_default();
            *sum = sum.wrapping_add(c.sum());
        }
    }
    let three = |d: &[u8], at: Option<usize>| -> Option<[f64; 3]> {
        let mut v = [0.0; 3];
        for (i, x) in v.iter_mut().enumerate() {
            *x = tidy(f64::from(f32::from_bits(num(d, at? + 4 * i, 4).ok()? as u32)));
        }
        Some(v)
    };
    let (loc, rot, size, data) = (field("Object", "loc"), field("Object", "rot"), field("Object", "size").or(field("Object", "scale")), field("Object", "data"));
    let say = |v: [f64; 3]| format!("{}, {}, {}", v[0], v[1], v[2]);
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    for x in &blocks {
        if list.structs.get(x.dna).is_none() {
            continue;
        }
        match x.code {
            b"OB\0\0" => {
                let mut like = Vec::new();
                if let Some(v) = three(x.data, loc) { like.push(format!("at {}", say(v))); }
                if let Some(v) = three(x.data, rot).filter(|v| *v != [0.0; 3]) { like.push(format!("turned {}°", say(v.map(|r| tidy(r.to_degrees()))))); }
                if let Some(v) = three(x.data, size).filter(|v| *v != [1.0; 3]) { like.push(format!("scale {}", say(v))); }
                let mesh = data.and_then(|d| num(x.data, d, pointer).ok());
                if let Some(n) = mesh.and_then(|d| meshes.get(&d)) { like.push(format!("{n} points")); }
                let shape = mesh.and_then(|d| shapes.get(&d)).map(|s| format!("#{s:08x}")).unwrap_or_default();
                out.part(&name(x.data), like.join(", ") + &shape);
            }
            b"MA\0\0" => { *counts.entry("Materials").or_default() += 1; }
            b"SC\0\0" => { *counts.entry("Scenes").or_default() += 1; }
            b"AC\0\0" => { *counts.entry("Animations").or_default() += 1; }
            b"IM\0\0" => { *counts.entry("Images").or_default() += 1; }
            _ => {}
        }
    }
    out.fact("Objects", out.parts.len());
    for (k, n) in counts {
        out.fact(k, n);
    }
    Ok(())
}

/// Blender's own small picture: width, height, then the dots, last row first.
fn thumbnail(d: &[u8]) -> Option<Vec<u8>> {
    let (w, h) = (num(d, 0, 4).ok()? as usize, num(d, 4, 4).ok()? as usize);
    if w == 0 || h == 0 || w > 1024 || h > 1024 {
        return None;
    }
    let dots = d.get(8..8 + w * h * 4)?;
    let mut rows = Vec::with_capacity(h * (w * 4 + 1));
    for row in dots.chunks_exact(w * 4).rev() {
        rows.push(0);
        rows.extend_from_slice(row);
    }
    let mut packed = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::fast());
    packed.write_all(&rows).ok()?;
    let packed = packed.finish().ok()?;
    let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut piece = |code: &[u8], data: &[u8]| {
        let body = [code, data].concat();
        let mut c = flate2::Crc::new();
        c.update(&body);
        png.extend((data.len() as u32).to_be_bytes());
        png.extend(&body);
        png.extend(c.sum().to_be_bytes());
    };
    let head = [&(w as u32).to_be_bytes()[..], &(h as u32).to_be_bytes()[..], &[8, 6, 0, 0, 0]].concat();
    piece(b"IHDR", &head);
    piece(b"IDAT", &packed);
    piece(b"IEND", b"");
    Some(png)
}

/// The largest whole PNG in a file: the preview that Revit, AutoCAD, SketchUp
/// and others put in theirs.
fn png_inside(b: &[u8]) -> Option<&[u8]> {
    let mut best: Option<&[u8]> = None;
    let mut from = 0;
    for _ in 0..50 {
        let Some(start) = b.get(from..).and_then(|r| r.windows(8).position(|w| w == b"\x89PNG\r\n\x1a\n")).map(|p| p + from) else { break };
        from = start + 8;
        let mut at = from;
        while let (Some(len), Some(code)) = (b.get(at..at.saturating_add(4)), b.get(at.saturating_add(4)..at.saturating_add(8))) {
            let len = u32::from_be_bytes([len[0], len[1], len[2], len[3]]) as usize;
            if len > MAX_PICTURE || !code.iter().all(u8::is_ascii_alphabetic) {
                break;
            }
            at += 12 + len;
            if code == b"IEND" {
                if let Some(p) = b.get(start..at).filter(|p| p.len() <= MAX_PICTURE && best.is_none_or(|o| p.len() > o.len())) {
                    best = Some(p);
                }
                break;
            }
        }
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A ZIP with packed files, as the apps write them.
    fn zip(files: &[(&str, &[u8])]) -> Vec<u8> {
        let (mut out, mut list) = (Vec::new(), Vec::new());
        for (name, data) in files {
            let mut e = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::fast());
            e.write_all(data).unwrap();
            let packed = e.finish().unwrap();
            let mut c = flate2::Crc::new();
            c.update(data);
            let facts = [&8u16.to_le_bytes()[..], &[0; 4], &c.sum().to_le_bytes(), &(packed.len() as u32).to_le_bytes(), &(data.len() as u32).to_le_bytes(), &(name.len() as u16).to_le_bytes(), &[0, 0]].concat();
            let at = out.len() as u32;
            out.extend([b"PK\x03\x04\x14\0\0\0", &facts[..], name.as_bytes(), &packed].concat());
            list.extend([b"PK\x01\x02\x14\0\x14\0\0\0", &facts[..], &[0; 10], &at.to_le_bytes(), name.as_bytes()].concat());
        }
        let at = out.len() as u32;
        out.extend(&list);
        out.extend([b"PK\x05\x06\0\0\0\0", &(files.len() as u16).to_le_bytes()[..], &(files.len() as u16).to_le_bytes(), &(list.len() as u32).to_le_bytes(), &at.to_le_bytes(), &[0, 0]].concat());
        out
    }

    #[test]
    fn app_files_show_their_parts() {
        let dots = [&2u32.to_le_bytes()[..], &2u32.to_le_bytes(), &[200; 16]].concat();
        let png = thumbnail(&dots).unwrap();
        let box_of = |file: &str, len: &str| format!("<Document><Objects><Object name=\"Box\"/></Objects><ObjectData Count=\"1\"><Object name=\"Box\"><Properties><Property name=\"Label\" type=\"x\"><String value=\"My &amp; box\"/></Property><Property name=\"Length\"><Float value=\"{len}\"/></Property><Property name=\"Shape\"><Part file=\"{file}\"/></Property></Properties></Object></ObjectData></Document>");
        let part = |doc: &str, name: &str, shape: &[u8]| look("a.FCStd", &zip(&[("Document.xml", doc.as_bytes()), (name, shape), ("thumbnails/Thumbnail.png", &png)]));
        let a = part(&box_of("S1.brp", "10.0"), "S1.brp", b"shape");
        let same = part(&box_of("S2.brp", "10.0"), "S2.brp", b"shape");
        let longer = part(&box_of("S1.brp", "12.5"), "S1.brp", b"other");
        assert!(a.parts["My & box"].starts_with("Length 10#") && a.picture.as_ref().unwrap().1 == png);
        assert_eq!(a.parts, same.parts, "the name of the shape's file says nothing");
        assert!(longer.parts["My & box"].starts_with("Length 12.5#"));

        let kra = look("a.kra", &zip(&[("maindoc.xml", b"<DOC><IMAGE width=\"64\" height=\"32\"><layers><layer name=\"Ink\" visible=\"0\" filename=\"layer2\"/><layer name=\"Ink\" filename=\"layer3\"/></layers></IMAGE></DOC>"), ("a/layers/layer2", b"dots"), ("mergedimage.png", &png)]));
        assert_eq!(kra.parts.keys().collect::<Vec<_>>(), ["Ink", "Ink (2)"]);
        assert!(kra.parts["Ink"].starts_with("hidden#") && kra.facts[0].1 == "64 × 32 px" && kra.picture.is_some());

        let pcb = look("a.kicad_pcb", b"(kicad_pcb\n\t(footprint \"R_0805\"\n\t\t(at 10 20 90)\n\t\t(property \"Reference\" \"R1\"\n\t\t\t(at 0 1)\n\t\t)\n\t\t(property \"Value\" \"10k\"\n\t\t)\n\t)\n\t(segment\n\t\t(start 1 1)\n\t)\n)");
        assert_eq!(pcb.parts["R1"], "10k, at 10 20 90");
        assert_eq!(pcb.facts[1], ("Tracks".into(), "1".into()));
        let sheets = look("a.xlsx", &zip(&[("xl/workbook.xml", b"<sheets><sheet name=\"Costs\" sheetId=\"1\"/></sheets>"), ("xl/worksheets/sheet1.xml", b"x")]));
        assert!(sheets.parts["Costs"].starts_with('#'));
        let qgis = look("a.qgs", b"<layer-tree-layer checked=\"Qt::Unchecked\" name=\"Roads\" source=\"r.shp\">");
        assert_eq!(qgis.parts["Roads"], "hidden#r.shp");
        // The preview in a file that isn't known.
        let revit = [b"\xd0\xcf\x11\xe0 something ", &png[..], b" more"].concat();
        assert_eq!(look("house.rvt", &revit).picture.unwrap().1, png);
        assert!(look("part.sldprt", b"\x89PNG\r\n\x1a\n\0\0\0\x05IHDRab").picture.is_none());
    }

    #[test]
    fn broken_files_do_no_harm() {
        let whole = zip(&[("Document.xml", b"<ObjectData><Object name=\"B\"></Object></ObjectData>")]);
        for name in ["a.fcstd", "a.kra", "a.blend", "a.kicad_pcb", "a.xlsx", "a.qgz", "a.dwg", "a.tscn"] {
            for cut in 0..whole.len() {
                look(name, &whole[..cut]);
                let mut bad = whole.clone();
                bad[cut] = 0xff;
                look(name, &bad);
            }
        }
        for head in ["BLENDER-v405", "BLENDER_v279", "BLENDER17-01v0500", "BLENDER99-01v0500"] {
            for fill in [0u8, 0xff, b'S'] {
                look("a.blend", &[head.as_bytes(), &[fill; 200]].concat());
            }
        }
    }

    /// Files that Blender really wrote: `TARICHA_BLEND` is a folder with old, new, same, bent and picked.
    #[test]
    #[ignore]
    fn a_real_blender_file() {
        let d = std::env::var("TARICHA_BLEND").unwrap();
        for f in ["old.blend", "new.blend"] {
            let l = look(f, &std::fs::read(Path::new(&d).join(f)).unwrap());
            println!("{f}: {:?} {:?} picture {:?}", l.facts, l.parts, l.picture.as_ref().map(|p| p.1.len()));
            assert!(!l.parts.is_empty());
        }
        let parts = |f: &str| look(f, &std::fs::read(Path::new(&d).join(f)).unwrap()).parts;
        assert_eq!(parts("old.blend"), parts("same.blend"), "opened and saved again");
        assert_ne!(parts("old.blend")["Cube"], parts("bent.blend")["Cube"], "one point moved");
        assert_eq!(parts("bent.blend")["Cube"], parts("picked.blend")["Cube"], "only something selected");
    }
}
