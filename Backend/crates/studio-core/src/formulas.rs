//! The formula sheet and the apps: send it to one that works it out itself,
//! read back what the user changed there, test it in another program, measure
//! the picked part, give it a material.
//!
//! Everything here follows a click of the user in the Formulas tab. No AI or
//! bridge message reaches it.

use crate::connect::{lock, own_path, Made};
use crate::{files, tool_name};
use anyhow::{anyhow, ensure, Context, Result};
use bridge_hub::HubHandle;
use glue::formula::{self, Lang};
pub use packs::Pack;
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::Mutex;
use std::time::Duration;

const CALL_LIMIT: Duration = Duration::from_secs(20);
const MAX_TEXT: u64 = 2 * 1024 * 1024;

/// Apps with a live link that take formulas, and how they read them.
const LIVE: &[(&str, Lang)] = &[("blender", Lang::Driver), ("freecad", Lang::FreeCad), ("qgis", Lang::Table)];

fn own(e: String) -> anyhow::Error {
    anyhow!(e)
}

/// How the page can offer a tool.
#[derive(Debug, Serialize)]
pub struct Use {
    pub id: &'static str,
    /// Gets the formulas while it is open.
    pub live: bool,
    /// The program Taricha can run them in: the tool itself, or Python for
    /// its libraries, which aren't needed for that.
    pub test: Option<&'static str>,
    /// What the file for it holds: "formulas", "results" or "table".
    pub file: &'static str,
}

pub fn uses() -> Vec<Use> {
    crate::KNOWN_TOOLS
        .iter()
        .map(|(id, _)| {
            let (lang, ending, can) = formula::target(id);
            let file = match lang {
                Lang::Table => "table",
                Lang::SolidWorks | Lang::Fusion | Lang::Lisp | Lang::Foam | Lang::CalculiX => "results",
                _ => "formulas",
            };
            Use { id, live: LIVE.iter().any(|(t, _)| t == id), test: can.then_some(if ending == "py" { "python" } else { id }), file }
        })
        .collect()
}

fn folder() -> Result<PathBuf> {
    let d = PathBuf::from(crate::home_dir().context("no home folder")?).join(".taricha");
    std::fs::create_dir_all(&d)?;
    Ok(d)
}

/// The skill packs: Taricha's own, and the user's from the packs folder.
pub fn packs() -> Result<Vec<Pack>> {
    packs::all(&folder()?.join("packs"))
}

pub fn pack_lines(id: &str, values: &HashMap<String, String>) -> Result<String> {
    let all = packs()?;
    Ok(packs::lines(all.iter().find(|p| p.id == id).context("this skill pack isn't there any more")?, values))
}

/// The sheet as it was left.
pub fn load() -> Result<String> {
    Ok(std::fs::read_to_string(folder()?.join("formulas.txt")).unwrap_or_default())
}

pub fn keep(text: &str) -> Result<()> {
    crate::write_private(&folder()?.join("formulas.txt"), text.as_bytes())
}

/// The formulas in a script the user picked.
pub fn take(path: &str) -> Result<String> {
    let path = PathBuf::from(own_path(path));
    let size = std::fs::metadata(&path).with_context(|| format!("{} isn't there", path.display()))?.len();
    ensure!(size <= MAX_TEXT, "this file is over 2 MB");
    let text = String::from_utf8_lossy(&std::fs::read(&path)?).trim_start_matches('\u{feff}').to_string();
    let ending = path.extension().unwrap_or_default().to_string_lossy().to_lowercase();
    if ending == "txt" {
        return Ok(text);
    }
    ensure!(["py", "m", "sce", "sci", "scad", "gd"].contains(&ending.as_str()), "Taricha takes formulas from .py, .m, .sce, .sci, .scad, .gd and .txt files");
    let found = formula::from_code(&text, &ending);
    ensure!(!found.is_empty(), "No formulas found. Taricha takes lines such as reach = arm * cos(angle) that need nothing else from the script");
    Ok(found)
}

/// Files made for an app, so the next one may replace its own.
static WROTE: Mutex<Option<HashMap<PathBuf, Made>>> = Mutex::new(None);

/// Write the sheet as a file for `tool` in the folder the user works in.
pub fn write(tool: &str, text: &str, t: f64, folder: &str) -> Result<PathBuf> {
    ensure!(uses().iter().any(|u| u.id == tool), "Taricha doesn't know {tool}");
    let (lang, ending, _) = formula::target(tool);
    let out = formula::write(text, t, lang).map_err(own)?;
    let folder = PathBuf::from(own_path(folder));
    ensure!(folder.is_dir(), "Open a folder in the Explorer first");
    let first = folder.join(format!("formulas-{tool}.{ending}"));
    let mut wrote = lock(&WROTE);
    let wrote = wrote.get_or_insert_with(HashMap::new);
    let path = wrote.get(&first).and_then(Made::untouched).unwrap_or_else(|| files::free_name(&first, ending, &[]));
    std::fs::write(&path, out).with_context(|| format!("couldn't write {}", path.display()))?;
    if let Some(made) = Made::of(&path) {
        wrote.insert(first, made);
    }
    Ok(path)
}

/// One result, here and in the other app.
#[derive(Debug, Serialize)]
pub struct Tested {
    pub name: String,
    pub there: Option<f64>,
    pub same: bool,
}

fn compare(text: &str, t: f64, got: &HashMap<String, f64>) -> Vec<Tested> {
    formula::work(text, t)
        .into_iter()
        .map(|r| {
            let there = got.get(&r.name).copied();
            Tested {
                // An app that draws counts in fewer digits, which shows when a swing passes zero.
                same: there.is_some_and(|v| formula::agrees(r.si, v) || (r.moves && (r.si - v).abs() < 1e-6)),
                there,
                name: r.name,
            }
        })
        .collect()
}

/// Blocking: run the sheet in a program on this computer and compare.
pub fn test(tool: &str, text: &str, t: f64, stop: &AtomicBool) -> Result<Vec<Tested>> {
    let (lang, ending, can) = formula::target(tool);
    ensure!(can, "Taricha can't run formulas in {}", tool_name(tool));
    let code = formula::write(text, t, lang).map_err(own)?;
    let folder = folder()?.join("test");
    std::fs::create_dir_all(&folder)?;
    let path = folder.join(format!("formulas.{ending}"));
    crate::write_private(&path, code.as_bytes())?;
    let runs_in = if ending == "py" { "python" } else { tool };
    let (id, _) = files::runs_for(&path).find(|(id, _)| files::run_tool(*id) == runs_in).context("no program for this")?;
    let made = path.with_extension("stl"); // OpenSCAD draws one: it isn't wanted
    let _ = std::fs::remove_file(&made);
    let r = files::run(id, &path, stop)?;
    let _ = std::fs::remove_file(&made);
    let got = formula::printed(&format!("{}\n{}", r.stdout, r.stderr));
    if got.is_empty() {
        let said = [r.stderr.trim(), r.stdout.trim()].into_iter().find(|s| !s.is_empty()).unwrap_or("it printed nothing").to_string();
        let end: String = said.lines().rev().take(3).collect::<Vec<_>>().into_iter().rev().collect::<Vec<_>>().join(" ");
        return Err(anyhow!("{} {}: {end}", tool_name(runs_in), r.outcome));
    }
    Ok(compare(text, t, &got))
}

fn lang_of(tool: &str) -> Result<Lang> {
    LIVE.iter().find(|(t, _)| *t == tool).map(|(_, l)| *l).with_context(|| format!("{} can't take formulas while it is open. Save a file for it instead", tool_name(tool)))
}

async fn call(hub: &HubHandle, tool: &str, command: &str, payload: Value) -> Result<Value> {
    ensure!(hub.live(tool).is_some(), "Open {} from Taricha first", tool_name(tool));
    hub.call(tool, command, payload, CALL_LIMIT).await.map_err(|e| anyhow!(crate::connect::old_addon(tool, &e)))
}

/// What the user needs to use the formulas in the app.
#[derive(Debug, Serialize)]
pub struct Sent {
    /// What carries them there: Blender's empty or FreeCAD's spreadsheet.
    pub place: String,
    /// Name in the sheet, and the one it has there.
    pub names: Vec<(String, String)>,
}

/// Put the sheet into an open app, which then works it out by itself.
pub async fn send(hub: &HubHandle, tool: &str, text: &str, t: f64) -> Result<Sent> {
    let rows = formula::live(text, t, lang_of(tool)?).map_err(own)?;
    let got = call(hub, tool, "model_formulas_in", json!({ "rows": rows })).await?;
    // An add-on from before says no place.
    let place = got["where"].as_str().unwrap_or("Formulas").to_string();
    Ok(Sent { place, names: rows.into_iter().map(|r| (r.name, r.alias)).collect() })
}

/// A box that follows the formulas of the example, which were sent before.
pub async fn example(hub: &HubHandle, tool: &str) -> Result<()> {
    ensure!(["blender", "freecad"].contains(&tool), "{} has no part to show the example on", tool_name(tool));
    call(hub, tool, "model_example", json!({})).await.map(|_| ())
}

/// The formulas and numbers the user made in an open app.
#[derive(Debug, Serialize)]
pub struct Own {
    pub text: String,
    /// How many formulas came as their number, because only the app knows them.
    pub plain: usize,
}

pub async fn own_of(hub: &HubHandle, tool: &str) -> Result<Own> {
    lang_of(tool)?;
    let got = call(hub, tool, "model_formulas_own", json!({})).await?;
    let rows: Vec<formula::Own> = serde_json::from_value(got["rows"].clone()).context("the add-on sent something Taricha doesn't know")?;
    let (text, plain) = formula::from_app(&rows, got["t"].as_f64().unwrap_or(0.0));
    ensure!(!text.is_empty(), "There are no formulas in {} yet. {}", tool_name(tool), match tool {
        "blender" => "Add a custom property or a driver",
        "freecad" => "Give a spreadsheet cell an alias, or a part a formula",
        _ => "Add a number to the project's variables",
    });
    Ok(Own { text, plain })
}

/// Numbers changed in the sheet, for the places in the app they came from.
pub async fn give_back(hub: &HubHandle, tool: &str, text: &str, names: &[String]) -> Result<()> {
    lang_of(tool)?;
    let values: serde_json::Map<String, Value> = formula::work(text, 0.0).into_iter().filter(|r| r.error.is_none() && r.input && names.contains(&r.name)).map(|r| (r.name, json!(r.si))).collect();
    if values.is_empty() {
        return Ok(());
    }
    call(hub, tool, "model_formulas_set", json!({ "values": values })).await.map(|_| ())
}

#[derive(Debug, Serialize)]
pub struct Read {
    pub tested: Vec<Tested>,
    /// The sheet with the numbers the user changed in the app.
    pub text: Option<String>,
    /// The moment the app shows, or the one asked for where an app has none.
    pub t: f64,
}

/// What the app has now.
pub async fn read(hub: &HubHandle, tool: &str, text: &str, t: f64) -> Result<Read> {
    let got = call(hub, tool, "model_formulas_out", json!({})).await?;
    ensure!(got["gone"] != json!(true), "The formulas aren't in {} any more", tool_name(tool));
    let names = formula::live(text, 0.0, lang_of(tool)?).map_err(own)?;
    let values: HashMap<String, f64> = names.iter().filter_map(|r| Some((r.name.clone(), got["values"][&r.alias].as_f64()?))).collect();
    let new = formula::with_inputs(text, &values);
    let t = got["t"].as_f64().unwrap_or(t);
    Ok(Read { t, tested: compare(new.as_deref().unwrap_or(text), t, &values), text: new })
}

/// Lines for the picked part: its size, surface and volume.
pub async fn measure(hub: &HubHandle, tool: &str) -> Result<Value> {
    let got = call(hub, tool, "model_measure", json!({})).await?;
    let n = |k: &str, factor: f64| got[k].as_f64().filter(|v| v.is_finite()).map(|v| v * factor);
    let lines = [("length_x", n("x", 1e3), "mm"), ("length_y", n("y", 1e3), "mm"), ("length_z", n("z", 1e3), "mm"), ("surface", n("area", 1e6), "mm^2"), ("volume", n("volume", 1e9), "mm^3")];
    let text: String = lines.iter().filter_map(|(name, v, unit)| Some(format!("part_{name} = {} {unit}\n", format!("{:.7e}", (*v)?).parse::<f64>().ok()?))).collect();
    Ok(json!({ "name": got["name"], "text": text, "open": got["volume"].is_null() }))
}

/// Give the picked parts a material's look.
pub async fn dress(hub: &HubHandle, tool: &str, id: &str) -> Result<u64> {
    let m = glue::material::material(id).context("Taricha doesn't know this material")?;
    let got = call(hub, tool, "model_material", json!({ "name": m.name, "color": m.color, "metal": m.metal, "roughness": m.roughness })).await?;
    Ok(got["parts"].as_u64().unwrap_or(0))
}

/// Material text for a solver's input file.
pub fn solver_text(id: &str) -> Result<String> {
    glue::material::material(id).and_then(|m| m.calculix()).context("There is no stiffness or no Poisson's ratio for this material, and CalculiX needs both")
}

/// The numbers of a table, for a graph: column names and up to 2000 rows.
pub fn table(path: &str) -> Result<Value> {
    let path = PathBuf::from(own_path(path));
    let (names, rows, all) = formats::inspect::numbers(Path::new(&path), 2000)?;
    Ok(json!({ "columns": names, "rows": rows, "all": all }))
}

#[cfg(test)]
mod tests;
