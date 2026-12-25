//! Customizations for the AI assistant: skills, instructions, prompts and chat
//! modes, as Markdown text. Finds the ones already on this computer (Claude
//! Code, VS Code / Copilot, Cursor, AGENTS.md) and keeps Taricha's own under
//! ~/.taricha. Everything here is text sent to the model;
//! nothing is executed.

use anyhow::{bail, ensure, Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::{Path, PathBuf};

const MAX_ITEMS: usize = 600;
const MAX_FILE_BYTES: u64 = 256 * 1024;
const MAX_BODY_CHARS: usize = 60_000;
const MAX_PLUGIN_FILES: usize = 200;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    /// Know-how the model applies when it fits (SKILL.md).
    Skill,
    /// Rules always added while on (AGENTS.md, copilot-instructions, Cursor rules).
    Instructions,
    /// A reusable request, run with /name in the chat.
    Prompt,
    /// A chat mode: a persona or way of working (VS Code .chatmode.md).
    Mode,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Item {
    /// The file's path; also its id.
    pub id: String,
    pub kind: Kind,
    pub name: String,
    pub description: String,
    /// Where it came from: "Taricha", "Claude Code", "VS Code", "Cursor", "Project".
    pub source: String,
    /// "user" (this computer) or "project" (the open folder).
    pub scope: String,
    /// The plugin it belongs to, if any.
    pub plugin: Option<String>,
    /// True for Taricha's own items, which can be removed here.
    pub removable: bool,
    /// The file's size in bytes, to estimate what it costs a model's context.
    pub size: u64,
}

/// A plugin folder found on this computer.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Plugin {
    /// The plugin's folder; also its id.
    pub id: String,
    pub name: String,
    pub description: String,
    pub version: String,
    /// Parts a chat model cannot use here: they need a program to run.
    pub has_mcp: bool,
    /// A language server (code intelligence for an editor).
    pub has_lsp: bool,
    pub has_hooks: bool,
    pub has_agents: bool,
    pub has_scripts: bool,
    /// True when it sits in Taricha's own plugins folder.
    pub removable: bool,
}

/// What a scan found.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Found {
    pub items: Vec<Item>,
    pub plugins: Vec<Plugin>,
    /// When the computer was scanned, in seconds since 1970.
    pub at: u64,
}

/// Taricha's own folder: ~/.taricha
pub fn studio_dir() -> Option<PathBuf> {
    crate::home_dir().map(|h| PathBuf::from(h).join(".taricha"))
}

/*──────────────── Reading files ────────────────*/

/// Front matter between leading `---` lines, as simple `key: value` pairs.
fn front_matter(text: &str) -> (Vec<(String, String)>, &str) {
    let t = text.trim_start_matches('\u{feff}');
    let Some(rest) = t.strip_prefix("---").filter(|r| r.starts_with('\n') || r.starts_with("\r\n")) else {
        return (Vec::new(), t);
    };
    let Some(end) = rest.find("\n---") else { return (Vec::new(), t) };
    let head = &rest[..end];
    let body = rest[end + 4..].trim_start_matches('-').trim_start_matches(['\r', '\n']);
    let mut pairs: Vec<(String, String)> = Vec::new();
    for line in head.lines() {
        if line.starts_with([' ', '\t']) {
            // More of a long value, which may start with > or | on the line above.
            if let Some((_, v)) = pairs.last_mut() {
                if matches!(v.as_str(), ">" | "|" | ">-" | "|-") {
                    v.clear();
                }
                *v = format!("{v} {}", line.trim()).trim().to_string();
            }
        } else if let Some((k, v)) = line.split_once(':') {
            pairs.push((k.trim().to_lowercase(), v.trim().to_string()));
        }
    }
    for (_, v) in &mut pairs {
        *v = v.trim_matches(['"', '\'']).to_string();
    }
    (pairs, body)
}

fn first_line(body: &str) -> String {
    let line = body
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty() && !l.starts_with('#') && !l.starts_with("```") && !l.starts_with("<!--"))
        .unwrap_or("");
    let mut s: String = line.chars().take(180).collect();
    if line.chars().count() > 180 {
        s.push('…');
    }
    s
}

fn read_head(path: &Path) -> Option<(String, u64)> {
    use std::io::Read;
    let file = std::fs::File::open(path).ok()?;
    let meta = file.metadata().ok()?;
    if !meta.is_file() || meta.len() > MAX_FILE_BYTES {
        return None;
    }
    let mut buf = Vec::new();
    file.take(6 * 1024).read_to_end(&mut buf).ok()?;
    Some((String::from_utf8_lossy(&buf).into_owned(), meta.len()))
}

/// The name a file stands for: a skill's folder, or the file name without its suffixes.
fn default_name(path: &Path) -> String {
    let file = path.file_name().map(|f| f.to_string_lossy().to_string()).unwrap_or_default();
    if file.eq_ignore_ascii_case("SKILL.md") {
        return path.parent().and_then(|p| p.file_name()).map(|f| f.to_string_lossy().to_string()).unwrap_or(file);
    }
    for suffix in [".prompt.md", ".instructions.md", ".chatmode.md", ".mdc", ".md"] {
        if let Some(stem) = file.strip_suffix(suffix) {
            return stem.to_string();
        }
    }
    file
}

/*──────────────── Finding them ────────────────*/

/// A file found while scanning, read afterwards (in parallel: files on the
/// Windows side are slow to open from WSL).
struct Candidate {
    path: PathBuf,
    kind: Kind,
    source: String,
    scope: String,
    plugin: Option<String>,
    fixed_name: Option<String>,
}

struct Finder {
    found: Vec<Candidate>,
    seen: HashSet<PathBuf>,
    plugins: Vec<Plugin>,
}

impl Candidate {
    fn into_item(self, studio: Option<&Path>) -> Option<Item> {
        // A project from someone else may link its AGENTS.md to a file with secrets.
        if self.scope == "project" && !self.path.canonicalize().is_ok_and(|p| text_file(&p)) {
            return None;
        }
        let (text, size) = read_head(&self.path)?;
        let (meta, body) = front_matter(&text);
        let get = |k: &str| meta.iter().find(|(key, _)| key == k).map(|(_, v)| v.clone()).filter(|v| !v.is_empty());
        let name = get("name").or(self.fixed_name).unwrap_or_else(|| default_name(&self.path));
        let description = get("description").unwrap_or_else(|| first_line(body));
        Some(Item {
            id: self.path.to_string_lossy().to_string(),
            kind: self.kind,
            name,
            description,
            source: self.source,
            scope: self.scope,
            plugin: self.plugin,
            removable: studio.map(|d| self.path.starts_with(d)).unwrap_or(false),
            size,
        })
    }
}

impl Finder {
    fn add(&mut self, path: &Path, kind: Kind, source: &str, scope: &str, plugin: Option<String>, fixed_name: Option<&str>) {
        if self.found.len() >= MAX_ITEMS || !self.seen.insert(path.to_path_buf()) {
            return;
        }
        self.found.push(Candidate {
            path: path.to_path_buf(),
            kind,
            source: source.into(),
            scope: scope.into(),
            plugin,
            fixed_name: fixed_name.map(str::to_string),
        });
    }

    /// Read every candidate, many at a time, keeping the order they were found in.
    fn finish(self) -> Vec<Item> {
        let studio = studio_dir();
        crate::par_map(self.found, |c| c.into_item(studio.as_deref())).into_iter().flatten().collect()
    }

    /// <dir>/*/SKILL.md (a missing SKILL.md is skipped when files are read).
    /// Skill folders are often symlinks (Claude Code links ~/.agents/skills),
    /// so links count too; they are only read, never walked.
    fn skills(&mut self, found: Vec<(PathBuf, bool)>, source: &str, scope: &str, plugin: Option<String>) {
        for (p, _) in found {
            if !p.file_name().map(|f| f.to_string_lossy().starts_with('.')).unwrap_or(true) {
                self.add(&p.join("SKILL.md"), Kind::Skill, source, scope, plugin.clone(), None);
            }
        }
    }

    /// Files of a listing whose names end with `suffix`.
    #[allow(clippy::too_many_arguments)]
    fn files(&mut self, found: &[(PathBuf, bool)], suffix: &str, kind: Kind, source: &str, scope: &str, plugin: Option<String>) {
        for (p, is_dir) in found {
            let name = p.file_name().map(|f| f.to_string_lossy().to_lowercase()).unwrap_or_default();
            if !is_dir && name.ends_with(suffix) {
                self.add(p, kind, source, scope, plugin.clone(), None);
            }
        }
    }

    /// One named file; it is skipped later if it does not exist.
    fn file(&mut self, path: &Path, kind: Kind, source: &str, scope: &str, name: &str) {
        self.add(path, kind, source, scope, None, Some(name));
    }

    /// Plugin folders laid out like Claude Code's: skills/, commands/, and
    /// Taricha's prompts/ and instructions/. The same plugin found twice
    /// (a marketplace copy and an installed one) is listed once.
    fn plugins(&mut self, roots: Vec<PathBuf>) {
        const KINDS: [(&str, Kind); 3] = [("commands", Kind::Prompt), ("prompts", Kind::Prompt), ("instructions", Kind::Instructions)];
        let read = crate::par_map(roots, |root| {
            let files = KINDS.map(|(dir, _)| listing(&root.join(dir)));
            (plugin_info(&root), listing(&root.join("skills")), files)
        });
        for (info, skills, files) in read {
            if self.plugins.iter().any(|p| p.name == info.name) || self.plugins.len() >= MAX_PLUGINS {
                continue;
            }
            let plugin = Some(info.name.clone());
            self.plugins.push(info);
            self.skills(skills, "Plugins", "user", plugin.clone());
            for ((_, kind), found) in KINDS.into_iter().zip(files) {
                self.files(&found, ".md", kind, "Plugins", "user", plugin.clone());
            }
        }
    }
}

/// A folder's entries with whether each is a folder, from the listing itself
/// (no extra call per entry; symlinks count as files and are not followed).
fn listing(dir: &Path) -> Vec<(PathBuf, bool)> {
    let mut v: Vec<(PathBuf, bool)> = std::fs::read_dir(dir)
        .map(|rd| rd.flatten().map(|e| (e.path(), e.file_type().map(|t| t.is_dir()).unwrap_or(false))).collect())
        .unwrap_or_default();
    v.sort();
    v
}

/// Plugin roots under a Claude Code plugins folder: any folder (at most four
/// levels down) that holds .claude-plugin/plugin.json or a skills/ folder.
fn claude_plugin_roots(dir: &Path, depth: usize) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut level = vec![listing(dir)];
    for _ in 0..depth {
        let next: Vec<PathBuf> = std::mem::take(&mut level)
            .into_iter()
            .flatten()
            .filter(|(p, is_dir)| {
                let name = p.file_name().map(|f| f.to_string_lossy().to_string()).unwrap_or_default();
                *is_dir && !name.starts_with('.') && name != "node_modules"
            })
            .map(|(p, _)| p)
            .collect();
        let read = crate::par_map(next, |p| {
            let inner = listing(&p);
            let has = |n: &str| inner.iter().any(|(c, d)| *d && c.file_name().map(|f| f == n).unwrap_or(false));
            // A marketplace also has .claude-plugin (with marketplace.json): only
            // plugin.json or a skills folder marks a plugin.
            let manifest = has(".claude-plugin") && p.join(".claude-plugin").join("plugin.json").is_file();
            (manifest || has("skills"), p, inner)
        });
        for (is_plugin, p, inner) in read {
            if is_plugin { out.push(p) } else { level.push(inner) }
        }
    }
    out.truncate(100);
    out
}

/// Folders worth searching for plugins elsewhere on the computer, under each home.
const DEVICE_DIRS: [&str; 8] = ["Desktop", "Documents", "Downloads", "source", "repos", "projects", "dev", "code"];
const SKIP_DIRS: [&str; 9] = ["node_modules", "target", "venv", ".venv", "__pycache__", "AppData", "Library", "dist", "build"];
const MAX_PLUGINS: usize = 300;

/// Folders with .claude-plugin/plugin.json under `dirs`, at most `depth`
/// levels down, visiting at most `budget` folders (WSL reads of the Windows
/// side are slow): level by level, many folders at a time.
fn device_plugin_roots(dirs: Vec<PathBuf>, depth: usize, mut budget: usize) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut level = dirs;
    for _ in 0..depth {
        let inside = crate::par_map(level, |d| listing(&d));
        let next: Vec<PathBuf> = inside
            .into_iter()
            .flatten()
            .filter(|(p, is_dir)| {
                let name = p.file_name().map(|f| f.to_string_lossy().to_string()).unwrap_or_default();
                *is_dir && !name.starts_with('.') && !SKIP_DIRS.contains(&name.as_str())
            })
            .map(|(p, _)| p)
            .take(budget)
            .collect();
        budget -= next.len();
        level = Vec::new();
        for (p, is_plugin) in crate::par_map(next, |p| { let f = p.join(".claude-plugin").join("plugin.json").is_file(); (p, f) }) {
            if is_plugin { out.push(p) } else { level.push(p) }
        }
    }
    out.truncate(MAX_PLUGINS);
    out
}

/// What a plugin's plugin.json says; null without one.
fn manifest(root: &Path) -> serde_json::Value {
    std::fs::read(root.join(".claude-plugin").join("plugin.json")).ok().and_then(|t| serde_json::from_slice(&t).ok()).unwrap_or_default()
}

/// A plugin's details from its folder and plugin.json.
fn plugin_info(root: &Path) -> Plugin {
    let v = manifest(root);
    let text = |k: &str| v.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string();
    let inner = listing(root);
    let has = |n: &str| inner.iter().any(|(c, _)| c.file_name().map(|f| f == n).unwrap_or(false));
    Plugin {
        id: root.to_string_lossy().to_string(),
        name: plugin_name(root, &v),
        description: text("description"),
        version: text("version"),
        has_mcp: has(".mcp.json") || v.get("mcpServers").is_some(),
        has_lsp: has(".lsp.json") || v.get("lspServers").is_some(),
        has_hooks: has("hooks") || v.get("hooks").is_some(),
        has_agents: has("agents") || v.get("agents").is_some(),
        has_scripts: has("bin") || has("scripts"),
        removable: studio_dir().map(|d| root.starts_with(d.join("plugins"))).unwrap_or(false),
    }
}

/// A plugin's name: from its plugin.json, else its folder (skipping version folders).
fn plugin_name(root: &Path, manifest: &serde_json::Value) -> String {
    if let Some(n) = manifest["name"].as_str() {
        return n.to_string();
    }
    let is_version = |s: &str| s.chars().next().map(|c| c.is_ascii_digit()).unwrap_or(false);
    root.ancestors()
        .filter_map(|a| a.file_name().map(|f| f.to_string_lossy().to_string()))
        .find(|n| !is_version(n))
        .unwrap_or_else(|| "plugin".into())
}

/// What is in Taricha's own folder.
fn own() -> Finder {
    let mut f = Finder { found: Vec::new(), seen: HashSet::new(), plugins: Vec::new() };
    if let Some(dir) = studio_dir() {
        f.skills(listing(&dir.join("skills")), "Taricha", "user", None);
        f.files(&listing(&dir.join("prompts")), ".md", Kind::Prompt, "Taricha", "user", None);
        f.files(&listing(&dir.join("instructions")), ".md", Kind::Instructions, "Taricha", "user", None);
        f.plugins(listing(&dir.join("plugins")).into_iter().filter(|(_, is_dir)| *is_dir).map(|(p, _)| p).collect());
    }
    f
}

/// Every customization found for this computer and, when given, the open project folder.
pub fn discover(project: Option<&str>) -> Found {
    let mut f = own();

    // The open project.
    if let Some(root) = project.map(Path::new).filter(|p| p.is_dir()) {
        f.file(&root.join("AGENTS.md"), Kind::Instructions, "Project", "project", "AGENTS.md");
        f.file(&root.join("CLAUDE.md"), Kind::Instructions, "Claude Code", "project", "CLAUDE.md");
        f.file(&root.join(".github").join("copilot-instructions.md"), Kind::Instructions, "VS Code", "project", "Copilot instructions");
        f.files(&listing(&root.join(".github").join("instructions")), ".instructions.md", Kind::Instructions, "VS Code", "project", None);
        f.files(&listing(&root.join(".github").join("prompts")), ".prompt.md", Kind::Prompt, "VS Code", "project", None);
        f.files(&listing(&root.join(".github").join("chatmodes")), ".chatmode.md", Kind::Mode, "VS Code", "project", None);
        f.files(&listing(&root.join(".cursor").join("rules")), ".mdc", Kind::Instructions, "Cursor", "project", None);
        f.file(&root.join(".cursorrules"), Kind::Instructions, "Cursor", "project", ".cursorrules");
        f.skills(listing(&root.join(".claude").join("skills")), "Claude Code", "project", None);
        f.files(&listing(&root.join(".claude").join("commands")), ".md", Kind::Prompt, "Claude Code", "project", None);
        f.skills(listing(&root.join(".studio").join("skills")), "Project", "project", None);
    }

    // Other apps, in every home folder (under WSL also the Windows ones).
    let homes = crate::discover::homes();
    for home in &homes {
        let claude = home.join(".claude");
        f.file(&claude.join("CLAUDE.md"), Kind::Instructions, "Claude Code", "user", "CLAUDE.md (personal)");
        let mut dirs = vec![claude.join("skills"), claude.join("commands")];
        for code in ["Code", "Code - Insiders", "VSCodium"] {
            dirs.extend([home.join(".config"), home.join("AppData").join("Roaming")].map(|base| base.join(code).join("User").join("prompts")));
        }
        let mut read = crate::par_map(dirs, |d| listing(&d)).into_iter();
        f.skills(read.next().unwrap_or_default(), "Claude Code", "user", None);
        f.files(&read.next().unwrap_or_default(), ".md", Kind::Prompt, "Claude Code", "user", None);
        f.plugins(claude_plugin_roots(&claude.join("plugins"), 5));
        for prompts in read {
            f.files(&prompts, ".prompt.md", Kind::Prompt, "VS Code", "user", None);
            f.files(&prompts, ".instructions.md", Kind::Instructions, "VS Code", "user", None);
            f.files(&prompts, ".chatmode.md", Kind::Mode, "VS Code", "user", None);
        }
    }

    // Plugins anywhere else the user keeps projects and downloads.
    let dirs = homes.iter().flat_map(|h| DEVICE_DIRS.map(|d| h.join(d))).collect();
    f.plugins(device_plugin_roots(dirs, 4, 4000));

    let plugins = std::mem::take(&mut f.plugins);
    let at = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    Found { items: f.finish(), plugins, at }
}

/// The last scan, for the project folder it was made for.
#[derive(Clone, Serialize, Deserialize)]
struct Kept {
    project: Option<String>,
    found: Found,
}
static KEPT: std::sync::Mutex<Option<Kept>> = std::sync::Mutex::new(None);

fn keep(kept: Kept) {
    if let (Some(dir), Ok(text)) = (studio_dir(), serde_json::to_vec(&kept)) {
        let _ = crate::write_private(&dir.join("found.json"), &text);
    }
    *KEPT.lock().unwrap_or_else(|e| e.into_inner()) = Some(kept);
}

/// The last scan for this project folder, also from before Taricha was
/// closed; a new one the first time or when `refresh` asks for it.
pub fn discover_cached(project: Option<&str>, refresh: bool) -> Found {
    let key = project.map(str::to_string);
    if !refresh {
        let mut kept = KEPT.lock().unwrap_or_else(|e| e.into_inner());
        if kept.is_none() {
            let text = studio_dir().and_then(|d| std::fs::read(d.join("found.json")).ok());
            *kept = text.and_then(|t| serde_json::from_slice(&t).ok());
        }
        if let Some(k) = kept.as_ref().filter(|k| k.project == key) {
            return k.found.clone();
        }
    }
    let found = discover(project);
    keep(Kept { project: key, found: found.clone() });
    found
}

/// Taricha's own folder changed: read only that again.
fn own_changed() {
    let Some(mut kept) = KEPT.lock().unwrap_or_else(|e| e.into_inner()).clone() else { return };
    let Some(dir) = studio_dir() else { return };
    let mut f = own();
    let mut plugins = std::mem::take(&mut f.plugins);
    let mut items = f.finish();
    items.extend(kept.found.items.into_iter().filter(|i| !Path::new(&i.id).starts_with(&dir)));
    plugins.extend(kept.found.plugins.into_iter().filter(|p| !Path::new(&p.id).starts_with(&dir)));
    kept.found = Found { items, plugins, at: kept.found.at };
    keep(kept);
}

fn text_file(p: &Path) -> bool {
    let name = p.file_name().map(|f| f.to_string_lossy().to_lowercase()).unwrap_or_default();
    name.ends_with(".md") || name.ends_with(".mdc") || name == ".cursorrules"
}

/// Only Markdown files the last scan listed can be read.
fn readable(project: Option<&str>, path: &Path) -> bool {
    // Also what a link points to: it goes to the AI, and a project from someone
    // else could link its AGENTS.md to a private key.
    if !path.is_absolute() || !text_file(path) || !path.canonicalize().is_ok_and(|p| text_file(&p)) || path.components().any(|c| matches!(c, std::path::Component::ParentDir)) {
        return false;
    }
    let id = path.to_string_lossy();
    discover_cached(project, false).items.iter().any(|i| i.id == id)
}

/// The text of a customization, without its front matter. Only files that
/// `discover` lists can be read.
pub fn read(project: Option<&str>, id: &str) -> Result<String> {
    if !readable(project, Path::new(id)) {
        bail!("that is not a customization Taricha found");
    }
    let meta = std::fs::metadata(id).context("could not open it")?;
    if meta.len() > MAX_FILE_BYTES {
        bail!("it is larger than 256 KB");
    }
    let text = std::fs::read_to_string(id).context("it is not a text file")?;
    let (_, body) = front_matter(&text);
    Ok(body.chars().take(MAX_BODY_CHARS).collect())
}

/*──────────────── Adding and removing ────────────────*/

fn slug(name: &str) -> String {
    let s: String = name
        .trim()
        .to_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    let s = s.split('-').filter(|p| !p.is_empty()).collect::<Vec<_>>().join("-");
    s.chars().take(60).collect()
}

fn one_line(s: &str) -> String {
    s.replace(['\r', '\n'], " ").trim().to_string()
}

/// Save a new Taricha item: a skill (folder with SKILL.md), a prompt or instructions.
pub fn create(kind: Kind, name: &str, description: &str, body: &str) -> Result<Item> {
    let id = slug(name);
    if id.is_empty() {
        bail!("give it a name with letters or numbers");
    }
    if body.trim().is_empty() {
        bail!("write what the model should know or do");
    }
    if body.len() as u64 > MAX_FILE_BYTES {
        bail!("keep it under 256 KB");
    }
    let dir = studio_dir().context("no home folder")?;
    let path = match kind {
        Kind::Skill => dir.join("skills").join(&id).join("SKILL.md"),
        Kind::Prompt => dir.join("prompts").join(format!("{id}.md")),
        Kind::Instructions | Kind::Mode => dir.join("instructions").join(format!("{id}.md")),
    };
    if path.exists() {
        bail!("one named {id} exists already");
    }
    std::fs::create_dir_all(path.parent().unwrap())?;
    let text = format!("---\nname: {}\ndescription: {}\n---\n\n{}\n", one_line(name), one_line(description), body.trim());
    std::fs::write(&path, text)?;
    own_changed();
    let source = "Taricha".to_string();
    Candidate { path: path.clone(), kind, source, scope: "user".into(), plugin: None, fixed_name: None }
        .into_item(Some(&dir))
        .context("saved, but could not read it back")
}

/// Copy the Markdown files of a plugin folder (skills/, commands/, prompts/,
/// instructions/, .claude-plugin/plugin.json) into Taricha's plugins folder.
/// Nothing else is copied and nothing is run.
pub fn add_plugin(folder: &str) -> Result<(String, usize)> {
    let src = Path::new(folder.trim());
    if folder.trim().is_empty() {
        bail!("enter the plugin folder's path");
    }
    if !src.is_dir() {
        bail!("{folder} is not a folder");
    }
    let name = plugin_name(src, &manifest(src));
    let id = slug(&name);
    if id.is_empty() {
        bail!("could not tell the plugin's name");
    }
    let dest = studio_dir().context("no home folder")?.join("plugins").join(&id);
    if dest.exists() {
        bail!("a plugin named {id} is added already");
    }
    let mut files: Vec<(PathBuf, PathBuf)> = Vec::new();
    let mut take = |rel: PathBuf| {
        let from = src.join(&rel);
        let ok = std::fs::symlink_metadata(&from).map(|m| m.is_file() && m.len() <= MAX_FILE_BYTES).unwrap_or(false);
        if ok && files.len() < MAX_PLUGIN_FILES {
            files.push((from, dest.join(rel)));
        }
    };
    take(PathBuf::from(".claude-plugin").join("plugin.json"));
    for (skill, _) in listing(&src.join("skills")) {
        if let Some(n) = skill.file_name() {
            take(PathBuf::from("skills").join(n).join("SKILL.md"));
        }
    }
    for sub in ["commands", "prompts", "instructions"] {
        for (p, _) in listing(&src.join(sub)) {
            if p.extension().map(|e| e == "md").unwrap_or(false) {
                take(PathBuf::from(sub).join(p.file_name().unwrap()));
            }
        }
    }
    let count = files.iter().filter(|(f, _)| f.extension().map(|e| e == "md").unwrap_or(false)).count();
    if count == 0 {
        bail!("no skills, commands, prompts or instructions found in {folder}");
    }
    let copied = files.iter().try_for_each(|(from, to)| {
        std::fs::create_dir_all(to.parent().unwrap())?;
        std::fs::copy(from, to).map(|_| ())
    });
    if copied.is_err() {
        // Half a plugin would only be in the way of the next try.
        let _ = std::fs::remove_dir_all(&dest);
    }
    copied.with_context(|| format!("could not copy {folder}"))?;
    own_changed();
    Ok((name, count))
}

/// Delete one of Taricha's own items (a skill takes its folder with it).
pub fn remove(id: &str) -> Result<()> {
    remove_in(&studio_dir().context("no home folder")?, Path::new(id))?;
    own_changed();
    Ok(())
}

fn remove_in(dir: &Path, path: &Path) -> Result<()> {
    // A plugin Taricha copied: its whole folder, directly under plugins/.
    let plugin = path.parent() == Some(&dir.join("plugins")) && path.is_dir();
    let inside = path.starts_with(dir) && !path.components().any(|c| matches!(c, std::path::Component::ParentDir));
    ensure!(inside && (plugin || path.is_file()), "only Taricha's own customizations can be removed here");
    match path.parent() {
        _ if plugin => std::fs::remove_dir_all(path)?,
        Some(skill) if path.ends_with("SKILL.md") => std::fs::remove_dir_all(skill)?,
        _ => std::fs::remove_file(path)?,
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Run with --ignored --nocapture to see what this computer has.
    #[test]
    #[ignore]
    fn lists_this_computer() {
        let t = std::time::Instant::now();
        let _ = own();
        println!("own {:?}", t.elapsed());
        for home in crate::discover::homes() {
            let n = claude_plugin_roots(&home.join(".claude").join("plugins"), 5).len();
            println!("{n} in {} {:?}", home.display(), t.elapsed());
        }
        let dirs = crate::discover::homes().iter().flat_map(|h| DEVICE_DIRS.map(|d| h.join(d))).collect();
        println!("{} on the device {:?}", device_plugin_roots(dirs, 4, 4000).len(), t.elapsed());
        let found = discover(None);
        let items = &found.items;
        println!("plugins: {:?}", found.plugins.iter().map(|p| (&p.name, p.has_mcp, p.has_hooks)).collect::<Vec<_>>());
        let mut by: std::collections::BTreeMap<String, usize> = Default::default();
        for i in items {
            *by.entry(format!("{} {:?}{}", i.source, i.kind, i.plugin.as_ref().map(|_| " (plugin)").unwrap_or(""))).or_default() += 1;
        }
        println!("{} items in {:?}: {by:#?}", items.len(), t.elapsed());
    }

    /// Its first line would show as the description, and go to the AI.
    #[cfg(unix)]
    #[test]
    fn a_rule_that_is_a_link_to_a_secret_is_left_out() {
        let dir = std::env::temp_dir().join(format!("taricha-rule-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("secrets.env"), "TOKEN=hidden").unwrap();
        std::fs::write(dir.join("CLAUDE.md"), "Use metres.").unwrap();
        std::os::unix::fs::symlink(dir.join("secrets.env"), dir.join("AGENTS.md")).unwrap();
        let item = |name: &str| Candidate { path: dir.join(name), kind: Kind::Instructions, source: "Project".into(), scope: "project".into(), plugin: None, fixed_name: None }.into_item(None);
        assert!(item("AGENTS.md").is_none());
        assert_eq!(item("CLAUDE.md").unwrap().description, "Use metres.");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn reads_plugin_details() {
        let root = std::env::temp_dir().join(format!("taricha-plugin-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join(".claude-plugin")).unwrap();
        std::fs::create_dir_all(root.join("hooks")).unwrap();
        std::fs::write(root.join(".claude-plugin/plugin.json"), r#"{"name":"pcb-tools","description":"Board checks","version":"1.2.0","mcpServers":{}}"#).unwrap();
        let p = plugin_info(&root);
        assert_eq!((p.name.as_str(), p.version.as_str(), p.description.as_str()), ("pcb-tools", "1.2.0", "Board checks"));
        assert!(p.has_mcp && p.has_hooks && !p.has_agents && !p.has_scripts && !p.removable);
        let out = device_plugin_roots(vec![std::env::temp_dir()], 1, 1000);
        assert!(out.contains(&root));
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn removes_only_what_is_its_own() {
        let dir = std::env::temp_dir().join(format!("taricha-remove-{}", std::process::id()));
        for d in ["plugins/a", "skills/b"] {
            std::fs::create_dir_all(dir.join(d)).unwrap();
        }
        std::fs::write(dir.join("skills/b/SKILL.md"), "x").unwrap();
        for bad in [dir.join("plugins/.."), dir.join("plugins"), dir.join("skills/../skills/b/SKILL.md"), std::env::temp_dir()] {
            assert!(remove_in(&dir, &bad).is_err(), "{bad:?}");
        }
        remove_in(&dir, &dir.join("plugins/a")).unwrap();
        remove_in(&dir, &dir.join("skills/b/SKILL.md")).unwrap();
        assert!(dir.join("plugins").is_dir() && !dir.join("plugins/a").exists() && !dir.join("skills/b").exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn reads_front_matter_and_names() {
        let (m, body) = front_matter("---\nname: dfm-check\ndescription: \"Check parts for printing\"\n---\n\nWall at least 1.2 mm.\n");
        assert_eq!(m[0], ("name".into(), "dfm-check".into()));
        assert_eq!(m[1].1, "Check parts for printing");
        assert_eq!(body.trim(), "Wall at least 1.2 mm.");
        let (m, _) = front_matter("---\ndescription: >-\n  Check walls\n  and holes\nname: dfm\n---\nText\n");
        assert_eq!(m, [("description".into(), "Check walls and holes".into()), ("name".into(), "dfm".into())]);
        let (none, all) = front_matter("# Title\nText");
        assert!(none.is_empty() && all.starts_with("# Title"));
        assert_eq!(default_name(Path::new("/x/skills/pcb-review/SKILL.md")), "pcb-review");
        assert_eq!(default_name(Path::new("/x/.github/prompts/explain.prompt.md")), "explain");
        assert_eq!(first_line("# Heading\n\nUse SI units.\n"), "Use SI units.");
        assert_eq!(slug("  PCB Review: 4 layer! "), "pcb-review-4-layer");
    }

    #[test]
    fn finds_project_customizations_from_other_apps() {
        let root = std::env::temp_dir().join(format!("taricha-custom-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let w = |rel: &str, text: &str| {
            let p = root.join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, text).unwrap();
        };
        w("AGENTS.md", "# Rules\nUse metric units.\n");
        w(".github/copilot-instructions.md", "Prefer small diffs.\n");
        w(".github/prompts/explain.prompt.md", "---\ndescription: Explain the selection\n---\nExplain it.\n");
        w(".github/chatmodes/review.chatmode.md", "---\ndescription: Strict reviewer\n---\nReview.\n");
        w(".cursor/rules/units.mdc", "---\ndescription: Units rule\n---\nmm only\n");
        w(".claude/skills/dfm/SKILL.md", "---\nname: dfm\ndescription: Design for manufacture\n---\nCheck walls.\n");
        let items = discover(root.to_str()).items;
        let find = |n: &str| items.iter().find(|i| i.name == n && i.scope == "project").unwrap_or_else(|| panic!("{n} missing"));
        assert_eq!(find("AGENTS.md").kind, Kind::Instructions);
        assert_eq!(find("Copilot instructions").source, "VS Code");
        assert_eq!(find("explain").kind, Kind::Prompt);
        assert_eq!(find("review").kind, Kind::Mode);
        assert_eq!(find("units").source, "Cursor");
        let dfm = find("dfm");
        assert_eq!((dfm.kind, dfm.description.as_str()), (Kind::Skill, "Design for manufacture"));
        assert_eq!(read(root.to_str(), &dfm.id).unwrap().trim(), "Check walls.");
        assert!(read(root.to_str(), "/etc/passwd").is_err());
        std::fs::remove_dir_all(&root).unwrap();
    }
}
