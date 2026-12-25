//! What is inside an exported file: counts, sizes, units, layers, names.
//! Read-only. The user's files can be broken or hostile, so nothing here
//! trusts a length or a number it reads.

use anyhow::{Context, Result};
use serde::Serialize;
use std::collections::BTreeMap;
use std::path::Path;

/// Bigger files are refused instead of filling the memory.
pub(crate) const MAX_BYTES: u64 = 300 * 1024 * 1024;

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Summary {
    /// "STL mesh", "DXF drawing", ...
    pub kind: String,
    /// Label and value, in the order to show them.
    pub facts: Vec<(String, String)>,
}

/// Extensions `inspect` can look inside.
pub const READABLE: &[&str] = &["stl", "obj", "dxf", "step", "stp", "ifc", "gbr", "ger", "gtl", "gbl", "gts", "gbs", "gto", "gbo", "gko", "gm1", "svg", "gcode", "wav", "csv", "xyz", "sla", "xcf", "mlt", "kdenlive", "tscn"];

pub fn readable(path: &Path) -> bool {
    READABLE.contains(&ext(path).as_str())
}

pub(crate) fn ext(path: &Path) -> String {
    path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default()
}

pub fn inspect(path: &Path) -> Result<Summary> {
    let ext = ext(path);
    anyhow::ensure!(READABLE.contains(&ext.as_str()), "Taricha can't read .{ext} files");
    let size = std::fs::metadata(path).context("can't open the file")?.len();
    anyhow::ensure!(size <= MAX_BYTES, "The file is over 300 MB, too big to read here");
    inspect_bytes(&ext, &std::fs::read(path).context("can't read the file")?)
}

/// The same for bytes. `ext` is one of READABLE.
pub(crate) fn inspect_bytes(ext: &str, bytes: &[u8]) -> Result<Summary> {
    let text = || String::from_utf8_lossy(bytes);
    let mut f = Facts::default();
    let kind = match ext {
        "stl" => {
            let mesh = crate::parse_stl(bytes)?;
            f.add("Triangles", mesh.faces.len());
            f.bounds(mesh.vertices.iter().copied(), "(STL has no unit, usually mm)");
            "STL mesh"
        }
        "obj" => {
            obj(&text(), &mut f);
            "OBJ mesh"
        }
        "dxf" => {
            anyhow::ensure!(!bytes.starts_with(b"AutoCAD Binary DXF"), "This is a binary DXF; save it as ASCII DXF to read it here");
            dxf(&text(), &mut f)?;
            "DXF drawing"
        }
        "step" | "stp" => {
            step(&text(), &mut f)?;
            "STEP model"
        }
        "ifc" => {
            ifc(&text(), &mut f)?;
            "IFC building model"
        }
        "svg" => {
            svg(&text(), &mut f)?;
            "SVG image"
        }
        "gcode" => {
            gcode(&text(), &mut f);
            "G-code toolpath"
        }
        "wav" => {
            wav(bytes, &mut f)?;
            "WAV audio"
        }
        "csv" => {
            csv(&text(), &mut f);
            "CSV table"
        }
        "sla" => {
            let t = text();
            anyhow::ensure!(t.contains("<SCRIBUS"), "This doesn't look like a Scribus document (it may be an old compressed one)");
            f.add("Pages", t.matches("<PAGE ").count());
            f.add("Frames", t.matches("<PAGEOBJECT ").count());
            f.count("Layers", t.matches("<LAYERS ").count());
            f.count("Styles", t.matches("<STYLE ").count());
            "Scribus document"
        }
        "mlt" | "kdenlive" => {
            let t = text();
            anyhow::ensure!(t.contains("<mlt"), "This doesn't look like a video project");
            f.add("Clips and sources", t.matches("<producer ").count() + t.matches("<chain ").count());
            f.add("Tracks", t.matches("<track ").count());
            f.count("Effects", t.matches("<filter ").count());
            f.count("Transitions", t.matches("<transition ").count());
            if ext == "mlt" { "Shotcut video project" } else { "Kdenlive video project" }
        }
        "tscn" => {
            let t = text();
            anyhow::ensure!(t.trim_start().starts_with("[gd_scene"), "This doesn't look like a Godot scene");
            f.add("Nodes", t.matches("\n[node ").count());
            f.count("Outside files used", t.matches("\n[ext_resource ").count());
            f.count("Signal connections", t.matches("\n[connection ").count());
            "Godot scene"
        }
        "xcf" => {
            anyhow::ensure!(bytes.starts_with(b"gimp xcf ") && bytes.len() >= 26, "This doesn't look like a GIMP image");
            let be = |at: usize| u32::from_be_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]]);
            f.add("Size", format!("{} × {} px", be(14), be(18)));
            f.add("Color", ["RGB", "grayscale", "indexed"].get(be(22) as usize).copied().unwrap_or("other"));
            "GIMP image"
        }
        "xyz" => {
            xyz(&text(), &mut f)?;
            "XYZ molecule"
        }
        _ => {
            gerber(&text(), &mut f)?;
            "Gerber layer"
        }
    };
    Ok(Summary { kind: kind.into(), facts: f.0 })
}

#[derive(Default)]
struct Facts(Vec<(String, String)>);

impl Facts {
    fn add(&mut self, label: &str, value: impl ToString) {
        let v: String = value.to_string().chars().filter(|c| !c.is_control()).take(300).collect();
        // A hostile file can say the same thing a million times.
        if !v.trim().is_empty() && self.0.len() < 40 {
            self.0.push((label.into(), v));
        }
    }
    fn count(&mut self, label: &str, n: usize) {
        if n > 0 {
            self.add(label, n);
        }
    }
    fn bounds(&mut self, pts: impl Iterator<Item = [f64; 3]>, unit: &str) {
        let (mut lo, mut hi) = ([f64::MAX; 3], [f64::MIN; 3]);
        for p in pts {
            for i in 0..3 {
                lo[i] = lo[i].min(p[i]);
                hi[i] = hi[i].max(p[i]);
            }
        }
        if lo[0] <= hi[0] {
            self.add("Size", format!("{} × {} × {} {unit}", num(hi[0] - lo[0]), num(hi[1] - lo[1]), num(hi[2] - lo[2])));
        }
    }
}

/// At most three decimals, without trailing zeros.
fn num(v: f64) -> String {
    let s = format!("{v:.3}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// "12 LINE, 3 CIRCLE", most frequent first.
fn tally(counts: &BTreeMap<String, usize>, max: usize) -> String {
    let mut v: Vec<_> = counts.iter().collect();
    v.sort_by(|a, b| b.1.cmp(a.1).then(a.0.cmp(b.0)));
    let more = v.len().saturating_sub(max);
    let mut s = v.iter().take(max).map(|(k, n)| format!("{n} {k}")).collect::<Vec<_>>().join(", ");
    if more > 0 {
        s += &format!(" and {more} more kinds");
    }
    s
}

/// The first names of `all`.
fn names(first: &[String], all: usize) -> String {
    let mut s = first.join(", ");
    if all > first.len() {
        s += &format!(" and {} more", all - first.len());
    }
    s
}

fn obj(t: &str, f: &mut Facts) {
    let mut pts = Vec::new();
    let (mut faces, mut parts) = (0, 0);
    for line in t.lines() {
        let mut w = line.split_whitespace();
        match w.next() {
            Some("v") => {
                let c: Vec<f64> = w.take(3).filter_map(|x| x.parse().ok()).collect();
                if let [x, y, z] = c[..] {
                    pts.push([x, y, z]);
                }
            }
            Some("f") => faces += 1,
            Some("o") => parts += 1,
            _ => {}
        }
    }
    f.count("Objects", parts);
    f.add("Vertices", pts.len());
    f.add("Faces", faces);
    f.bounds(pts.into_iter(), "(OBJ has no unit)");
}

fn dxf(t: &str, f: &mut Facts) -> Result<()> {
    // A DXF is pairs of lines: a group code, then its value.
    let mut lines = t.lines().map(str::trim);
    let (mut section, mut var, mut record) = (String::new(), String::new(), String::new());
    let mut expect_section = false;
    // Only the names that are shown are kept: a file can hold 50 million.
    let (mut layers, mut layer_count, mut entities) = (Vec::new(), 0, BTreeMap::new());
    let (mut version, mut unit) = (None, None);
    let mut seen_any = false;
    while let (Some(code), Some(value)) = (lines.next(), lines.next()) {
        let Ok(code) = code.parse::<i32>() else { break };
        match code {
            0 => {
                seen_any = true;
                expect_section = value == "SECTION";
                if value == "ENDSEC" {
                    section.clear();
                }
                record = value.to_string();
                // Polyline points and block attributes belong to another entity.
                if section == "ENTITIES" && !matches!(value, "ENDSEC" | "VERTEX" | "SEQEND" | "ATTRIB") {
                    let kind = if entities.len() < 1000 || entities.contains_key(value) { value } else { "other" };
                    *entities.entry(kind.to_string()).or_insert(0) += 1;
                }
            }
            2 if expect_section => {
                section = value.to_string();
                expect_section = false;
            }
            2 if section == "TABLES" && record == "LAYER" => {
                layer_count += 1;
                if layers.len() < 12 {
                    layers.push(value.to_string());
                }
            }
            9 => var = value.to_string(),
            1 if var == "$ACADVER" => version = Some(value.to_string()),
            70 if var == "$INSUNITS" && section == "HEADER" => unit = Some(value.to_string()),
            _ => {}
        }
    }
    anyhow::ensure!(seen_any, "This doesn't look like a DXF file");
    if let Some(v) = version {
        let year = match v.as_str() {
            "AC1009" => "R12", "AC1015" => "2000", "AC1018" => "2004", "AC1021" => "2007",
            "AC1024" => "2010", "AC1027" => "2013", "AC1032" => "2018", _ => "",
        };
        f.add("Version", if year.is_empty() { v } else { format!("AutoCAD {year}") });
    }
    if let Some(u) = unit {
        f.add("Units", match u.as_str() { "0" => "not set", "1" => "inches", "2" => "feet", "4" => "mm", "5" => "cm", "6" => "m", _ => "other" });
    }
    f.add("Entities", entities.values().sum::<usize>());
    f.add("Kinds", tally(&entities, 8));
    f.add("Layers", format!("{layer_count}{}", if layers.is_empty() { String::new() } else { format!(": {}", names(&layers, layer_count)) }));
    Ok(())
}

/// The records of a STEP-style file (STEP and IFC): text up to each `;`,
/// where quotes can hold a `;`.
fn records(t: &str) -> impl Iterator<Item = &str> {
    let mut quoted = false;
    t.split(move |c| {
        if c == '\'' {
            quoted = !quoted;
        }
        c == ';' && !quoted
    })
}

/// `#12 = NAME(args)` gives ("NAME", "args)"). Header records have no `#12 =`.
fn entity(rec: &str) -> Option<(String, &str)> {
    let rec = rec.trim();
    let body = if rec.starts_with('#') { rec.split_once('=')?.1.trim_start() } else { rec };
    let (name, args) = body.split_once('(')?;
    let name = name.trim();
    (!name.is_empty()).then(|| (name.to_uppercase(), args))
}

/// The quoted strings in a record, in order. `''` in one is an apostrophe,
/// and letters such as č are written `\X2\010D\X0\`.
fn strings(args: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut pieces = args.split('\'').skip(1).peekable();
    while let Some(piece) = pieces.next() {
        let mut s = piece.to_string();
        // Nothing between two quotes after a string: they were one apostrophe.
        while pieces.next_if(|between| between.is_empty()).is_some() {
            let Some(more) = pieces.next() else { break };
            s = s + "'" + more;
        }
        out.push(letters(&s));
        pieces.next(); // what is between two strings
    }
    out
}

fn letters(s: &str) -> String {
    let mut parts = s.split("\\X2\\");
    let mut out = parts.next().unwrap_or_default().to_string();
    for part in parts {
        let (hex, rest) = part.split_once("\\X0\\").unwrap_or((part, ""));
        let units: Vec<u16> = hex.as_bytes().chunks(4).filter_map(|c| u16::from_str_radix(std::str::from_utf8(c).ok()?, 16).ok()).collect();
        out += &String::from_utf16_lossy(&units);
        out += rest;
    }
    out
}

fn step(t: &str, f: &mut Facts) -> Result<()> {
    anyhow::ensure!(t.trim_start().starts_with("ISO-10303-21"), "This doesn't look like a STEP file");
    let (mut products, mut solids, mut shells, mut faces) = (Vec::new(), 0, 0, 0);
    let mut unit = None;
    for rec in records(t) {
        let flat = || rec.replace(char::is_whitespace, "");
        if unit.is_none() && rec.contains("LENGTH_UNIT") {
            let r = flat().to_uppercase();
            unit = if r.contains("'INCH'") { Some("inches") }
                else if r.contains("SI_UNIT(.MILLI.,.METRE.)") { Some("mm") }
                else if r.contains("SI_UNIT(.CENTI.,.METRE.)") { Some("cm") }
                else if r.contains("SI_UNIT($,.METRE.)") { Some("m") }
                else { None };
        }
        let Some((name, args)) = entity(rec) else { continue };
        match name.as_str() {
            "FILE_SCHEMA" => f.add("Schema", strings(args).join(", ")),
            "PRODUCT" => {
                let s = strings(args);
                let n = s.get(1).filter(|n| !n.is_empty()).or(s.first()).cloned().unwrap_or_default();
                if !n.is_empty() && products.len() < 5000 && !products.contains(&n) {
                    products.push(n);
                }
            }
            "MANIFOLD_SOLID_BREP" | "BREP_WITH_VOIDS" => solids += 1,
            "SHELL_BASED_SURFACE_MODEL" => shells += 1,
            "ADVANCED_FACE" | "FACE_SURFACE" => faces += 1,
            _ => {}
        }
    }
    f.add("Units", unit.unwrap_or("not stated"));
    f.add("Parts", format!("{}{}", products.len(), if products.is_empty() { String::new() } else { format!(": {}", names(&products[..products.len().min(10)], products.len())) }));
    f.add("Solids", solids);
    f.count("Surface models", shells);
    f.add("Faces", faces);
    Ok(())
}

fn ifc(t: &str, f: &mut Facts) -> Result<()> {
    anyhow::ensure!(t.trim_start().starts_with("ISO-10303-21"), "This doesn't look like an IFC file");
    const SHOWN: &[(&str, &str)] = &[
        ("IFCWALL", "walls"), ("IFCWALLSTANDARDCASE", "walls"), ("IFCSLAB", "slabs"), ("IFCDOOR", "doors"), ("IFCWINDOW", "windows"),
        ("IFCCOLUMN", "columns"), ("IFCBEAM", "beams"), ("IFCROOF", "roofs"), ("IFCSTAIR", "stairs"), ("IFCSPACE", "spaces"),
        ("IFCCURTAINWALL", "curtain walls"), ("IFCCOVERING", "coverings"), ("IFCRAILING", "railings"), ("IFCFOOTING", "footings"),
        ("IFCFURNISHINGELEMENT", "furniture"), ("IFCFURNITURE", "furniture"), ("IFCBUILDINGELEMENTPROXY", "proxies"),
    ];
    let mut counts = BTreeMap::new();
    let (mut project, mut storeys) = (None, Vec::new());
    for rec in records(t) {
        let Some((name, args)) = entity(rec) else { continue };
        // GlobalId, then Name. (An empty name is written $ and shifts nothing we show.)
        let title = || strings(args).get(1).cloned().unwrap_or_default();
        match name.as_str() {
            "FILE_SCHEMA" => f.add("Schema", strings(args).join(", ")),
            "IFCPROJECT" => project = Some(title()),
            "IFCBUILDINGSTOREY" => storeys.push(title()),
            _ => {
                if let Some((_, label)) = SHOWN.iter().find(|(n, _)| *n == name) {
                    *counts.entry(label.to_string()).or_insert(0) += 1;
                }
            }
        }
    }
    f.add("Project", project.unwrap_or_default());
    f.add("Storeys", format!("{}{}", storeys.len(), if storeys.is_empty() { String::new() } else { format!(": {}", names(&storeys[..storeys.len().min(12)], storeys.len())) }));
    f.add("Elements", if counts.is_empty() { "no building elements".into() } else { tally(&counts, 14) });
    Ok(())
}

fn gerber(t: &str, f: &mut Facts) -> Result<()> {
    let (mut flashes, mut draws, mut apertures) = (0, 0, 0);
    let mut unit = None;
    for cmd in t.split('*').map(|c| c.trim_start_matches(|c: char| c == '%' || c.is_whitespace()).trim_end()) {
        if cmd.starts_with("MOMM") {
            unit = Some("mm");
        } else if cmd.starts_with("MOIN") {
            unit = Some("inches");
        } else if let Some(v) = cmd.strip_prefix("TF.FileFunction,") {
            f.add("Layer", v.replace(',', ", "));
        } else if cmd.starts_with("ADD") {
            apertures += 1;
        } else if cmd.ends_with("D03") {
            flashes += 1;
        } else if cmd.ends_with("D01") {
            draws += 1;
        }
    }
    anyhow::ensure!(unit.is_some() || apertures > 0, "This doesn't look like a Gerber file");
    f.add("Units", unit.unwrap_or("not stated"));
    f.add("Apertures", apertures);
    f.add("Pads (flashes)", flashes);
    f.add("Drawn segments", draws);
    Ok(())
}

fn svg(t: &str, f: &mut Facts) -> Result<()> {
    let start = t.find("<svg").context("This doesn't look like an SVG file")?;
    let tag = &t[start..start + t[start..].find('>').context("The SVG file is cut off")?];
    let attr = |name: &str| {
        let i = tag.find(&format!(" {name}=")).or_else(|| tag.find(&format!("\n{name}=")))?;
        let rest = &tag[i + name.len() + 2..];
        let q = rest.chars().next()?;
        rest[q.len_utf8()..].split(q).next().map(str::to_string)
    };
    if let (Some(w), Some(h)) = (attr("width"), attr("height")) {
        f.add("Size", format!("{w} × {h}"));
    }
    f.add("View box", attr("viewBox").unwrap_or_default());
    for (label, tags) in [("Paths", &["<path"][..]), ("Shapes", &["<rect", "<circle", "<ellipse", "<polygon", "<polyline", "<line "]), ("Text", &["<text"]), ("Images", &["<image"])] {
        f.count(label, tags.iter().map(|x| t.matches(x).count()).sum());
    }
    f.count("Layers", t.matches("inkscape:groupmode=\"layer\"").count());
    Ok(())
}

fn gcode(t: &str, f: &mut Facts) {
    let (mut moves, mut layers, mut tools) = (0, 0, Vec::new());
    for line in t.lines().map(str::trim) {
        if let Some(c) = line.strip_prefix(';') {
            let c = c.trim();
            if c == "LAYER_CHANGE" || c.starts_with("LAYER:") {
                layers += 1;
            } else if let Some((k, v)) = c.split_once('=') {
                match k.trim() {
                    "estimated printing time (normal mode)" => f.add("Print time", v.trim()),
                    "filament used [mm]" => f.add("Filament (mm)", v.trim()),
                    "filament used [g]" => f.add("Filament (g)", v.trim()),
                    _ => {}
                }
            }
        } else if ["G0", "G1", "G2", "G3", "G00", "G01", "G02", "G03"].contains(&line.split_whitespace().next().unwrap_or("")) {
            moves += 1;
        } else if tools.len() < 50 && line.len() > 1 && line.starts_with('T') && line[1..].bytes().all(|b| b.is_ascii_digit()) && !tools.contains(&line) {
            tools.push(line);
        }
    }
    f.count("Layers", layers);
    f.add("Moves", moves);
    f.add("Tools", tools.join(", "));
}

fn wav(b: &[u8], f: &mut Facts) -> Result<()> {
    anyhow::ensure!(b.len() > 12 && &b[..4] == b"RIFF" && &b[8..12] == b"WAVE", "This doesn't look like a WAV file");
    let le = |at: usize, n: usize| b.get(at..at + n).map(|s| s.iter().rev().fold(0u64, |a, x| a << 8 | *x as u64));
    let mut at = 12;
    let mut per_second = 0;
    while let Some(len) = le(at + 4, 4) {
        match &b[at..at + 4] {
            b"fmt " => {
                f.add("Channels", le(at + 10, 2).unwrap_or(0));
                f.add("Sample rate", format!("{} Hz", le(at + 12, 4).unwrap_or(0)));
                f.add("Bit depth", le(at + 22, 2).unwrap_or(0));
                per_second = le(at + 16, 4).unwrap_or(0);
            }
            b"data" if per_second > 0 => {
                let real = len.min((b.len() - at - 8) as u64);
                f.add("Length", format!("{} s", num(real as f64 / per_second as f64)));
            }
            _ => {}
        }
        at = at + 8 + len as usize + (len as usize & 1);
    }
    Ok(())
}

fn separator(head: &str) -> char {
    [',', ';', '\t'].into_iter().max_by_key(|s| head.matches(*s).count()).unwrap_or(',')
}

fn cells(line: &str, sep: char) -> impl Iterator<Item = &str> {
    let mut quoted = false;
    let split = line.split(move |c| {
        quoted ^= c == '"';
        c == sep && !quoted
    });
    split.map(|c| c.trim().trim_matches('"'))
}

const MOST_COLUMNS: usize = 10_000;

/// Column names, rows of numbers (at most `most`, evenly picked; None for a
/// cell that is no number) and how many rows there are.
pub type Numbers = (Vec<String>, Vec<Vec<Option<f64>>>, usize);

pub fn numbers(path: &Path, most: usize) -> Result<Numbers> {
    anyhow::ensure!(std::fs::metadata(path)?.len() <= 50_000_000, "This table is over 50 MB");
    let bytes = std::fs::read(path)?;
    let text = String::from_utf8_lossy(&bytes);
    let lines: Vec<&str> = text.trim_start_matches('\u{feff}').lines().filter(|l| !l.trim().is_empty() && !l.starts_with('#')).collect();
    let head = lines.first().context("This table is empty")?;
    let sep = separator(head);
    // 1,5 is a number where columns are parted by ; or tabs.
    let number = |c: &str| if sep == ',' { c.parse::<f64>() } else { c.replace(',', ".").parse() }.ok().filter(|n| n.is_finite());
    let first: Vec<String> = cells(head, sep).take(MOST_COLUMNS + 1).map(String::from).collect();
    anyhow::ensure!(first.len() <= MOST_COLUMNS, "This table has more than {MOST_COLUMNS} columns, too many for a graph");
    let named = first.iter().any(|c| number(c).is_none());
    let names = if named { first } else { (1..=first.len()).map(|n| format!("Column {n}")).collect() };
    let rows = &lines[usize::from(named)..];
    let step = rows.len().div_ceil(most.max(1)).max(1);
    let picked: Vec<Vec<Option<f64>>> = rows.iter().step_by(step).map(|l| cells(l, sep).take(MOST_COLUMNS).map(number).collect()).collect();
    anyhow::ensure!(picked.iter().flatten().any(Option::is_some), "There are no numbers in this table");
    Ok((names, picked, rows.len()))
}

fn csv(t: &str, f: &mut Facts) {
    let mut rows = t.lines().filter(|l| !l.trim().is_empty());
    let head = rows.next().unwrap_or("");
    // Counted, not kept: a line can hold 300 million.
    let (mut count, mut named, mut first) = (0, false, Vec::new());
    for c in cells(head, separator(head)) {
        count += 1;
        named |= !c.is_empty() && c.parse::<f64>().is_err();
        if first.len() < 12 {
            first.push(c.to_string());
        }
    }
    f.add("Rows", rows.count() + usize::from(!head.is_empty()));
    f.add("Columns", count);
    if named {
        f.add("First row", names(&first, count));
    }
}

fn xyz(t: &str, f: &mut Facts) -> Result<()> {
    let mut lines = t.lines();
    let n: usize = lines.next().and_then(|l| l.trim().parse().ok()).context("This doesn't look like an XYZ molecule")?;
    f.add("Name", lines.next().unwrap_or("").trim());
    let mut atoms = BTreeMap::new();
    for l in lines.take(n) {
        if let Some(e) = l.split_whitespace().next() {
            *atoms.entry(e.to_string()).or_insert(0) += 1;
        }
    }
    f.add("Atoms", n);
    f.add("Elements", tally(&atoms, 12));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn look(name: &str, data: &[u8]) -> Result<Summary> {
        let dir = std::env::temp_dir().join(format!("taricha-inspect-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join(name);
        std::fs::write(&p, data).unwrap();
        inspect(&p)
    }
    fn fact(s: &Summary, label: &str) -> String {
        s.facts.iter().find(|(l, _)| l == label).map(|(_, v)| v.clone()).unwrap_or_default()
    }

    #[test]
    fn dxf_layers_units_and_entities() {
        let s = look("a.dxf", b"0\nSECTION\n2\nHEADER\n9\n$ACADVER\n1\nAC1015\n9\n$INSUNITS\n70\n4\n0\nENDSEC\n0\nSECTION\n2\nTABLES\n0\nTABLE\n2\nLAYER\n0\nLAYER\n2\nWalls\n0\nLAYER\n2\nDoors\n0\nENDTAB\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n0\nLINE\n8\nWalls\n0\nLINE\n0\nCIRCLE\n0\nENDSEC\n0\nEOF\n").unwrap();
        assert_eq!(fact(&s, "Version"), "AutoCAD 2000");
        assert_eq!(fact(&s, "Units"), "mm");
        assert_eq!(fact(&s, "Kinds"), "2 LINE, 1 CIRCLE");
        assert_eq!(fact(&s, "Layers"), "2: Walls, Doors");
    }

    #[test]
    fn step_parts_and_units() {
        let s = look("a.step", b"ISO-10303-21;\nHEADER;\nFILE_SCHEMA(('AP214'));\nENDSEC;\nDATA;\n#1=PRODUCT('id','Bracket; left','',(#2));\n#3=MANIFOLD_SOLID_BREP('',#4);\n#5 = ADVANCED_FACE('',(#6),#7,.T.);\n#8=(LENGTH_UNIT() NAMED_UNIT(*) SI_UNIT(.MILLI.,.METRE.));\nENDSEC;\nEND-ISO-10303-21;").unwrap();
        assert_eq!(fact(&s, "Parts"), "1: Bracket; left");
        assert_eq!((fact(&s, "Solids"), fact(&s, "Faces"), fact(&s, "Units")), ("1".into(), "1".into(), "mm".into()));
    }

    #[test]
    fn ifc_elements() {
        let s = look("a.ifc", b"ISO-10303-21;\nFILE_SCHEMA(('IFC4'));\n#1=IFCPROJECT('g',#2,'House',$);\n#3=IFCBUILDINGSTOREY('g',#2,'Ground',$);\n#4=IFCWALL('g',#2,'W1');\n#5=IFCWALLSTANDARDCASE('g',#2,'W2');\n#6=IFCDOOR('g',#2,'D');").unwrap();
        assert_eq!(fact(&s, "Project"), "House");
        assert_eq!(fact(&s, "Elements"), "2 walls, 1 doors");
        let s = look("b.ifc", br"ISO-10303-21;#1=IFCPROJECT('g',#2,'Ana''s ku\X2\0107\X0\a',$);#3=IFCBUILDINGSTOREY('g',#2,'',$);").unwrap();
        assert_eq!(fact(&s, "Project"), "Ana's kuća");
        assert_eq!(strings("'a','','b''s',$,'','''q''')"), ["a", "", "b's", "", "'q'"]);
    }

    #[test]
    fn gerber_and_svg_and_csv() {
        let g = look("a.gbr", b"%TF.FileFunction,Copper,L1,Top*%\n%MOMM*%\n%ADD10C,0.5*%\nD10*\nX0Y0D03*\nX1Y1D02*\nX2Y2D01*\nM02*").unwrap();
        assert_eq!((fact(&g, "Layer"), fact(&g, "Pads (flashes)"), fact(&g, "Drawn segments")), ("Copper, L1, Top".into(), "1".into(), "1".into()));
        let v = look("a.svg", b"<svg xmlns='x' width=\"10mm\" height=\"5mm\"><path d=''/><rect/></svg>").unwrap();
        assert_eq!(fact(&v, "Size"), "10mm \u{d7} 5mm");
        let c = look("a.csv", b"load;stress\n1;2\n3;4\n").unwrap();
        assert_eq!((fact(&c, "Rows"), fact(&c, "Columns")), ("3".into(), "2".into()));
        let at = std::env::temp_dir().join(format!("taricha-inspect-{}", std::process::id())).join("n.csv");
        std::fs::write(&at, "t;bend\n0;1,5\n1;x\n2;3\n").unwrap();
        assert_eq!(numbers(&at, 2).unwrap(), (vec!["t".to_string(), "bend".into()], vec![vec![Some(0.0), Some(1.5)], vec![Some(2.0), Some(3.0)]], 3));
        let c = look("b.csv", b"\"size, mm\",load\n1,2\n").unwrap();
        assert_eq!(fact(&c, "First row"), "size, mm, load");
    }

    #[test]
    fn broken_files_give_an_error_not_a_panic() {
        for name in READABLE.iter().map(|e| format!("bad.{e}")) {
            for data in [&b""[..], b"garbage \xff\xfe", b"solid", b"RIFF\xff\xff\xff\xffWAVEfmt \xff\xff\xff\xff", b"ISO-10303-21;#1=(;''", b"<svg", b"0\nSECTION", &[0xff; 90]] {
                let _ = look(&name, data);
            }
        }
    }
}
