//! formats: what is in an engineering file, and moving meshes between them.
//!
//! `inspect` summarises a file (units, layers, parts, counts) for about 17
//! kinds. `look` lists the parts of an app's own file. `read` and `save` move meshes as STL or JSON, and `write` makes
//! STEP, IFC, DXF and Gerber files.

pub mod inspect;
pub mod look;
pub mod write;

use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::path::Path;

/// A parsed mesh: vertices and faces, format-agnostic.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Mesh {
    pub vertices: Vec<[f64; 3]>,
    pub faces: Vec<Vec<usize>>,
}

/// Read a mesh; the ending says which format.
pub fn read(path: &Path) -> Result<Mesh> {
    match inspect::ext(path).as_str() {
        "stl" => parse_stl(&std::fs::read(path)?),
        "json" => Ok(serde_json::from_slice(&std::fs::read(path)?)?),
        other => anyhow::bail!("can't read a mesh from a .{other} file"),
    }
}

/// Write a mesh; the ending says which format.
pub fn save(path: &Path, mesh: &Mesh) -> Result<()> {
    match inspect::ext(path).as_str() {
        "stl" => write_stl(path, mesh),
        "json" => Ok(std::fs::write(path, serde_json::to_vec_pretty(mesh)?)?),
        other => anyhow::bail!("can't write a mesh to a .{other} file"),
    }
}

// ---------- STL ----------
/// Binary or ASCII STL. Corners are not merged: three vertices per triangle.
pub(crate) fn parse_stl(b: &[u8]) -> Result<Mesh> {
    let mut vertices: Vec<[f64; 3]> = Vec::new();
    // Binary: 80-byte header, a count, then 50 bytes per triangle. Some binary
    // files also start with "solid", so the length decides.
    let count = b.get(80..84).map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]]) as usize);
    if count.is_some_and(|n| b.len() as u64 == 84 + 50 * n as u64) {
        for tri in b[84..].as_chunks::<50>().0 {
            for corner in tri[12..48].as_chunks::<12>().0 {
                let at = |i: usize| f32::from_le_bytes([corner[i], corner[i + 1], corner[i + 2], corner[i + 3]]) as f64;
                vertices.push([at(0), at(4), at(8)]);
            }
        }
    } else {
        let text = String::from_utf8_lossy(b);
        anyhow::ensure!(text.trim_start().starts_with("solid"), "This doesn't look like an STL file, or it is cut off");
        for line in text.lines() {
            let mut w = line.split_whitespace();
            if w.next() == Some("vertex") {
                let c: Vec<f64> = w.filter_map(|x| x.parse().ok()).collect();
                let [x, y, z] = c[..] else { anyhow::bail!("bad vertex line in the STL file") };
                vertices.push([x, y, z]);
            }
        }
        anyhow::ensure!(vertices.len().is_multiple_of(3), "The STL file is cut off");
    }
    let faces = (0..vertices.len() / 3).map(|i| vec![3 * i, 3 * i + 1, 3 * i + 2]).collect();
    Ok(Mesh { vertices, faces })
}

/// Binary STL. Faces with more than three corners are split into a fan.
fn write_stl(path: &Path, mesh: &Mesh) -> Result<()> {
    let mut tris = Vec::new();
    for f in &mesh.faces {
        for i in 1..f.len().saturating_sub(1) {
            let corner = |k: usize| mesh.vertices.get(f[k]).copied().ok_or_else(|| anyhow::anyhow!("a face points at a missing vertex"));
            tris.push([corner(0)?, corner(i)?, corner(i + 1)?]);
        }
    }
    let mut out = vec![0u8; 80];
    out.extend((tris.len() as u32).to_le_bytes());
    for t in tris {
        out.extend([0u8; 12]); // zero normal: readers work it out from the corners
        for v in t.iter().flatten() {
            out.extend((*v as f32).to_le_bytes());
        }
        out.extend([0u8; 2]);
    }
    Ok(std::fs::write(path, out)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_round_trip() {
        let mesh = Mesh {
            vertices: vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
            faces: vec![vec![0, 1, 2]],
        };
        let path = std::env::temp_dir().join("formats_test.json");
        save(&path, &mesh).unwrap();
        let back = read(&path).unwrap();
        assert_eq!(mesh.vertices, back.vertices);
        assert_eq!(mesh.faces, back.faces);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn stl_round_trip() {
        let mesh = Mesh { vertices: vec![[0.0, 0.0, 0.0], [2.0, 0.0, 0.0], [2.0, 3.0, 0.0], [0.0, 3.0, 0.0]], faces: vec![vec![0, 1, 2, 3]] };
        let path = std::env::temp_dir().join("formats_test.stl");
        save(&path, &mesh).unwrap();
        let back = read(&path).unwrap();
        assert_eq!(back.faces.len(), 2);
        assert_eq!(back.vertices[2], [2.0, 3.0, 0.0]);
        let ascii = b"solid x\nfacet normal 0 0 1\nouter loop\nvertex 0 0 0\nvertex 1 0 0\nvertex 0 1 0\nendloop\nendfacet\nendsolid x";
        assert_eq!(parse_stl(ascii).unwrap().faces.len(), 1);
    }

    #[test]
    fn unsupported_format_errors() {
        let res = read(Path::new("file.xyz"));
        assert!(res.is_err());
    }

    #[test]
    fn case_insensitive_extension() {
        let mesh = Mesh {
            vertices: vec![[0.0, 0.0, 0.0]],
            faces: vec![vec![]],
        };
        // A name of its own: to a Mac, x.json and x.JSON are one file.
        let path = std::env::temp_dir().join("formats_test_capitals.JSON");
        save(&path, &mesh).unwrap();
        let back = read(&path).unwrap();
        assert_eq!(mesh.vertices, back.vertices);
        let _ = std::fs::remove_file(&path);
    }
}
