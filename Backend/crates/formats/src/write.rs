//! Writing engineering files: a mesh as STEP, IFC or DXF, and the lines of a
//! DXF drawing as a Gerber board outline. All sizes are millimetres.
//!
//! What can't be carried over is refused or named in the answer, never left
//! out silently: a mesh has flat faces, so its STEP has flat faces too.

use crate::Mesh;
use anyhow::{bail, ensure, Result};
use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;
use std::path::Path;

type P = [f64; 3];

/// STEP and IFC files of more triangles than this are too slow to open.
const MAX_TRIANGLES: usize = 60_000;

/// Convert `from` into `to`; the endings say what to what. Returns a sentence
/// about the result.
pub fn convert(from: &Path, to: &Path) -> Result<String> {
    let name = from.file_stem().unwrap_or_default().to_string_lossy().to_string();
    let (text, said) = match (crate::inspect::ext(from).as_str(), crate::inspect::ext(to).as_str()) {
        ("dxf", "gbr") => gerber(&String::from_utf8_lossy(&std::fs::read(from)?))?,
        ("stl", kind) => {
            let solid = Solid::of(&crate::read(from)?)?;
            let parts = solid.parts.len();
            let (text, faces) = match kind {
                "step" => (solid.step(&name), solid.faces()),
                "ifc" => (solid.ifc(&name), solid.faces()),
                "dxf" => (solid.dxf(), solid.triangles.len()),
                other => bail!("Taricha can't write a .{other} file"),
            };
            let what = match (kind, solid.closed) {
                ("dxf", _) => "",
                (_, true) => if parts == 1 { ", one solid" } else { ", solids" },
                _ => ", a surface and not a solid: the shape isn't closed, has a hollow inside or has parts that touch",
            };
            (text, {
                let [x, y, z] = solid.size;
                format!("{faces} flat faces in {parts} part{}{what}. {x:.1} × {y:.1} × {z:.1}, counted as millimetres.{}", if parts == 1 { "" } else { "s" }, if kind == "dxf" { " FreeCAD, KiCad and Inkscape skip 3D faces in a DXF: use STEP for those. LibreCAD draws them flat, seen from above." } else { "" })
            })
        }
        (a, b) => bail!("Taricha can't make a .{b} file from a .{a} file"),
    };
    // Whole or not at all: a full disk must not cut off the version before.
    static COUNT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let n = COUNT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let half = to.with_extension(format!("taricha-{}-{n}", std::process::id()));
    let mut file = std::fs::OpenOptions::new().write(true).create_new(true).open(&half)?;
    let done = std::io::Write::write_all(&mut file, text.as_bytes());
    drop(file);
    done.and_then(|_| std::fs::rename(&half, to)).inspect_err(|_| {
        let _ = std::fs::remove_file(&half);
    })?;
    Ok(said)
}

/*──────────────── A mesh with corners shared and flat areas joined ────────────────*/

/// A flat face: its outline first, then its holes. Corners run counterclockwise
/// seen from outside.
struct Face {
    normal: P,
    loops: Vec<Vec<usize>>,
}

struct Solid {
    points: Vec<P>,
    triangles: Vec<[usize; 3]>,
    parts: Vec<Vec<Face>>,
    /// Every part is a closed shape with its outside facing out.
    closed: bool,
    size: P,
    /// How far a corner may lie from its flat face.
    slack: f64,
}

fn sub(a: P, b: P) -> P {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn cross(a: P, b: P) -> P {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn dot(a: P, b: P) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn unit(a: P) -> P {
    let l = dot(a, a).sqrt();
    [a[0] / l, a[1] / l, a[2] / l]
}

impl Solid {
    fn of(mesh: &Mesh) -> Result<Self> {
        ensure!(mesh.vertices.iter().flatten().all(|v| v.is_finite()), "the file has a corner without a place");
        let too_many = |n: usize| format!("this shape has {n} triangles and Taricha converts up to {MAX_TRIANGLES}. Make it simpler first");
        ensure!(mesh.faces.len() <= MAX_TRIANGLES, too_many(mesh.faces.len()));
        let end = |i: usize, pick: fn(f64, f64) -> f64| mesh.vertices.iter().map(|v| v[i]).reduce(pick).unwrap_or(0.0);
        let extent = [0, 1, 2].map(|i| end(i, f64::max) - end(i, f64::min));
        let size = mesh.vertices.iter().flatten().fold(0.0f64, |a, v| a.max(v.abs()));
        // STL holds about seven digits, so corners this close are the same one.
        let near = (size * 1e-6).max(1e-6);
        // Map coordinates: corners a hand apart would become one.
        ensure!(size * 1e-6 <= extent.iter().fold(0.0f64, |a, v| a.max(*v)) * 1e-3, "this shape lies too far from the zero point to keep its details. Move it closer and export it again");
        let mut points = Vec::new();
        let mut known: HashMap<[i64; 3], usize> = HashMap::new();
        let mut index = Vec::with_capacity(mesh.vertices.len());
        for v in &mesh.vertices {
            let cell = v.map(|c| (c / near).round() as i64);
            // A corner may lie on the edge of its cell: look next door too.
            let found = (0..27).find_map(|n| known.get(&[cell[0] + n % 3 - 1, cell[1] + n / 3 % 3 - 1, cell[2] + n / 9 - 1]).copied().filter(|i: &usize| {
                let d = sub(points[*i], *v);
                dot(d, d) <= near * near
            }));
            index.push(found.unwrap_or_else(|| {
                points.push(*v);
                known.insert(cell, points.len() - 1);
                points.len() - 1
            }));
        }
        let area = |t: &[usize; 3]| {
            let c = cross(sub(points[t[1]], points[t[0]]), sub(points[t[2]], points[t[0]]));
            dot(c, c).sqrt()
        };
        let mut triangles = Vec::new();
        for f in &mesh.faces {
            for i in 1..f.len().saturating_sub(1) {
                let t = [index[f[0]], index[f[i]], index[f[i + 1]]];
                if t[0] != t[1] && t[1] != t[2] && t[0] != t[2] && area(&t) > near * near {
                    triangles.push(t);
                }
            }
        }
        ensure!(!triangles.is_empty(), "there is no shape in this file");
        ensure!(triangles.len() <= MAX_TRIANGLES, too_many(triangles.len()));

        // Which triangles have which edge, in its direction.
        let mut edges: HashMap<(usize, usize), Vec<usize>> = HashMap::new();
        for (i, t) in triangles.iter().enumerate() {
            for e in sides(t) {
                edges.entry(e).or_default().push(i);
            }
        }
        let next_to = |i: usize| -> Vec<usize> {
            // Only where exactly two triangles meet is it clear what is beside.
            sides(&triangles[i]).filter_map(|(a, b)| match (edges[&(a, b)].len(), edges.get(&(b, a)).map(Vec::as_slice)) { (1, Some([j])) => Some(*j), _ => None }).collect()
        };
        let mut closed = edges.iter().all(|((a, b), v)| v.len() == 1 && edges.get(&(*b, *a)).is_some_and(|w| w.len() == 1));

        // Parts, then the flat areas in each.
        let normals: Vec<P> = triangles.iter().map(|t| unit(cross(sub(points[t[1]], points[t[0]]), sub(points[t[2]], points[t[0]])))).collect();
        let mut part_of = vec![usize::MAX; triangles.len()];
        let mut groups: Vec<Vec<usize>> = Vec::new();
        for i in 0..triangles.len() {
            if part_of[i] == usize::MAX {
                let n = groups.len();
                groups.push(spread(i, &next_to, |_| true, &mut part_of, n));
            }
        }
        // The volume says which way a part faces.
        let volume = |g: &[usize]| g.iter().map(|i| { let t = triangles[*i]; dot(points[t[0]], cross(points[t[1]], points[t[2]])) }).sum::<f64>();
        let volumes: Vec<f64> = groups.iter().map(|g| volume(g)).collect();
        let inside_out = closed && volumes.iter().all(|v| *v < 0.0);
        closed &= inside_out || volumes.iter().all(|v| *v > 0.0);

        let mut area_of = vec![usize::MAX; triangles.len()];
        let mut count = 0;
        let mut parts = Vec::new();
        for g in &groups {
            let mut faces = Vec::new();
            for &i in g {
                if area_of[i] != usize::MAX {
                    continue;
                }
                let (n, at) = (normals[i], points[triangles[i][0]]);
                let flat = |j: usize| dot(normals[j], n) > 0.999_999 && triangles[j].iter().all(|p| dot(sub(points[*p], at), n).abs() < 4.0 * near);
                let area = spread(i, &next_to, flat, &mut area_of, count);
                count += 1;
                match outline(&area, &triangles, &points, n) {
                    Some(loops) => faces.push(Face { normal: n, loops }),
                    // Corners that touch leave more than one way round.
                    None => faces.extend(area.iter().map(|j| Face { normal: normals[*j], loops: vec![triangles[*j].to_vec()] })),
                }
            }
            parts.push(faces);
        }
        if inside_out {
            for f in parts.iter_mut().flatten() {
                f.normal = f.normal.map(|c| -c);
                f.loops.iter_mut().for_each(|l| l.reverse());
            }
        }
        Ok(Self { points, triangles, parts, closed, size: extent, slack: 4.0 * near })
    }

    fn faces(&self) -> usize {
        self.parts.iter().map(Vec::len).sum()
    }

    /*──────────────── STEP (AP214) ────────────────*/

    fn step(&self, name: &str) -> String {
        let mut s = Lines::new(100);
        let name = quoted(name);
        let origin = s.add("CARTESIAN_POINT('',(0.,0.,0.))");
        let (z, x) = (s.add("DIRECTION('',(0.,0.,1.))"), s.add("DIRECTION('',(1.,0.,0.))"));
        let axes = s.add(&format!("AXIS2_PLACEMENT_3D('',#{origin},#{z},#{x})"));
        let points: Vec<usize> = self.points.iter().map(|p| s.add(&format!("CARTESIAN_POINT('',{})", triple(*p)))).collect();
        let corners: Vec<usize> = points.iter().map(|p| s.add(&format!("VERTEX_POINT('',#{p})"))).collect();
        let mut edges: HashMap<(usize, usize), usize> = HashMap::new();
        let mut items = vec![axes];
        for part in &self.parts {
            let mut faces = Vec::new();
            for f in part {
                let mut bounds = Vec::new();
                for (i, l) in f.loops.iter().enumerate() {
                    let mut round = Vec::new();
                    for (a, b) in ring(l) {
                        let (low, high) = (a.min(b), a.max(b));
                        let edge = *edges.entry((low, high)).or_insert_with(|| {
                            let d = sub(self.points[high], self.points[low]);
                            let dir = s.add(&format!("DIRECTION('',{})", direction(unit(d))));
                            let vector = s.add(&format!("VECTOR('',#{dir},1.)"));
                            let line = s.add(&format!("LINE('',#{},#{vector})", points[low]));
                            s.add(&format!("EDGE_CURVE('',#{},#{},#{line},.T.)", corners[low], corners[high]))
                        });
                        round.push(s.add(&format!("ORIENTED_EDGE('',*,*,#{edge},{})", if a == low { ".T." } else { ".F." })));
                    }
                    let l = s.add(&format!("EDGE_LOOP('',{})", list(&round)));
                    bounds.push(s.add(&format!("{}('',#{l},.T.)", if i == 0 { "FACE_OUTER_BOUND" } else { "FACE_BOUND" })));
                }
                let (a, b) = (self.points[f.loops[0][0]], self.points[f.loops[0][1]]);
                let n = s.add(&format!("DIRECTION('',{})", direction(f.normal)));
                let along = s.add(&format!("DIRECTION('',{})", direction(unit(sub(b, a)))));
                let at = s.add(&format!("AXIS2_PLACEMENT_3D('',#{},#{n},#{along})", points[f.loops[0][0]]));
                let plane = s.add(&format!("PLANE('',#{at})"));
                faces.push(s.add(&format!("ADVANCED_FACE('',{},#{plane},.T.)", list(&bounds))));
            }
            let shell = s.add(&format!("{}('',{})", if self.closed { "CLOSED_SHELL" } else { "OPEN_SHELL" }, list(&faces)));
            items.push(s.add(&if self.closed { format!("MANIFOLD_SOLID_BREP({name},#{shell})") } else { format!("SHELL_BASED_SURFACE_MODEL({name},(#{shell}))") }));
        }
        let kind = if self.closed { "ADVANCED_BREP_SHAPE_REPRESENTATION" } else { "MANIFOLD_SURFACE_SHAPE_REPRESENTATION" };
        let slack = number(self.slack);
        let head = format!("#1=APPLICATION_CONTEXT('core data for automotive mechanical design processes');\n\
            #2=APPLICATION_PROTOCOL_DEFINITION('international standard','automotive_design',2000,#1);\n\
            #3=PRODUCT_CONTEXT('',#1,'mechanical');\n#5=PRODUCT_RELATED_PRODUCT_CATEGORY('part',$,(#4));\n\
            #6=PRODUCT_DEFINITION_FORMATION('','',#4);\n#7=PRODUCT_DEFINITION_CONTEXT('part definition',#1,'design');\n\
            #8=PRODUCT_DEFINITION('design','',#6,#7);\n#9=PRODUCT_DEFINITION_SHAPE('','',#8);\n\
            #10=(LENGTH_UNIT()NAMED_UNIT(*)SI_UNIT(.MILLI.,.METRE.));\n#11=(NAMED_UNIT(*)PLANE_ANGLE_UNIT()SI_UNIT($,.RADIAN.));\n\
            #12=(NAMED_UNIT(*)SI_UNIT($,.STERADIAN.)SOLID_ANGLE_UNIT());\n\
            #13=UNCERTAINTY_MEASURE_WITH_UNIT(LENGTH_MEASURE({slack}),#10,'distance_accuracy_value','');\n\
            #14=(GEOMETRIC_REPRESENTATION_CONTEXT(3)GLOBAL_UNCERTAINTY_ASSIGNED_CONTEXT((#13))GLOBAL_UNIT_ASSIGNED_CONTEXT((#10,#11,#12))REPRESENTATION_CONTEXT('',''));\n");
        format!(
            "ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION(('flat faces from a mesh'),'2;1');\nFILE_NAME({name},'1970-01-01T00:00:00',(''),(''),'','Taricha','');\n\
             FILE_SCHEMA(('AUTOMOTIVE_DESIGN {{ 1 0 10303 214 1 1 1 1 }}'));\nENDSEC;\nDATA;\n{head}#4=PRODUCT({name},{name},'',(#3));\n\
             #15={kind}({name},{},#14);\n#16=SHAPE_DEFINITION_REPRESENTATION(#9,#15);\n{}ENDSEC;\nEND-ISO-10303-21;\n",
            list(&items), s.text
        )
    }

    /*──────────────── IFC 4 ────────────────*/

    fn ifc(&self, name: &str) -> String {
        let mut s = Lines::new(100);
        let plain = name;
        let name = quoted(name);
        let points: Vec<usize> = self.points.iter().map(|p| s.add(&format!("IFCCARTESIANPOINT({})", triple(*p)))).collect();
        let mut elements = Vec::new();
        for (n, part) in self.parts.iter().enumerate() {
            let faces: Vec<usize> = part.iter().map(|f| {
                let bounds: Vec<usize> = f.loops.iter().enumerate().map(|(i, l)| {
                    let l = s.add(&format!("IFCPOLYLOOP({})", list(&l.iter().map(|p| points[*p]).collect::<Vec<_>>())));
                    s.add(&format!("{}(#{l},.T.)", if i == 0 { "IFCFACEOUTERBOUND" } else { "IFCFACEBOUND" }))
                }).collect();
                s.add(&format!("IFCFACE({})", list(&bounds)))
            }).collect();
            let (shape, kind) = if self.closed {
                let shell = s.add(&format!("IFCCLOSEDSHELL({})", list(&faces)));
                (s.add(&format!("IFCFACETEDBREP(#{shell})")), "Brep")
            } else {
                let shell = s.add(&format!("IFCOPENSHELL({})", list(&faces)));
                (s.add(&format!("IFCSHELLBASEDSURFACEMODEL((#{shell}))")), "SurfaceModel")
            };
            let body = s.add(&format!("IFCSHAPEREPRESENTATION(#8,'Body','{kind}',(#{shape}))"));
            let shown = s.add(&format!("IFCPRODUCTDEFINITIONSHAPE($,$,(#{body}))"));
            let called = if self.parts.len() == 1 { name.clone() } else { quoted(&format!("{plain} {}", n + 1)) };
            elements.push(s.add(&format!("IFCBUILDINGELEMENTPROXY('{}',$,{called},$,$,#22,#{shown},$,$)", guid(plain, n + 10))));
        }
        let id = |n: usize| guid(plain, n);
        format!(
            "ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION(('ViewDefinition [DesignTransferView_V1.0]'),'2;1');\nFILE_NAME({name},'1970-01-01T00:00:00',(''),(''),'','Taricha','');\nFILE_SCHEMA(('IFC4'));\nENDSEC;\nDATA;\n\
             #1=IFCSIUNIT(*,.LENGTHUNIT.,.MILLI.,.METRE.);\n#2=IFCSIUNIT(*,.AREAUNIT.,$,.SQUARE_METRE.);\n#3=IFCSIUNIT(*,.VOLUMEUNIT.,$,.CUBIC_METRE.);\n#4=IFCSIUNIT(*,.PLANEANGLEUNIT.,$,.RADIAN.);\n\
             #5=IFCUNITASSIGNMENT((#1,#2,#3,#4));\n#6=IFCCARTESIANPOINT((0.,0.,0.));\n#7=IFCAXIS2PLACEMENT3D(#6,$,$);\n\
             #8=IFCGEOMETRICREPRESENTATIONCONTEXT($,'Model',3,{},#7,$);\n#9=IFCPROJECT('{}',$,{name},$,$,$,$,(#8),#5);\n\
             #19=IFCLOCALPLACEMENT($,#7);\n#20=IFCLOCALPLACEMENT(#19,#7);\n#21=IFCLOCALPLACEMENT(#20,#7);\n#22=IFCLOCALPLACEMENT(#21,#7);\n\
             #10=IFCSITE('{}',$,'Site',$,$,#19,$,$,.ELEMENT.,$,$,$,$,$);\n#11=IFCBUILDING('{}',$,'Building',$,$,#20,$,$,.ELEMENT.,$,$,$);\n\
             #12=IFCBUILDINGSTOREY('{}',$,'Ground',$,$,#21,$,$,.ELEMENT.,0.);\n#13=IFCRELAGGREGATES('{}',$,$,$,#9,(#10));\n#14=IFCRELAGGREGATES('{}',$,$,$,#10,(#11));\n\
             #15=IFCRELAGGREGATES('{}',$,$,$,#11,(#12));\n#16=IFCRELCONTAINEDINSPATIALSTRUCTURE('{}',$,$,$,{},#12);\n{}ENDSEC;\nEND-ISO-10303-21;\n",
            number(self.slack), id(0), id(1), id(2), id(3), id(4), id(5), id(6), id(7), list(&elements), s.text
        )
    }

    /*──────────────── DXF (R12, which AutoCAD and most CAD apps read (not FreeCAD, KiCad or Inkscape: they skip 3D faces)) ────────────────*/

    fn dxf(&self) -> String {
        let mut out = String::from("999\nTaricha, sizes in millimetres\n0\nSECTION\n2\nHEADER\n9\n$ACADVER\n1\nAC1009\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n");
        for t in &self.triangles {
            out += "0\n3DFACE\n8\n0\n";
            // The fourth corner of a triangle is its third again.
            for (n, p) in [t[0], t[1], t[2], t[2]].iter().enumerate() {
                let [x, y, z] = self.points[*p].map(number);
                let _ = write!(out, "1{n}\n{x}\n2{n}\n{y}\n3{n}\n{z}\n");
            }
        }
        out + "0\nENDSEC\n0\nEOF\n"
    }
}

fn sides(t: &[usize; 3]) -> impl Iterator<Item = (usize, usize)> {
    [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])].into_iter()
}

fn ring(l: &[usize]) -> impl Iterator<Item = (usize, usize)> + '_ {
    (0..l.len()).map(|i| (l[i], l[(i + 1) % l.len()]))
}

/// Everything reached from `start` through neighbours that fit.
fn spread(start: usize, next_to: &impl Fn(usize) -> Vec<usize>, fits: impl Fn(usize) -> bool, mark: &mut [usize], as_: usize) -> Vec<usize> {
    let (mut out, mut at) = (vec![start], 0);
    mark[start] = as_;
    while at < out.len() {
        for j in next_to(out[at]) {
            if mark[j] == usize::MAX && fits(j) {
                mark[j] = as_;
                out.push(j);
            }
        }
        at += 1;
    }
    out
}

/// The way round a flat area: the outside first, then its holes. None when a
/// corner has more than one way on.
fn outline(area: &[usize], triangles: &[[usize; 3]], points: &[P], normal: P) -> Option<Vec<Vec<usize>>> {
    let all: HashSet<(usize, usize)> = area.iter().flat_map(|i| sides(&triangles[*i])).collect();
    let mut next: HashMap<usize, usize> = HashMap::new();
    for (a, b) in all.iter().filter(|(a, b)| !all.contains(&(*b, *a))) {
        if next.insert(*a, *b).is_some() {
            return None;
        }
    }
    // Lowest number first, so the same shape always gives the same file.
    let mut starts: Vec<usize> = next.keys().copied().collect();
    starts.sort_unstable();
    let mut loops = Vec::new();
    for start in starts {
        let (mut l, mut at) = (Vec::new(), start);
        while let Some(to) = next.remove(&at) {
            l.push(at);
            at = to;
        }
        if !l.is_empty() {
            (at == start && l.len() > 2).then_some(())?;
            loops.push(l);
        }
    }
    let size = |l: &[usize]| ring(l).map(|(a, b)| dot(cross(points[a], points[b]), normal)).sum::<f64>();
    let outer = (0..loops.len()).max_by(|a, b| size(&loops[*a]).total_cmp(&size(&loops[*b])))?;
    loops.swap(0, outer);
    // Outside runs one way, holes the other.
    (size(&loops[0]) > 0.0 && loops[1..].iter().all(|l| size(l) < 0.0)).then_some(loops)
}

struct Lines {
    text: String,
    next: usize,
}

impl Lines {
    fn new(next: usize) -> Self {
        Self { text: String::new(), next }
    }
    fn add(&mut self, what: &str) -> usize {
        self.next += 1;
        let _ = writeln!(self.text, "#{}={what};", self.next);
        self.next
    }
}

/// A number as these files want it: always with a point.
fn number(v: f64) -> String {
    let t = format!("{v:.7}");
    let t = t.trim_end_matches('0');
    if t == "-0." { "0.".into() } else { t.into() }
}
fn triple(p: P) -> String {
    format!("({},{},{})", number(p[0]), number(p[1]), number(p[2]))
}
/// Long edges end where they should only with every digit.
fn direction(p: P) -> String {
    let [x, y, z] = p.map(|v| { let t = format!("{v:.15}"); let t = t.trim_end_matches('0'); if t == "-0." { "0.".to_string() } else { t.to_string() } });
    format!("({x},{y},{z})")
}
fn list(ids: &[usize]) -> String {
    format!("({})", ids.iter().map(|i| format!("#{i}")).collect::<Vec<_>>().join(","))
}

/// Text in a STEP file: quotes doubled, letters outside ASCII as \X2\.
fn quoted(text: &str) -> String {
    let mut out = String::from("'");
    for c in text.chars() {
        match c {
            '\'' => out += "''",
            '\\' => out += "\\\\",
            ' '..='~' => out.push(c),
            c if c.is_control() => {}
            c => {
                let mut units = [0; 2];
                out += "\\X2\\";
                for u in c.encode_utf16(&mut units) {
                    let _ = write!(out, "{u:04X}");
                }
                out += "\\X0\\";
            }
        }
    }
    out + "'"
}

/// The id IFC gives each thing. The same file gives the same ids, so a new
/// version replaces the old one in a BIM app.
fn guid(name: &str, n: usize) -> String {
    use std::hash::{Hash, Hasher};
    let half = |salt: u8| {
        // This hasher's keys are fixed.
        let mut h = std::collections::hash_map::DefaultHasher::new();
        (salt, name, n).hash(&mut h);
        h.finish() as u128
    };
    let mut v = half(1) << 64 | half(2);
    let mut out = [0u8; 22];
    for c in out.iter_mut().rev() {
        *c = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz_$"[(v & 63) as usize];
        v >>= 6;
    }
    String::from_utf8_lossy(&out).into()
}

/*──────────────── A DXF drawing as a Gerber outline ────────────────*/

/// A line, or an arc: its centre, and the angle it goes round (left is positive).
#[derive(Clone, Copy)]
struct Segment {
    from: [f64; 2],
    to: [f64; 2],
    arc: Option<([f64; 2], f64)>,
}

impl Segment {
    /// The arc's points at these shares of the way.
    fn at(&self, share: f64) -> [f64; 2] {
        let Some((c, sweep)) = self.arc else { return self.to };
        let (x, y) = (self.from[0] - c[0], self.from[1] - c[1]);
        let (sin, cos) = (sweep * share).sin_cos();
        [c[0] + x * cos - y * sin, c[1] + x * sin + y * cos]
    }

    fn mirrored(mut self) -> Self {
        self.from[0] = -self.from[0];
        self.to[0] = -self.to[0];
        self.arc = self.arc.map(|(c, sweep)| ([-c[0], c[1]], -sweep));
        self
    }
}

/// Writing in a drawing: it has no place in a board outline.
const NOT_SHAPES: &[&str] = &["TEXT", "MTEXT", "DIMENSION", "LEADER", "MULTILEADER", "POINT", "ATTDEF", "ATTRIB", "SEQEND", "VIEWPORT"];

fn gerber(text: &str) -> Result<(String, String)> {
    let mut lines = text.lines();
    let mut pairs = Vec::new();
    while let (Some(c), Some(v)) = (lines.next(), lines.next()) {
        let Ok(code) = c.trim().parse::<i32>() else { bail!("this doesn't look like a DXF text file") };
        pairs.push((code, v.trim()));
        if pairs.last() == Some(&(0, "EOF")) {
            break; // some programs leave blank lines after it
        }
    }
    let to_mm = match pairs.windows(2).find(|w| w[0] == (9, "$INSUNITS")).map(|w| w[1].1) {
        Some("1") => 25.4,
        Some("2") => 304.8,
        Some("5") => 10.0,
        Some("6") => 1000.0,
        None | Some("0") | Some("4") => 1.0,
        Some(_) => bail!("this drawing is in a unit Taricha doesn't know. Save it in millimetres or inches"),
    };
    let no_unit = to_mm == 1.0 && !pairs.windows(2).any(|w| w == [(9, "$INSUNITS"), (70, "4")]);
    let hidden = hidden_layers(&pairs);
    let start = pairs.windows(2).position(|w| w == [(0, "SECTION"), (2, "ENTITIES")]).ok_or_else(|| anyhow::anyhow!("there are no lines in this drawing"))?;
    let entities: Vec<&[(i32, &str)]> = {
        let rest = &pairs[start + 2..];
        let at: Vec<usize> = rest.iter().enumerate().filter(|(_, p)| p.0 == 0).map(|(i, _)| i).collect();
        let end = at.iter().position(|i| rest[*i].1 == "ENDSEC").ok_or_else(|| anyhow::anyhow!("this drawing is cut off"))?;
        (0..end).map(|n| &rest[at[n]..at.get(n + 1).copied().unwrap_or(rest.len())]).collect()
    };
    let mut segments: Vec<Segment> = Vec::new();
    let (mut left_out, mut unseen) = (0, 0);
    // An older polyline: its corners follow as entities of their own.
    let mut open: Option<(Vec<[f64; 3]>, bool, bool)> = None;
    for e in entities {
        let all = |code: i32| e.iter().filter(move |p| p.0 == code).filter_map(|p| p.1.parse::<f64>().ok());
        let one = |code: i32| all(code).next().ok_or_else(|| anyhow::anyhow!("a {} in the drawing is incomplete", e[0].1));
        let flag = || all(70).next().unwrap_or(0.0) as i64;
        let kind = e[0].1;
        let inside = matches!(kind, "VERTEX" | "SEQEND"); // of a polyline that was looked at already
        if !inside && all(67).any(|v| v == 1.0) {
            continue; // the sheet around the drawing
        }
        if !inside && (all(60).any(|v| v == 1.0) || e.iter().any(|p| p.0 == 8 && hidden.contains(&p.1.to_lowercase()))) {
            unseen += 1;
            continue;
        }
        // Which way it is seen from: from above, or below (mirrored in some CAD apps).
        let up = [210, 220, 230].map(|c| all(c).next());
        let mut from_below = !inside && kind != "LINE" && up[2].is_some_and(|z| z < 0.0);
        ensure!(kind == "LINE" || NOT_SHAPES.contains(&kind) || up[..2].iter().flatten().all(|v| v.abs() < 1e-6), "a {kind} in the drawing is tilted. A board outline needs a flat drawing");
        let before = segments.len();
        match kind {
            "LINE" => segments.push(Segment { from: [one(10)?, one(20)?], to: [one(11)?, one(21)?], arc: None }),
            "CIRCLE" | "ARC" => {
                let (x, y, r) = (one(10)?, one(20)?, one(40)?);
                let whole = kind == "CIRCLE";
                let at = |a: f64| [x + r * a.to_radians().cos(), y + r * a.to_radians().sin()];
                let (a, b) = if whole { (0.0, 360.0) } else { (one(50)?, one(51)?) };
                let sweep = (b - a).rem_euclid(360.0);
                segments.push(Segment { from: at(a), to: if whole { at(a) } else { at(b) }, arc: Some(([x, y], if sweep == 0.0 { 360.0 } else { sweep }.to_radians())) });
            }
            "LWPOLYLINE" => {
                let mut corners: Vec<[f64; 3]> = Vec::new();
                for (code, v) in e {
                    let v = || v.parse::<f64>().map_err(|_| anyhow::anyhow!("a polyline in the drawing is damaged"));
                    match code {
                        10 => corners.push([v()?, 0.0, 0.0]),
                        20 => if let Some(c) = corners.last_mut() { c[1] = v()? },
                        42 => if let Some(c) = corners.last_mut() { c[2] = v()? },
                        _ => {}
                    }
                }
                polyline(&corners, flag() & 1 == 1, &mut segments);
            }
            "POLYLINE" => {
                ensure!(flag() & (8 | 16 | 64) == 0, "this is a 3D drawing. A board outline needs a flat one");
                open = Some((Vec::new(), flag() & 1 == 1, from_below));
                from_below = false;
            }
            // Points that only steer a curve (16) aren't corners.
            "VERTEX" => if let Some((corners, ..)) = open.as_mut().filter(|_| flag() & 16 == 0) {
                corners.push([one(10)?, one(20)?, all(42).next().unwrap_or(0.0)]);
            },
            "SEQEND" => if let Some((corners, closed, below)) = open.take() {
                from_below = below;
                polyline(&corners, closed, &mut segments);
            },
            other if NOT_SHAPES.contains(&other) => left_out += 1,
            other => bail!("the drawing has a {other}, which Taricha can't turn into lines and arcs. Convert it to a polyline in your CAD app first"),
        }
        if from_below {
            for s in &mut segments[before..] {
                *s = s.mirrored();
            }
        }
    }
    ensure!(!segments.is_empty(), "there are no lines in this drawing");
    let mut out = String::from("%TF.GenerationSoftware,Taricha,Taricha,1*%\n%TF.FileFunction,Profile,NP*%\n%FSLAX46Y46*%\n%MOMM*%\n%ADD10C,0.100000*%\nG75*\nD10*\n");
    let mut at = None;
    let mut size = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
    let place = |v: f64| (v * to_mm * 1e6).round() as i64;
    let count = segments.len();
    for s in segments.iter().flat_map(|s| in_reach(s, to_mm)) {
        ensure!(out.len() < 200_000_000, "this drawing has too many curves to convert");
        // An arc sticks out past its ends where it passes a quarter.
        let quarters = s.arc.iter().flat_map(|(c, sweep)| {
            let start = (s.from[1] - c[1]).atan2(s.from[0] - c[0]);
            (-8..=8).map(move |q| (q as f64 * std::f64::consts::FRAC_PI_2 - start) / sweep).filter(|share| (0.0..1.0).contains(share))
        }).map(|share| s.at(share));
        for p in [s.from, s.to].into_iter().chain(quarters) {
            for i in 0..2 {
                ensure!((p[i] * to_mm).abs() < 9999.0, "this drawing is larger than a Gerber file can hold (10 m)");
                size[i] = size[i].min(p[i] * to_mm);
                size[i + 2] = size[i + 2].max(p[i] * to_mm);
            }
        }
        let (from, to) = (s.from.map(place), s.to.map(place));
        // Ends that round together mean a full circle to a reader.
        if from == to && s.arc.is_none_or(|(_, sweep)| sweep.abs() < 6.0) {
            continue;
        }
        if at != Some(from) {
            let _ = writeln!(out, "X{}Y{}D02*", from[0], from[1]);
        }
        match s.arc {
            None => { let _ = writeln!(out, "G01*\nX{}Y{}D01*", to[0], to[1]); }
            Some((c, sweep)) => {
                let c = c.map(place);
                let _ = writeln!(out, "{}*\nX{}Y{}I{}J{}D01*", if sweep > 0.0 { "G03" } else { "G02" }, to[0], to[1], c[0] - from[0], c[1] - from[1]);
            }
        }
        at = Some(to);
    }
    out += "M02*\n";
    let mut said = format!("A board outline of {count} lines and arcs, {:.1} × {:.1} mm.", size[2] - size[0], size[3] - size[1]);
    for (n, what) in [(left_out, "texts, dimensions or points"), (unseen, "hidden parts or layers")] {
        if n > 0 {
            let _ = write!(said, " Left out: {what} ({n}).");
        }
    }
    if no_unit {
        said += " The drawing names no unit: its numbers were taken as millimetres.";
    }
    Ok((out, said))
}

/// Layers that are switched off (a negative colour) or frozen.
fn hidden_layers(pairs: &[(i32, &str)]) -> HashSet<String> {
    let mut hidden = HashSet::new();
    let (mut layer, mut name) = (false, "");
    for &(code, v) in pairs.iter().take_while(|p| **p != (2, "ENTITIES")) {
        let n = v.parse::<i64>().unwrap_or(0);
        match code {
            0 => layer = v == "LAYER",
            2 if layer => name = v,
            62 if layer && n < 0 => { hidden.insert(name.to_lowercase()); }
            70 if layer && n & 1 == 1 => { hidden.insert(name.to_lowercase()); }
            _ => {}
        }
    }
    hidden
}

/// A nearly straight arc has its centre further away than a Gerber file can
/// say: short lines instead, at most a thousandth of a millimetre beside it.
fn in_reach(s: &Segment, to_mm: f64) -> Vec<Segment> {
    let Some((c, sweep)) = s.arc else { return vec![*s] };
    let radius = (s.from[0] - c[0]).hypot(s.from[1] - c[1]) * to_mm;
    if radius < 9000.0 {
        return vec![*s];
    }
    let n = (sweep.abs() * (radius / 0.008).sqrt()).ceil().clamp(1.0, 100_000.0) as usize;
    let mut from = s.from;
    (1..=n).map(|i| {
        let to = if i == n { s.to } else { s.at(i as f64 / n as f64) };
        Segment { from: std::mem::replace(&mut from, to), to, arc: None }
    }).collect()
}

/// Corners with the bulge of the piece after each: 0 is straight, 1 half a circle.
fn polyline(corners: &[[f64; 3]], closed: bool, out: &mut Vec<Segment>) {
    let n = corners.len();
    for i in 0..if closed { n } else { n.saturating_sub(1) } {
        let ([x, y, b], [u, v, _]) = (corners[i], corners[(i + 1) % n]);
        if (x, y) == (u, v) {
            continue;
        }
        let arc = (b != 0.0).then(|| {
            let k = (1.0 - b * b) / (4.0 * b);
            ([(x + u) / 2.0 - (v - y) * k, (y + v) / 2.0 + (u - x) * k], 4.0 * b.atan())
        });
        out.push(Segment { from: [x, y], to: [u, v], arc });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A box from `a` to `b` as twelve triangles, corners not shared, as in an STL.
    fn boxed(a: P, b: P) -> Mesh {
        let c = |i: usize| [if i & 1 == 0 { a[0] } else { b[0] }, if i & 2 == 0 { a[1] } else { b[1] }, if i & 4 == 0 { a[2] } else { b[2] }];
        let quads = [[0, 2, 3, 1], [4, 5, 7, 6], [0, 1, 5, 4], [2, 6, 7, 3], [0, 4, 6, 2], [1, 3, 7, 5]];
        let mut m = Mesh { vertices: vec![], faces: vec![] };
        for q in quads {
            for t in [[q[0], q[1], q[2]], [q[0], q[2], q[3]]] {
                m.faces.push(vec![m.vertices.len(), m.vertices.len() + 1, m.vertices.len() + 2]);
                m.vertices.extend(t.map(c));
            }
        }
        m
    }
    fn count(text: &str, what: &str) -> usize {
        text.matches(what).count()
    }

    #[test]
    fn a_box_becomes_a_solid_of_six_faces() {
        let s = Solid::of(&boxed([0.0; 3], [50.0, 20.0, 10.0])).unwrap();
        assert!(s.closed && s.points.len() == 8 && s.faces() == 6);
        let step = s.step("Ana's part ć");
        assert_eq!((count(&step, "=ADVANCED_FACE("), count(&step, "=EDGE_CURVE("), count(&step, "=MANIFOLD_SOLID_BREP(")), (6, 12, 1));
        assert!(step.contains("'Ana''s part \\X2\\0107\\X0\\'"));
        let ifc = s.ifc("part");
        assert_eq!((count(&ifc, "=IFCFACE("), count(&ifc, "=IFCFACETEDBREP(")), (6, 1));
        assert_eq!(count(&s.dxf(), "3DFACE"), 12);
        // Every line another one points at is there, once.
        for text in [&step, &ifc] {
            let ids: Vec<&str> = text.lines().filter_map(|l| l.strip_prefix('#')?.split_once('=').map(|x| x.0)).collect();
            let set: HashSet<&str> = ids.iter().copied().collect();
            assert_eq!(set.len(), ids.len());
            for used in text.split('#').skip(1) {
                let n = &used[..used.find(|c: char| !c.is_ascii_digit()).unwrap()];
                assert!(set.contains(n), "#{n}");
            }
        }
    }

    #[test]
    fn inside_out_open_hollow_and_two_parts() {
        let mut m = boxed([0.0; 3], [1.0; 3]);
        m.faces.iter_mut().for_each(|f| f.reverse());
        let s = Solid::of(&m).unwrap();
        assert!(s.closed && s.parts[0].iter().all(|f| dot(f.normal, sub(s.points[f.loops[0][0]], [0.5; 3])) > 0.0));
        let join = |a: Mesh, b: Mesh| {
            let n = a.vertices.len();
            Mesh { vertices: [a.vertices, b.vertices].concat(), faces: a.faces.into_iter().chain(b.faces.into_iter().map(|f| f.iter().map(|i| i + n).collect())).collect() }
        };
        let two = Solid::of(&join(boxed([0.0; 3], [1.0; 3]), boxed([5.0; 3], [6.0; 3]))).unwrap();
        assert!(two.closed && two.parts.len() == 2);
        // A hollow faces the other way: not written as a second solid.
        let hollow = Solid::of(&join(boxed([0.0; 3], [9.0; 3]), { let mut m = boxed([2.0; 3], [3.0; 3]); m.faces.iter_mut().for_each(|f| f.reverse()); m })).unwrap();
        assert!(!hollow.closed && hollow.step("x").contains("OPEN_SHELL"));
        let mut open = boxed([0.0; 3], [1.0; 3]);
        open.faces.pop();
        assert!(!Solid::of(&open).unwrap().closed);
        assert!(Solid::of(&boxed([4.5e6, 0.0, 0.0], [4.5e6 + 10.0, 10.0, 3.0])).is_err());
        assert!(Solid::of(&Mesh { vertices: vec![[0.0; 3]; 3], faces: vec![vec![0, 1, 2]] }).is_err());
    }

    #[test]
    fn a_face_with_a_hole_keeps_it() {
        // A flat ring: a square of 4 with a square hole of 2.
        let p = |x: f64, y: f64| [x, y, 0.0];
        let o = [p(0.0, 0.0), p(4.0, 0.0), p(4.0, 4.0), p(0.0, 4.0)];
        let i = [p(1.0, 1.0), p(3.0, 1.0), p(3.0, 3.0), p(1.0, 3.0)];
        let faces = (0..4).flat_map(|n| { let m = (n + 1) % 4; [vec![n, m, 4 + m], vec![n, 4 + m, 4 + n]] }).collect();
        let s = Solid::of(&Mesh { vertices: [o, i].concat(), faces }).unwrap();
        assert_eq!((s.faces(), s.parts[0][0].loops.len(), s.parts[0][0].loops[1].len()), (1, 2, 4));
        assert!(s.parts[0][0].loops[0].contains(&0));
    }

    fn drawing(units: &str, entities: &str) -> String {
        format!("0\nSECTION\n2\nHEADER\n9\n$INSUNITS\n70\n{units}\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n{entities}0\nENDSEC\n0\nEOF\n")
    }

    #[test]
    fn a_drawing_becomes_an_outline() {
        // One inch square with a rounded side, a hole and a text.
        let (g, said) = gerber(&drawing("1", "0\nLWPOLYLINE\n90\n4\n70\n1\n10\n0\n20\n0\n10\n1\n20\n0\n42\n1\n10\n1\n20\n1\n10\n0\n20\n1\n0\nCIRCLE\n10\n0.5\n20\n0.5\n40\n0.1\n0\nTEXT\n1\nhi\n")).unwrap();
        assert!(g.contains("X0Y0D02*\nG01*\nX25400000Y0D01*\nG03*\nX25400000Y25400000I0J12700000D01*\nG01*\nX0Y25400000D01*\nG01*\nX0Y0D01*\n"), "{g}");
        assert!(g.contains("X15240000Y12700000D02*\nG03*\nX15240000Y12700000I-2540000J0D01*") && g.ends_with("M02*\n"), "{g}");
        assert!(said.starts_with("A board outline of 5 lines and arcs") && said.contains("points (1)") && said.contains(" 38.1 × 25.4 mm"), "{said}");
        // Mirrored arc: seen from below, x turns around.
        let (g, _) = gerber(&drawing("4", "0\nARC\n10\n-5\n20\n0\n40\n1\n50\n0\n51\n90\n230\n-1\n")).unwrap();
        assert!(g.contains("X4000000Y0D02*\nG02*\nX5000000Y1000000I1000000J0D01*"), "{g}");
        // An older polyline.
        let (g, _) = gerber(&drawing("0", "0\nPOLYLINE\n70\n0\n0\nVERTEX\n10\n1\n20\n2\n0\nVERTEX\n10\n3\n20\n2\n0\nSEQEND\n")).unwrap();
        assert!(g.contains("X1000000Y2000000D02*\nG01*\nX3000000Y2000000D01*\nM02*"), "{g}");
        // The same seen from below, with the sheet, a frozen layer and a hidden line left out.
        let text = drawing("0", "0\nPOLYLINE\n70\n0\n230\n-1\n0\nVERTEX\n10\n-5\n20\n0\n0\nVERTEX\n10\n-1\n20\n0\n0\nSEQEND\n0\nLINE\n67\n1\n10\n0\n20\n0\n11\n297\n21\n0\n0\nLINE\n8\nhelp\n10\n0\n20\n0\n11\n99\n21\n0\n0\nLINE\n60\n1\n10\n0\n20\n0\n11\n88\n21\n0\n");
        let (g, said) = gerber(&format!("0\nLAYER\n2\nHELP\n70\n1\n62\n7\n{text}")).unwrap();
        assert!(g.contains("X5000000Y0D02*\nG01*\nX1000000Y0D01*\nM02*"), "{g}");
        assert!(said.contains("of 1 lines") && said.contains("layers (2)") && said.contains("no unit"), "{said}");
        // A nearly straight arc goes in short lines, a round board has its size, a speck of an arc is no circle.
        let (g, _) = gerber(&drawing("4", "0\nLWPOLYLINE\n70\n0\n10\n0\n20\n0\n42\n0.001\n10\n100\n20\n0\n")).unwrap();
        assert!(!g.contains("G03") && g.contains("Y-50") && g.ends_with("X100000000Y0D01*\nM02*\n"), "{g}");
        let (_, said) = gerber(&drawing("4", "0\nLWPOLYLINE\n70\n1\n10\n0\n20\n0\n42\n1\n10\n50\n20\n0\n42\n1\n")).unwrap();
        assert!(said.contains(" 50.0 × 50.0 mm"), "{said}");
        let (g, _) = gerber(&drawing("4", "0\nLINE\n10\n0\n20\n0\n11\n1\n21\n0\n0\nARC\n10\n0\n20\n0\n40\n5\n50\n90\n51\n90.000001\n")).unwrap();
        assert!(!g.contains("G03"), "{g}");
        assert!(gerber("0\nSECTION\n2\nENTITIES\n0\nLINE\n10\n0\n20\n0\n11\n1\n21\n0\n").unwrap_err().to_string().contains("cut off"));
        for (bad, why) in [("0\nCIRCLE\n10\n0\n20\n0\n40\n1\n210\n1\n230\n0\n", "tilted"), ("0\nSPLINE\n", "SPLINE"), ("0\nTEXT\n", "no lines"), ("0\nLINE\n10\n1\n", "incomplete"), ("0\nLINE\n10\n0\n20\n0\n11\n99999\n21\n0\n", "larger")] {
            let e = gerber(&drawing("4", bad)).unwrap_err().to_string();
            assert!(e.contains(why), "{e}");
        }
    }
}
