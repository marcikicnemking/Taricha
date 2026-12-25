//! packs: skill-pack schema, loader, validator.
//! Packs are data files only: nothing in them runs.

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Pack {
    pub id: String,
    pub name: String,
    pub version: String,
    pub discipline: String,
    /// What it works out, in one line.
    #[serde(default)]
    pub about: String,
    /// Told to the AI while the pack is on.
    #[serde(default)]
    pub guide: String,
    /// Lines for the formula sheet. `{name}` becomes the material chosen there.
    #[serde(default)]
    pub formulas: String,
    pub fields: Vec<Field>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Field {
    pub name: String,
    /// What the form calls it; the name when empty.
    #[serde(default)]
    pub label: String,
    /// "number", "material" or "text".
    pub r#type: String,
    pub default: Option<String>,
    #[serde(default)]
    pub unit: String,
}

macro_rules! built_in {
    ($($id:literal)*) => { &[$(include_str!(concat!("../../../packs/", $id, "/pack.toml"))),*] };
}
const BUILT_IN: &[&str] = built_in!("3d-animation" "architecture" "chemical" "civil" "electrical" "energy" "fashion-textile" "game-design"
    "industrial" "mechanical" "print" "software" "sound" "structural" "systems" "ui-ux" "video");

/// Taricha's own packs, and the user's from `own` after them.
pub fn all(own: &Path) -> Result<Vec<Pack>> {
    let mut packs = BUILT_IN.iter().map(|t| Ok(toml::from_str(t)?)).collect::<Result<Vec<Pack>>>()?;
    for pack in discover(own) {
        if packs.iter().all(|p| p.id != pack.id) {
            packs.push(pack);
        }
    }
    Ok(packs)
}

/// The sheet lines of a pack: its settings, then its formulas. `values` is
/// what the user filled in; the rest keeps its default.
pub fn lines(pack: &Pack, values: &HashMap<String, String>) -> String {
    let value = |f: &Field| {
        let mine = values.get(&f.name).and_then(|v| v.lines().next()).map(str::trim).filter(|v| !v.is_empty());
        mine.or(f.default.as_deref()).unwrap_or_default().to_string()
    };
    let mut out = String::new();
    let mut formulas = pack.formulas.trim().to_string();
    for f in &pack.fields {
        let v = value(f);
        match f.r#type.as_str() {
            "number" => {
                // 2,5 is a number too; "8 ft" has its own unit.
                let n = v.replace(',', ".");
                let shown = if n.parse::<f64>().is_ok() { format!("{n} {}", f.unit) } else { v };
                out += &format!("{} = {}\n", f.name, shown.trim());
            }
            "material" => formulas = formulas.replace(&format!("{{{}}}", f.name), &v),
            _ => {}
        }
    }
    out + &formulas + "\n"
}

/// A pack is a page of text. Someone else may have written it.
const MAX_BYTES: u64 = 64 * 1024;
const MAX_FIELDS: usize = 50;

/// Load a pack from a TOML file.
pub fn load(path: &Path) -> Result<Pack> {
    let size = std::fs::metadata(path).with_context(|| format!("failed to read pack {:?}", path))?.len();
    anyhow::ensure!(size <= MAX_BYTES, "over 64 KB");
    let text = std::fs::read_to_string(path)
        .with_context(|| format!("failed to read pack {:?}", path))?;
    let pack: Pack = toml::from_str(&text)
        .with_context(|| format!("failed to parse pack {:?}", path))?;
    Ok(pack)
}

/// Validate a pack has required fields.
pub fn validate(pack: &Pack) -> Result<()> {
    if pack.id.is_empty() {
        anyhow::bail!("pack missing id");
    }
    if pack.name.is_empty() {
        anyhow::bail!("pack missing name");
    }
    let plain = |s: &str, more: char| !s.is_empty() && s.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == more);
    anyhow::ensure!(plain(&pack.id, '-'), "the id takes small letters, digits and -");
    anyhow::ensure!(pack.fields.len() <= MAX_FIELDS, "over {MAX_FIELDS} fields");
    for f in &pack.fields {
        anyhow::ensure!(plain(&f.name, '_'), "{}: a field's name takes small letters, digits and _", f.name);
        anyhow::ensure!(["number", "material", "text"].contains(&f.r#type.as_str()), "{}: the type is number, material or text", f.name);
    }
    Ok(())
}

/// Every valid `<name>/pack.toml` in `packs_dir`. A broken one is reported and
/// left out, so it can't take the others with it. No folder, no packs.
pub fn discover(packs_dir: &Path) -> Vec<Pack> {
    let mut packs = Vec::new();
    for entry in std::fs::read_dir(packs_dir).into_iter().flatten().flatten() {
        let path = entry.path().join("pack.toml");
        if !path.is_file() {
            continue;
        }
        match load(&path).and_then(|pack| validate(&pack).map(|()| pack)) {
            Ok(pack) => packs.push(pack),
            Err(e) => eprintln!("skill pack left out: {}: {e:#}", path.display()),
        }
    }
    packs.sort_by(|a, b| a.id.cmp(&b.id));
    packs
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn repo_packs_dir() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packs")
    }

    #[test]
    fn validate_rejects_empty_id() {
        let pack = Pack { id: String::new(), name: "x".into(), version: "0.1".into(), discipline: "d".into(), about: String::new(), guide: String::new(), formulas: String::new(), fields: vec![] };
        assert!(validate(&pack).is_err());
    }

    /// Endless nesting must be an error, not the end of the app.
    #[test]
    fn a_hostile_pack_is_only_left_out() {
        let dir = std::env::temp_dir().join(format!("taricha-pack-trap-{}", std::process::id()));
        for (i, text) in ["a=".to_string() + &"[".repeat(60_000), "a=".to_string() + &"{a=".repeat(20_000), "a.".repeat(30_000) + "a=1", "[".to_string() + &"a.".repeat(30_000) + "a]", "\u{0}\u{feff}[[fields]]".repeat(3000)].iter().enumerate() {
            let one = dir.join(i.to_string());
            std::fs::create_dir_all(&one).unwrap();
            std::fs::write(one.join("pack.toml"), text).unwrap();
        }
        assert!(discover(&dir).is_empty());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn validate_rejects_empty_name() {
        let pack = Pack { id: "x".into(), name: String::new(), version: "0.1".into(), discipline: "d".into(), about: String::new(), guide: String::new(), formulas: String::new(), fields: vec![] };
        assert!(validate(&pack).is_err());
    }

    #[test]
    fn a_broken_pack_doesnt_take_the_others_with_it() {
        let dir = std::env::temp_dir().join(format!("taricha-packs-{}", std::process::id()));
        for (name, text) in [("good", "id='a'\nname='A'\nversion='1'\ndiscipline='a'\nfields=[]"), ("bad", "id = "), ("odd", "id='../b'\nname='B'\nversion='1'\ndiscipline='b'\nfields=[]")] {
            std::fs::create_dir_all(dir.join(name)).unwrap();
            std::fs::write(dir.join(name).join("pack.toml"), text).unwrap();
        }
        let packs = discover(&dir);
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(packs.iter().map(|p| p.id.as_str()).collect::<Vec<_>>(), ["a"]);
    }

    #[test]
    fn load_and_validate_template_pack() {
        let path = repo_packs_dir().join("_template").join("pack.toml");
        let pack = load(&path).expect("template pack should load");
        validate(&pack).expect("template pack should validate");
        assert!(!pack.id.is_empty() && !pack.name.is_empty());
    }

    #[test]
    fn discover_finds_example_pack() {
        let packs = discover(&repo_packs_dir());
        assert!(
            packs.iter().any(|p| p.id == "3d-animation"),
            "expected 3d-animation pack, got {:?}",
            packs
        );
    }

    #[test]
    fn every_pack_is_built_in() {
        let mut found: Vec<_> = discover(&repo_packs_dir()).into_iter().map(|p| p.id).filter(|id| id != "my-pack").collect();
        let mut all: Vec<_> = all(Path::new("no/such/dir")).unwrap().into_iter().map(|p| p.id).collect();
        found.sort();
        all.sort();
        assert_eq!(found, all);
    }

    #[test]
    fn lines_take_what_the_user_filled_in() {
        let pack = load(&repo_packs_dir().join("_template/pack.toml")).unwrap();
        assert_eq!(lines(&pack, &HashMap::new()), "part_volume = 10 cm^3\npart_weight = part_volume * steel.density in g\n");
        let mine = HashMap::from([("part_volume".into(), "2,5".to_string()), ("part_material".into(), "oak\nx = 1".into())]);
        assert_eq!(lines(&pack, &mine), "part_volume = 2.5 cm^3\npart_weight = part_volume * oak.density in g\n");
        let mine = HashMap::from([("part_volume".into(), "3 L".to_string())]);
        assert!(lines(&pack, &mine).starts_with("part_volume = 3 L\n"));
    }

    #[test]
    fn discover_missing_dir_is_empty() {
        let packs = discover(Path::new("no/such/packs/dir"));
        assert!(packs.is_empty());
    }
}
