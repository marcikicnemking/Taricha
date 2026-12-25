//! What changed between two versions of an app's file: its parts by name,
//! facts such as sizes and counts, and the pictures the apps keep in them.
//! Only reads.

use base64::Engine;
use serde::Serialize;

/// Bigger files show their sizes only.
pub const MOST: u64 = 300 * 1024 * 1024;

#[derive(Debug, Serialize, PartialEq)]
pub struct Part {
    pub name: String,
    /// "added", "removed" or "changed".
    pub how: &'static str,
    /// In words, empty when there are none for it.
    pub was: String,
    pub now: String,
}

#[derive(Debug, Default, Serialize)]
pub struct Comparison {
    pub kind: String,
    /// Label, before, now.
    pub facts: Vec<(String, Option<String>, Option<String>)>,
    pub parts: Vec<Part>,
    /// Parts that are the same in both.
    pub same: usize,
    /// As data: addresses. The one before is left out when it is the same.
    pub old_picture: Option<String>,
    pub new_picture: Option<String>,
    pub old_size: Option<u64>,
    pub new_size: Option<u64>,
}

/// `None` for a side means the file isn't there in that version.
pub fn compare(name: &str, old: Option<Vec<u8>>, new: Option<Vec<u8>>) -> Comparison {
    let size = |b: &Option<Vec<u8>>| b.as_ref().map(|b| b.len() as u64);
    let mut out = Comparison { old_size: size(&old), new_size: size(&new), ..Default::default() };
    let read = |b: Option<Vec<u8>>| b.filter(|b| b.len() as u64 <= MOST).map(|b| formats::look::look(name, &b));
    let (a, b) = std::thread::scope(|s| {
        let a = s.spawn(|| read(old));
        let b = read(new);
        // A reader that stops on a strange file leaves the sizes.
        (a.join().unwrap_or_default().unwrap_or_default(), b.unwrap_or_default())
    });
    out.kind = if b.kind.is_empty() { a.kind.clone() } else { b.kind.clone() };
    let find = |all: &[(String, String)], k: &str| all.iter().find(|f| f.0 == k).map(|f| f.1.clone());
    for (label, now) in &b.facts {
        out.facts.push((label.clone(), find(&a.facts, label), Some(now.clone())));
    }
    for (label, was) in a.facts.iter().filter(|f| find(&b.facts, &f.0).is_none()) {
        out.facts.push((label.clone(), Some(was.clone()), None));
    }
    // After the # is a code for the rest of the part, not for reading.
    let words = |s: &str| s.split('#').next().unwrap_or("").trim_end_matches(", ").to_string();
    for (name, now) in &b.parts {
        match a.parts.get(name) {
            Some(was) if was == now => out.same += 1,
            Some(was) => out.parts.push(Part { name: name.clone(), how: "changed", was: words(was), now: words(now) }),
            None => out.parts.push(Part { name: name.clone(), how: "added", was: String::new(), now: words(now) }),
        }
    }
    for (name, was) in a.parts.iter().filter(|p| !b.parts.contains_key(p.0)) {
        out.parts.push(Part { name: name.clone(), how: "removed", was: words(was), now: String::new() });
    }
    let data = |p: &(&str, Vec<u8>)| format!("data:{};base64,{}", p.0, base64::engine::general_purpose::STANDARD.encode(&p.1));
    if a.picture != b.picture {
        out.old_picture = a.picture.as_ref().map(data);
    }
    out.new_picture = b.picture.as_ref().map(data);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn says_what_changed_in_a_file() {
        let qgis = |s: &str| Some(s.as_bytes().to_vec());
        let c = compare("map.qgs", qgis(r#"<layer-tree-layer name="Roads" checked="Qt::Checked" source="a"><layer-tree-layer name="Rivers" source="b"><layer-tree-layer name="Towns" source="c">"#),
            qgis(r#"<layer-tree-layer name="Roads" checked="Qt::Unchecked" source="a"><layer-tree-layer name="Towns" source="c"><layer-tree-layer name="Lakes" source="d">"#));
        let part = |name: &str, how, was: &str, now: &str| Part { name: name.into(), how, was: was.into(), now: now.into() };
        assert_eq!(c.parts, [part("Lakes", "added", "", ""), part("Roads", "changed", "", "hidden"), part("Rivers", "removed", "", "")]);
        assert_eq!((c.same, c.facts.len(), c.kind.as_str()), (1, 1, "QGIS project"));
        let new = compare("a.svg", None, qgis("<svg width=\"1\"/>"));
        assert!(new.old_size.is_none() && new.new_picture.unwrap().starts_with("data:image/svg+xml;base64,"));
        assert_eq!(compare("a.bin", qgis("x"), None).old_size, Some(1));
    }
}
