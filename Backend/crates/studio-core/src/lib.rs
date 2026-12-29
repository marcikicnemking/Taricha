//! studio-core: wires ai-client, store, packs, glue, bridge-hub together.
//! Exposes Tauri commands to the UI.

use ai_client::{AiProvider, ChatMessage, CompletionRequest, OpenAiCompatible};
pub use ai_client::LocalServer;
pub mod discover;
pub mod scm;
pub mod terminal;
pub mod custom;
pub mod chats;
pub mod found;
pub mod files;
pub mod moved;
pub mod project;
pub mod update;
pub mod versions;
pub mod compare;
pub mod addons;
pub mod launch;
#[cfg(windows)]
mod recycle_bin;
pub mod screens;
pub mod links;
pub mod connect;
pub mod formulas;
pub mod agent;
pub use glue;
pub use discover::InstalledModels;
use anyhow::{Context, Result};
use connect::lock;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tokio::sync::Mutex;
use futures_util::stream::Stream;
pub use workspace::{DisplayMode, ToolState};
use workspace::Workspace;

/// Every bridge adapter in `bridges/` (id, display name), tier by tier.
/// Ids are the adapter folder names, which the adapters also send as `tool`.
/// The tier-4 Figma adapter is `figma-file` here so it doesn't clash with tier 1.
const KNOWN_TOOLS: &[(&str, &str)] = &[
    // tier 1: tools open beside the studio
    ("blender", "Blender"),
    ("freecad", "FreeCAD"),
    ("kicad", "KiCad"),
    ("vscode", "VS Code"),
    ("figma", "Figma"),
    ("inkscape", "Inkscape"),
    ("godot", "Godot"),
    ("kdenlive-otio", "Kdenlive"),
    ("gimp", "GIMP"),
    ("librecad", "LibreCAD"),
    ("qcad", "QCAD"),
    ("solvespace", "SolveSpace"),
    ("openscad", "OpenSCAD"),
    ("librepcb", "LibrePCB"),
    ("horizon-eda", "Horizon EDA"),
    ("shotcut", "Shotcut"),
    ("audacity", "Audacity"),
    ("musescore", "MuseScore"),
    ("valentina", "Valentina"),
    ("avogadro", "Avogadro"),
    // tier 2: simulation and physics engines
    ("ros2", "ROS 2"),
    ("openfoam", "OpenFOAM"),
    ("calculix", "CalculiX"),
    ("su2", "SU2"),
    ("ngspice", "ngspice"),
    ("qgis", "QGIS"),
    ("penpot", "Penpot"),
    ("krita", "Krita"),
    ("scribus", "Scribus"),
    ("ardour", "Ardour"),
    ("seamly2d", "Seamly2D"),
    ("code-aster", "code_aster"),
    ("opensees", "OpenSees"),
    ("qucs-s", "Qucs-S"),
    ("octave", "GNU Octave"),
    ("scilab", "Scilab"),
    ("prusaslicer", "PrusaSlicer"),
    ("cura", "UltiMaker Cura"),
    // tier 3: domain-specific tools
    ("dwsim", "DWSIM"),
    ("pypsa", "PyPSA"),
    ("openmc", "OpenMC"),
    ("openmodelica", "OpenModelica"),
    ("lammps", "LAMMPS"),
    ("natron", "Natron"),
    ("lmms", "LMMS"),
    ("o3de", "O3DE"),
    ("bevy", "Bevy"),
    ("cantera", "Cantera"),
    ("sam", "NREL SAM"),
    // tier 4: proprietary, file-based
    ("solidworks", "SolidWorks"),
    ("fusion360", "Fusion 360"),
    ("autocad", "AutoCAD"),
    ("altium", "Altium"),
    ("matlab", "MATLAB"),
    ("figma-file", "Figma files"),
    ("resolve", "DaVinci Resolve"),
    ("clo3d", "CLO 3D"),
    ("illustrator", "Illustrator"),
    ("maya", "Maya"),
    ("revit", "Revit"),
    // tier 5: Python for coding (checked with an import, nothing to install here)
    ("python", "Python"),
    ("jupyter", "Jupyter"),
    ("numpy", "NumPy"),
    ("scipy", "SciPy"),
    ("pandas", "pandas"),
    ("matplotlib", "Matplotlib"),
    ("sympy", "SymPy"),
    ("scikit-learn", "scikit-learn"),
    ("pytorch", "PyTorch"),
    ("opencv", "OpenCV"),
    ("networkx", "NetworkX"),
    ("cadquery", "CadQuery"),
    ("ifcopenshell", "IfcOpenShell"),
    ("pytest", "pytest"),
];

/// One entry of a folder listing for the Explorer. Names and sizes only;
/// file contents are never read.
#[derive(Debug, Clone, Serialize)]
pub struct DirEntry {
    pub name: String,
    pub path: String,
    pub is_dir: bool,
    pub size: u64,
}

/// Run `f` on every item, 16 at a time, keeping their order. Files on the
/// Windows side answer slowly from WSL, but many of them at once.
pub(crate) fn par_map<T: Send, R: Send>(items: Vec<T>, f: impl Fn(T) -> R + Sync) -> Vec<R> {
    let threads = items.len().min(16);
    if threads < 2 {
        return items.into_iter().map(f).collect();
    }
    let queue = std::sync::Mutex::new(items.into_iter().enumerate());
    let next = || lock(&queue).next();
    let done = std::sync::Mutex::new(Vec::new());
    std::thread::scope(|s| {
        for _ in 0..threads {
            s.spawn(|| {
                while let Some((i, item)) = next() {
                    let r = f(item);
                    lock(&done).push((i, r));
                }
            });
        }
    });
    let mut done = done.into_inner().unwrap_or_else(|e| e.into_inner());
    done.sort_by_key(|(i, _)| *i);
    done.into_iter().map(|(_, r)| r).collect()
}

/// Names with a dot in front, and on Windows what is marked as hidden.
fn hidden(e: &std::fs::DirEntry) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if e.metadata().is_ok_and(|m| m.file_attributes() & 2 != 0) {
            return true;
        }
    }
    e.file_name().to_string_lossy().starts_with('.')
}

/// List a folder: folders first, then files, by name. Hidden entries
/// are skipped. At most `MAX_ENTRIES` are returned.
pub fn list_dir(path: &str) -> Result<Vec<DirEntry>> {
    const MAX_ENTRIES: usize = 2000;
    use std::io::ErrorKind::{NotFound, PermissionDenied};
    let entries = std::fs::read_dir(path).map_err(|e| match e.kind() {
        NotFound => anyhow::anyhow!("This folder isn't there: {path}"),
        PermissionDenied => anyhow::anyhow!("Taricha isn't allowed to look in this folder"),
        _ => anyhow::anyhow!("This folder can't be opened ({e})"),
    })?;
    let shown = entries.flatten().filter(|e| !hidden(e)).take(MAX_ENTRIES).collect();
    let read = par_map(shown, |entry: std::fs::DirEntry| {
        // Whether it is a folder comes with the listing; only sizes need a look.
        let is_dir = entry.file_type().ok()?.is_dir();
        Some(DirEntry {
            path: entry.path().to_string_lossy().to_string(),
            name: entry.file_name().to_string_lossy().to_string(),
            is_dir,
            size: if is_dir { 0 } else { entry.metadata().ok()?.len() },
        })
    });
    let mut out: Vec<DirEntry> = read.into_iter().flatten().collect();
    out.sort_by_cached_key(|e| (!e.is_dir, e.name.to_lowercase()));
    Ok(out)
}

/// The user's home folder, used as the Explorer's starting point.
pub fn home_dir() -> Option<String> {
    // On Windows HOME, where it is set at all, is often a path of Git's shell.
    let names = if cfg!(windows) { ["USERPROFILE", "HOME"] } else { ["HOME", "USERPROFILE"] };
    names.iter().find_map(|n| std::env::var(n).ok())
}

/// Ask a local server for one token in the background, so it loads the model
/// into memory now rather than on the user's first question.
fn warm_up(base: String, model: String) {
    let Ok(handle) = tokio::runtime::Handle::try_current() else { return };
    handle.spawn(async move {
        let provider = OpenAiCompatible::new(base, String::new());
        let req = CompletionRequest {
            model,
            messages: vec![ChatMessage { role: "user".into(), content: "hi".into() }],
            temperature: None,
            max_tokens: Some(1),
            stream: false,
            reasoning_effort: Some("none".into()),
        };
        let _ = provider.complete(req).await;
    });
}

fn reqwest_client() -> Result<ai_client::HttpClient> {
    ai_client::client(ai_client::HttpClient::builder().connect_timeout(std::time::Duration::from_secs(5)).timeout(std::time::Duration::from_secs(20)))
}

/// Largest PDF accepted, and most characters of its text passed to the model.
const PDF_MAX_BYTES: usize = 40 * 1024 * 1024;
const PDF_MAX_CHARS: usize = 120_000;

/// What Taricha's program is started with to read one PDF.
const READ_PDF: &str = "--read-pdf";
/// How long that may take.
const PDF_LIMIT: std::time::Duration = std::time::Duration::from_secs(60);

/// First thing in `main`: true when this process is only here to read a PDF,
/// which it has done then.
pub fn reads_a_pdf() -> bool {
    use std::io::{Read, Write};
    if std::env::args().nth(1).as_deref() != Some(READ_PDF) {
        return false;
    }
    let mut data = String::new();
    let read = std::io::stdin().read_to_string(&mut data).context("no PDF").and_then(|_| pdf_text(&data));
    let (kind, text) = match read {
        Ok(t) => ("+", t),
        Err(e) => ("-", format!("{e:#}")),
    };
    let _ = write!(std::io::stdout(), "{kind}{text}");
    true
}

/// `pdf_text` in a process of its own (`program`, which begins with
/// `reads_a_pdf`): a PDF made to crash its reader, or to keep it busy for
/// ever, ends that one and not Taricha.
pub fn pdf_text_apart(program: &std::path::Path, data_base64: String) -> Result<String> {
    use std::io::{Read, Write};
    use std::process::Stdio;
    let mut child = quiet(program).arg(READ_PDF).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().context("couldn't start reading the PDF")?;
    let (mut ask, mut said) = (child.stdin.take().context("no input")?, child.stdout.take().context("no output")?);
    std::thread::spawn(move || ask.write_all(data_base64.as_bytes()));
    let answer = std::thread::spawn(move || {
        let mut t = String::new();
        said.read_to_string(&mut t).map(|_| t)
    });
    let begin = std::time::Instant::now();
    while !answer.is_finished() && begin.elapsed() < PDF_LIMIT {
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    let late = !answer.is_finished();
    let _ = child.kill();
    let _ = child.wait();
    anyhow::ensure!(!late, "the PDF couldn't be read within a minute");
    let answer = answer.join().ok().and_then(|t| t.ok()).unwrap_or_default();
    match answer.split_at_checked(1) {
        Some(("+", text)) => Ok(text.to_string()),
        Some(("-", why)) => anyhow::bail!("{why}"),
        _ => anyhow::bail!("the PDF couldn't be read (it may be damaged)"),
    }
}

/// Text of a PDF given as base64. Scanned PDFs (images only) have no text;
/// that's reported rather than sending the model an empty file.
pub fn pdf_text(data_base64: &str) -> Result<String> {
    use base64::Engine;
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(data_base64.trim())
        .context("the file isn't valid base64")?;
    if bytes.len() > PDF_MAX_BYTES {
        anyhow::bail!("the PDF is larger than 40 MB");
    }
    // pdf-extract can panic on damaged files; keep that from reaching the app.
    let text = std::panic::catch_unwind(|| pdf_extract::extract_text_from_mem(&bytes))
        .map_err(|_| anyhow::anyhow!("the PDF couldn't be read (it may be damaged)"))?
        .map_err(|e| anyhow::anyhow!("the PDF couldn't be read: {e}"))?;
    let text: String = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if text.is_empty() {
        anyhow::bail!("the PDF has no text layer (it may be scanned images)");
    }
    Ok(match text.char_indices().nth(PDF_MAX_CHARS) {
        Some((cut, _)) => format!("{} [… cut: the PDF is longer than {PDF_MAX_CHARS} characters]", &text[..cut]),
        None => text,
    })
}

fn tool_name(id: &str) -> String {
    if id == "studio" {
        return "Taricha".into();
    }
    KNOWN_TOOLS.iter().find(|(k, _)| *k == id).map(|(_, n)| *n).unwrap_or(id).to_string()
}

/// A program to run without a shell; on Windows also without a console window
/// flashing up over Taricha.
pub(crate) fn quiet(program: impl AsRef<std::ffi::OsStr>) -> std::process::Command {
    #[allow(unused_mut)]
    let mut cmd = std::process::Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    cmd
}

/// Write a file only the user can read: beside it first, then renamed, so a
/// crash never leaves half of it.
pub(crate) fn write_private(path: &std::path::Path, text: &[u8]) -> Result<()> {
    // Two writes of one file share the part beside it.
    static ONE_AT_A_TIME: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _turn = lock(&ONE_AT_A_TIME);
    std::fs::create_dir_all(path.parent().context("no folder")?)?;
    let part = path.with_extension("part");
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    use std::io::Write;
    let mut f = options.open(&part)?;
    f.write_all(text)?;
    f.sync_all()?;
    drop(f);
    Ok(std::fs::rename(&part, path)?)
}

/// Activity entries are `unix_ms \t tool \t action \t result`; the UI formats them.
fn record<T>(ws: &mut Workspace, tool_id: &str, action: &str, outcome: &Result<T>) {
    let ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let tool = tool_name(tool_id);
    let result = match outcome {
        Ok(_) => "ok".to_string(),
        Err(e) => format!("error: {e:#}"),
    };
    ws.log_activity(format!("{ms}\t{tool}\t{action}\t{result}"));
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Settings {
    pub provider: String,
    pub model: String,
    pub base_url: Option<String>,
    /// Empty means "use the key already saved for this provider, or none".
    #[serde(default)]
    pub api_key: String,
}

/// Where the provider's API key lives after `set_settings`.
#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum KeyStore {
    /// Saved in the OS keychain; survives restarts.
    Keychain,
    /// The keychain was unavailable, so the key is held in memory until the app closes.
    Session,
    /// No key (local servers).
    None,
}

/// Result of a local model scan.
#[derive(Debug, Clone, Serialize)]
pub struct ScanResult {
    /// Running servers the studio can use now.
    pub servers: Vec<LocalServer>,
    /// Model apps and files on disk that aren't being served.
    pub installed: Vec<InstalledModels>,
    /// True when the studio runs inside WSL with NAT networking, where a server
    /// on Windows that listens only on 127.0.0.1 can't be reached.
    pub wsl_nat: bool,
}

use discover::in_wsl;

/// The default gateway from /proc/net/route. Under WSL's NAT network that is
/// the Windows host. The gateway column is little-endian hex.
fn default_gateway(route_table: &str) -> Option<String> {
    route_table.lines().skip(1).find_map(|line| {
        let cols: Vec<&str> = line.split_whitespace().collect();
        if cols.get(1) != Some(&"00000000") {
            return None;
        }
        let n = u32::from_str_radix(cols.get(2)?, 16).ok()?;
        (n != 0).then(|| std::net::Ipv4Addr::from(n.to_le_bytes()).to_string())
    })
}

/// The Windows host as seen from WSL with NAT networking; None when not in WSL
/// or when networking is mirrored (then Windows ports are on localhost).
fn wsl_windows_host() -> Option<String> {
    if !in_wsl() {
        return None;
    }
    let mode = std::process::Command::new("wslinfo")
        .arg("--networking-mode")
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_lowercase())
        .unwrap_or_default();
    if mode == "mirrored" {
        return None;
    }
    std::fs::read_to_string("/proc/net/route").ok().and_then(|t| default_gateway(&t))
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatRequest {
    pub messages: Vec<ChatMessage>,
    pub temperature: Option<f32>,
    pub max_tokens: Option<u32>,
    /// Let a thinking model reason before answering (Think first in the UI). On
    /// a CPU that alone can take minutes before the first word of the answer.
    #[serde(default = "think_by_default")]
    pub think: bool,
}

/// Thinking is switched off only for local servers; hosted providers decide
/// for themselves and some reject the field.
fn think_by_default() -> bool {
    true
}

/// `think: false` in a request asks a local server to skip the reasoning.
fn reasoning_effort(settings: &Settings, think: bool) -> Option<String> {
    (settings.provider == "local" && !think).then(|| "none".to_string())
}

#[cfg(test)]
mod key_tests {
    use super::*;

    #[tokio::test]
    async fn a_saved_key_goes_to_its_own_server_only() {
        let core = Core::new();
        let provider = format!("taricha-test-server-{}", std::process::id());
        let settings = |base: &str, key: &str| Settings { provider: provider.clone(), model: "m".into(), base_url: Some(base.into()), api_key: key.into() };
        // Nothing listens on these ports of this computer.
        let (own, other) = ("http://127.0.0.1:1/v1", "http://127.0.0.1:2/v1");
        let at = core.set_settings(settings(own, "sk-test-123")).await.unwrap();
        assert_eq!(core.set_settings(settings("http://127.0.0.1:1/other", "")).await.unwrap(), at);

        for said in [core.set_settings(settings(other, "")).await.unwrap_err(), core.list_models(&provider, other, "").await.unwrap_err()] {
            assert!(said.to_string().starts_with("Your saved key is for http://127.0.0.1:1."), "{said}");
        }
        // The one in use is still the one before, and the key is still there.
        assert_eq!(core.chosen.lock().await.as_ref().unwrap().1.base_url.as_deref(), Some("http://127.0.0.1:1/other"));
        assert_eq!(core.key_for(&provider, own).await.unwrap().0, "sk-test-123");
        core.forget_key(&provider).await.unwrap();
        assert_eq!(core.set_settings(settings(other, "")).await.unwrap(), KeyStore::None);

        // From before Taricha kept the server: not sent anywhere, and not lost.
        core.session_keys.lock().await.insert(provider.clone(), "sk-old".into());
        let said = core.set_settings(settings(own, "")).await.unwrap_err();
        assert!(said.to_string().contains("Paste the key again"), "{said}");
        assert_eq!(core.stored_key(&provider).await, Some(("sk-old".into(), KeyStore::Session)));
    }
}

pub struct Core {
    vault: store::Vault,
    /// The provider in use and its settings, always changed together.
    chosen: Mutex<Option<(Arc<dyn AiProvider>, Settings)>>,
    /// Keys the keychain couldn't take, per provider. Memory only, never written out.
    session_keys: Mutex<HashMap<String, String>>,
    workspace: Mutex<Workspace>,
    /// The bridge hub the app runs; live tools are reached through it.
    hub: bridge_hub::HubHandle,
    /// Apps working on the same thing together.
    pub connections: Arc<connect::Connections>,
    /// The Stop flag of the file being run, if any.
    running: std::sync::Mutex<Option<Arc<AtomicBool>>>,
    /// The windows shown in the workspace.
    screens: Arc<screens::Screens>,
    /// What the AI asked to change, until the user answers.
    agent: agent::Agent,
}

/// `files::locate` off the async threads: it can list many folders.
async fn locate(tool: &str, names: &'static [&'static str]) -> Option<std::path::PathBuf> {
    let tool = tool.to_string();
    tokio::task::spawn_blocking(move || files::locate(&tool, names)).await.ok().flatten()
}

/// How long Taricha waits for a running tool to answer.
const READ_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(15);

impl Core {
    /// A core whose hub is not running (tests, the studio-core binary).
    pub fn new() -> Self {
        Self::with_hub(bridge_hub::BridgeHub::new("127.0.0.1:8765").handle())
    }

    pub fn with_hub(hub: bridge_hub::HubHandle) -> Self {
        // Without a place for the key no add-on can have it: then none gets code.
        hub.set_key(addons::link_key().unwrap_or_else(|_| uuid::Uuid::new_v4().to_string()));
        Self {
            agent: Default::default(),
            connections: connect::Connections::new(hub.clone(), custom::studio_dir().map(|d| d.join("connections.json"))),
            hub,
            running: std::sync::Mutex::new(None),
            screens: Arc::default(),
            vault: store::Vault::new(),
            chosen: Mutex::new(None),
            session_keys: Mutex::new(HashMap::new()),
            workspace: Mutex::new({
                let mut ws = Workspace::new();
                for (id, name) in KNOWN_TOOLS {
                    ws.register_tool(id.to_string(), name.to_string());
                    let link = links::link_of(id).name().to_string();
                    let _ = ws.update_tool(id, |t| {
                        t.link = link;
                        t.opens = launch::can_open(id);
                    });
                }
                ws
            }),
        }
    }

    /// What is saved for a provider and where: this session's copy first, then the
    /// keychain. It is the server the key is for and the key, a line each. One from
    /// before Taricha kept the server is the key alone.
    async fn saved(&self, provider: &str) -> Option<(String, KeyStore)> {
        if let Some(k) = self.session_keys.lock().await.get(provider) {
            return Some((k.clone(), KeyStore::Session));
        }
        self.vault.get_key(provider).ok().filter(|k| !k.is_empty()).map(|k| (k, KeyStore::Keychain))
    }

    /// The key saved for a provider, and where.
    async fn stored_key(&self, provider: &str) -> Option<(String, KeyStore)> {
        self.saved(provider).await.map(|(s, at)| (s.rsplit('\n').next().unwrap_or_default().to_string(), at))
    }

    /// The saved key, to send to `base`; empty when there is none. A key goes only
    /// to the server it was saved for: the user can type another address.
    async fn key_for(&self, provider: &str, base: &str) -> Result<(String, KeyStore)> {
        let Some((saved, at)) = self.saved(provider).await else { return Ok((String::new(), KeyStore::None)) };
        let (server, key) = saved.split_once('\n').context("Taricha doesn't know which server your saved key is for. Paste the key again")?;
        let here = ai_client::server_of(base);
        anyhow::ensure!(server == here, "Your saved key is for {server}. Paste the key for {here}, or click Forget saved key");
        Ok((key.to_string(), at))
    }

    /// Keep a pasted key: in the keychain if it works, otherwise in memory only.
    async fn keep_key(&self, provider: &str, base: &str, key: &str) -> KeyStore {
        let saved = format!("{}\n{key}", ai_client::server_of(base));
        if self.vault.set_key(provider, &saved).is_ok() {
            self.session_keys.lock().await.remove(provider);
            KeyStore::Keychain
        } else {
            self.session_keys.lock().await.insert(provider.to_string(), saved);
            KeyStore::Session
        }
    }

    /// Whether a key is saved for this provider, and where.
    pub async fn key_status(&self, provider: &str) -> KeyStore {
        self.stored_key(provider).await.map_or(KeyStore::None, |(_, at)| at)
    }

    /// Remove a provider's key from the keychain and from memory.
    pub async fn forget_key(&self, provider: &str) -> Result<()> {
        self.session_keys.lock().await.remove(provider);
        let deleted = self.vault.delete_key(provider);
        // Without a key there is nothing to delete; one that stays must be said.
        if self.vault.get_key(provider).is_ok() {
            deleted?;
        }
        let mut chosen = self.chosen.lock().await;
        if chosen.as_ref().is_some_and(|(_, s)| s.provider == provider) {
            *chosen = None;
        }
        Ok(())
    }

    /// Choose the provider and model the assistant uses. A pasted key is kept
    /// (keychain, or memory if the keychain is unavailable); an empty key reuses
    /// the one already saved for this provider and server.
    pub async fn set_settings(&self, settings: Settings) -> Result<KeyStore> {
        let base = ai_client::normalize_base(settings.base_url.as_deref().unwrap_or_default());
        if base.is_empty() {
            anyhow::bail!("enter the server address");
        }
        if settings.model.trim().is_empty() {
            anyhow::bail!("choose a model");
        }
        let pasted = settings.api_key.trim().to_string();
        if !pasted.is_empty() {
            ai_client::check_key_goes_safely(&base)?;
        }
        let (key, store) = if !pasted.is_empty() {
            let store = self.keep_key(&settings.provider, &base, &pasted).await;
            (pasted, store)
        } else {
            self.key_for(&settings.provider, &base).await?
        };
        if settings.provider == "local" {
            warm_up(base.clone(), settings.model.clone());
        }
        let provider: Arc<dyn AiProvider> = Arc::new(OpenAiCompatible::new(base.clone(), key));
        // The key itself is not kept in Settings.
        *self.chosen.lock().await = Some((provider, Settings { base_url: Some(base), api_key: String::new(), ..settings }));
        Ok(store)
    }

    /// Load the local model in use again: a server drops one after some minutes
    /// without a question, and loading it takes longer than the answer.
    pub async fn warm_model(&self) {
        if let Some((_, s)) = self.chosen.lock().await.as_ref().filter(|(_, s)| s.provider == "local") {
            warm_up(s.base_url.clone().unwrap_or_default(), s.model.clone());
        }
    }

    /// Let a local model read its instructions while the user still types. A
    /// question that goes on from there is answered seconds sooner. Gives back
    /// what the model said, which has to stay in the conversation for that.
    pub async fn agent_warm(&self, system: String, ready: String) -> Option<String> {
        let (provider, s) = self.chosen.lock().await.clone().filter(|(_, s)| s.provider == "local")?;
        let say = |role: &str, content: String| ChatMessage { role: role.into(), content: content.into() };
        let req = CompletionRequest {
            model: s.model,
            messages: vec![say("system", system), say("user", ready)],
            temperature: Some(0.0),
            max_tokens: Some(1),
            stream: false,
            reasoning_effort: Some("none".into()),
        };
        let done = tokio::time::timeout(std::time::Duration::from_secs(120), provider.complete(req)).await.ok()?.ok()?;
        Some(done.content).filter(|c| !c.is_empty())
    }

    /// When the local model in use can't skip its thinking: one that can, or "".
    pub async fn quicker_model(&self) -> Option<String> {
        let (provider, settings) = self.chosen.lock().await.clone().filter(|(_, s)| s.provider == "local")?;
        provider.quicker(&settings.model).await
    }

    /// Model servers running on this computer (Ollama, LM Studio, ...).
    /// Ports and folders are read on a worker thread; the ports are then asked
    /// for models all at once. Takes a few seconds.
    pub async fn scan_local_models(&self) -> ScanResult {
        // Search the disk while the ports are asked; drop apps that turned out to be running.
        let on_disk = tokio::task::spawn_blocking(discover::installed_models);
        let ports = tokio::task::spawn_blocking(|| {
            let windows_host = wsl_windows_host();
            (discover::scan_targets(windows_host.as_deref()), windows_host.is_some())
        });
        let (targets, wsl_nat) = ports.await.unwrap_or_default();
        let servers = ai_client::scan_local(&targets).await;
        let installed = on_disk
            .await
            .unwrap_or_default()
            .into_iter()
            .filter(|i| !servers.iter().any(|s| s.name.eq_ignore_ascii_case(&i.app)))
            .collect();
        ScanResult { servers, installed, wsl_nat }
    }

    /// Models a server offers. Uses the pasted key, or the provider's saved key.
    pub async fn list_models(&self, provider: &str, base_url: &str, api_key: &str) -> Result<Vec<String>> {
        let key = match api_key.trim() {
            "" => self.key_for(provider, base_url).await?.0,
            k => k.to_string(),
        };
        ai_client::list_models(base_url, &key).await
    }

    /// The provider and the request for it. Holds no lock afterwards, so one
    /// slow model start doesn't keep other sessions or the settings waiting.
    async fn prepare(&self, req: ChatRequest, stream: bool) -> Result<(Arc<dyn AiProvider>, CompletionRequest)> {
        let (provider, settings) = self.chosen.lock().await.clone().context("no provider configured")?;
        let completion = CompletionRequest {
            reasoning_effort: reasoning_effort(&settings, req.think),
            model: settings.model,
            messages: req.messages,
            temperature: req.temperature,
            max_tokens: req.max_tokens,
            stream,
        };
        Ok((provider, completion))
    }

    /// Stream a chat response, yielding chunks.
    pub async fn stream(
        &self,
        req: ChatRequest,
    ) -> Result<Pin<Box<dyn Stream<Item = Result<ai_client::ChatChunk>> + Send>>> {
        let (provider, completion) = self.prepare(req, true).await?;
        provider.stream(completion).await
    }

    /// Every tool known to the workspace, in the order of `KNOWN_TOOLS`.
    pub async fn get_tools(&self) -> Vec<ToolState> {
        let ws = self.workspace.lock().await;
        let mut tools: Vec<ToolState> = ws.get_tools().into_iter().cloned().collect();
        for t in &mut tools {
            if let Some(live) = self.hub.live(&t.id) {
                t.live = true;
                t.version = Some(live.tool_version);
            }
        }
        tools.sort_by_cached_key(|t| KNOWN_TOOLS.iter().position(|(k, _)| *k == t.id));
        tools
    }

    /// Set the display mode of one tool.
    pub async fn set_display_mode(&self, tool_id: String, mode: DisplayMode) -> Result<()> {
        let mut ws = self.workspace.lock().await;
        let action = format!("set_display_mode({mode})");
        let outcome = ws.set_display_mode(&tool_id, mode);
        record(&mut ws, &tool_id, &action, &outcome);
        outcome
    }

    /// Connect a tool, after checking it is really there: a live tool must
    /// be installed (its add-on links once it is open), a program must be on PATH, a library must import.
    /// File-based tools connect at once: Taricha works with their files.
    pub async fn connect_tool(&self, tool_id: String) -> Result<()> {
        let checked = self.reachable(&tool_id).await;
        let mut ws = self.workspace.lock().await;
        let outcome = checked.and_then(|detail| {
            ws.set_connected(&tool_id, true)?;
            ws.update_tool(&tool_id, |t| t.detail = detail)
        });
        record(&mut ws, &tool_id, "connect", &outcome);
        outcome
    }

    /// Live tools link through the hub: say why they can't when it is down.
    fn hub_runs(&self, name: &str) -> Result<()> {
        let hub = self.hub.status();
        anyhow::ensure!(hub.running, "The bridge hub isn't running, so {name} can't link: {}", hub.error.as_deref().unwrap_or("it hasn't started"));
        Ok(())
    }

    /// Whether Taricha can reach a tool now, with a note on how.
    async fn reachable(&self, tool_id: &str) -> Result<Option<String>> {
        let name = tool_name(tool_id);
        match links::link_of(tool_id) {
            links::Link::Live => match self.hub.live(tool_id) {
                Some(live) => Ok(Some(format!("{name} {} is linked", live.tool_version))),
                None => {
                    self.hub_runs(&name)?;
                    let missing = self.workspace.lock().await.get_tool(tool_id).is_some_and(|t| t.found == "missing");
                    anyhow::ensure!(!missing, "{name} wasn't found on this computer. Install it, then click Scan again.");
                    Ok(Some(format!("Click Open to start {name}")))
                }
            },
            links::Link::Program(names) => match locate(tool_id, names).await {
                Some(path) => Ok(Some(path.to_string_lossy().to_string())),
                None => Err(anyhow::anyhow!("{name} isn't installed: Taricha looked for {} on your PATH and in the app's own folder.", names.join(" or "))),
            },
            links::Link::Library(module) => {
                let has = tokio::task::spawn_blocking(move || !found::python_modules(&[module]).is_empty()).await?;
                anyhow::ensure!(has, "{name} isn't installed: Python can't import {module}. Install it with pip install {module}.");
                Ok(Some(format!("Python library {module}")))
            }
            links::Link::Files => Ok(Some(match files::exchange(tool_id) {
                "" => "Pick its files in the Explorer to open them".to_string(),
                kinds => format!("Reads {kinds} from the Explorer"),
            })),
        }
    }

    /// True when the tool's add-on is linked and the user hasn't disconnected it.
    async fn linked(&self, tool_id: &str) -> bool {
        self.hub.live(tool_id).is_some()
            && self.workspace.lock().await.get_tool(tool_id).is_some_and(|t| t.connected)
    }

    /// Look for every bridge app on this computer and remember what was found.
    pub async fn scan_tools(&self) -> Vec<found::ToolFound> {
        let ids: Vec<&'static str> = KNOWN_TOOLS.iter().map(|(id, _)| *id).collect();
        let results = tokio::task::spawn_blocking(move || found::scan(&ids)).await.unwrap_or_default();
        files::forget_programs();
        files::remember_programs();
        let mut ws = self.workspace.lock().await;
        for r in &results {
            let kind = serde_json::to_value(r.found).ok().and_then(|v| v.as_str().map(String::from)).unwrap_or_default();
            let at = r.at.clone();
            let _ = ws.update_tool(&r.id, |t| {
                t.found = kind;
                t.found_at = at;
            });
        }
        results
    }

    /// The bridge hub's address, whether it runs, and which tools are linked.
    pub fn hub_status(&self) -> bridge_hub::HubStatus {
        self.hub.status()
    }

    /// Keep the workspace in step with the hub. Returns the event name the
    /// UI should get, if any.
    pub async fn on_hub_event(&self, event: &bridge_hub::HubEvent) -> Option<&'static str> {
        use bridge_hub::HubEvent;
        let mut ws = self.workspace.lock().await;
        match event {
            HubEvent::Linked(live) => {
                // A linked app is only used once the user clicked Connect.
                let connected = ws.get_tool(&live.tool)?.connected;
                let detail = format!("{} {} is linked", tool_name(&live.tool), live.tool_version);
                let _ = ws.update_tool(&live.tool, |t| {
                    t.version = Some(live.tool_version.clone());
                    t.detail = Some(detail);
                });
                if !connected {
                    return Some("tool-state-changed");
                }
                record(&mut ws, &live.tool, "linked", &Ok(()));
                Some("tool-connected")
            }
            HubEvent::Unlinked(tool) => {
                // The user's Connect stays: the app links again when it opens.
                let connected = ws.get_tool(tool)?.connected;
                let _ = ws.update_tool(tool, |t| t.detail = Some(format!("Click Open to start {}", tool_name(tool))));
                if connected {
                    record(&mut ws, tool, "closed", &Ok(()));
                }
                Some("tool-state-changed")
            }
            HubEvent::Started(_) | HubEvent::Failed(_) => Some("tool-state-changed"),
        }
    }

    /// Mark a tool disconnected.
    pub async fn disconnect_tool(&self, tool_id: String) -> Result<()> {
        let mut ws = self.workspace.lock().await;
        let outcome = ws.set_connected(&tool_id, false);
        record(&mut ws, &tool_id, "disconnect", &outcome);
        self.connections.stop_for(&tool_id);
        outcome
    }

    /// What is in a file and what can be done with it.
    pub async fn file_info(&self, path: String) -> Result<files::FileInfo> {
        tokio::task::spawn_blocking(move || files::info(path.as_ref())).await?
    }

    /// Run a file in a command-line tool, until it ends or `stop_run`. One at
    /// a time. Only the user's click may lead here, never an AI or a bridge.
    pub async fn run_file(&self, id: usize, path: String) -> Result<files::RunReport> {
        let stop = self.begin_run()?;
        let shown = path.clone();
        let outcome = tokio::task::spawn_blocking(move || files::run(id, path.as_ref(), &stop)).await;
        *lock(&self.running) = None;
        let outcome = outcome.map_err(anyhow::Error::from).and_then(|r| r);
        let mut ws = self.workspace.lock().await;
        let logged = match &outcome {
            Ok(r) if r.ok => Ok(()),
            Ok(r) => Err(anyhow::anyhow!("{} {}", shown, r.outcome)),
            Err(e) => Err(anyhow::anyhow!("{e:#}")),
        };
        record(&mut ws, outcome.as_ref().map(|r| r.tool).unwrap_or("studio"), "run file", &logged);
        outcome
    }

    /// Whether the user connected this app: only then formulas go in or out.
    async fn is_connected(&self, tool: &str) -> Result<()> {
        let connected = self.workspace.lock().await.get_tool(tool).is_some_and(|t| t.connected);
        anyhow::ensure!(connected, "Connect {} first, in Bridges", tool_name(tool));
        Ok(())
    }

    pub async fn formulas_send(&self, tool: String, text: String, t: f64) -> Result<formulas::Sent> {
        self.is_connected(&tool).await?;
        formulas::send(&self.hub, &tool, &text, t).await
    }

    pub async fn formulas_example(&self, tool: String) -> Result<()> {
        self.is_connected(&tool).await?;
        formulas::example(&self.hub, &tool).await
    }

    pub async fn formulas_read(&self, tool: String, text: String, t: f64) -> Result<formulas::Read> {
        self.is_connected(&tool).await?;
        formulas::read(&self.hub, &tool, &text, t).await
    }

    pub async fn formulas_own(&self, tool: String) -> Result<formulas::Own> {
        self.is_connected(&tool).await?;
        formulas::own_of(&self.hub, &tool).await
    }

    pub async fn formulas_give(&self, tool: String, text: String, names: Vec<String>) -> Result<()> {
        self.is_connected(&tool).await?;
        formulas::give_back(&self.hub, &tool, &text, &names).await?;
        self.connections.look_now();
        Ok(())
    }

    pub async fn part_measure(&self, tool: String) -> Result<serde_json::Value> {
        self.is_connected(&tool).await?;
        formulas::measure(&self.hub, &tool).await
    }

    pub async fn part_material(&self, tool: String, material: String) -> Result<u64> {
        self.is_connected(&tool).await?;
        let outcome = formulas::dress(&self.hub, &tool, &material).await;
        record(&mut *self.workspace.lock().await, &tool, "give a part a material", &outcome);
        outcome
    }

    /// Run the formulas in another program, on the user's click. Stop ends it.
    pub async fn formulas_test(&self, tool: String, text: String, t: f64) -> Result<Vec<formulas::Tested>> {
        let stop = self.begin_run()?;
        let id = tool.clone();
        let outcome = tokio::task::spawn_blocking(move || formulas::test(&id, &text, t, &stop)).await;
        *lock(&self.running) = None;
        let outcome = outcome.map_err(anyhow::Error::from).and_then(|r| r);
        record(&mut *self.workspace.lock().await, &tool, "test formulas", &outcome);
        outcome
    }

    fn begin_run(&self) -> Result<Arc<AtomicBool>> {
        let mut running = lock(&self.running);
        anyhow::ensure!(running.is_none(), "Another file is still running. Stop it or wait for it to finish.");
        let stop = Arc::new(AtomicBool::new(false));
        *running = Some(stop.clone());
        Ok(stop)
    }

    /// Start a connection, on the user's click only. Its apps must be connected.
    pub async fn start_connection(&self, id: String) -> Result<()> {
        let c = self.connections.get(&id)?;
        for tool in connect::live_tools(&c) {
            let connected = self.workspace.lock().await.get_tool(&tool).is_some_and(|t| t.connected);
            anyhow::ensure!(connected, "Connect {} first, in Bridges", tool_name(&tool));
        }
        let to = c.to.clone();
        tokio::task::spawn_blocking(move || addons::refresh(&to));
        let outcome = self.connections.start(&id);
        record(&mut *self.workspace.lock().await, &c.to, "start connection", &outcome);
        outcome
    }

    pub async fn stop_connection(&self, id: String) -> Result<()> {
        let c = self.connections.get(&id)?;
        self.connections.stop(&id);
        record(&mut *self.workspace.lock().await, &c.to, "stop connection", &Ok(()));
        Ok(())
    }

    /// Show a connection's own file in VS Code, on the user's click. (Other
    /// apps open their files themselves; opening a script could run it.)
    pub async fn show_connection_file(&self, id: String) -> Result<()> {
        let c = self.connections.get(&id)?;
        anyhow::ensure!(c.from == "vscode" && !c.file.is_empty(), "this connection has no file to show in VS Code");
        tokio::task::spawn_blocking(move || launch::open("vscode", &tool_name("vscode"), Some(c.file.as_ref()), None, false)).await??;
        Ok(())
    }

    /// The file open in an app that is linked, to fill in a new connection.
    pub async fn open_file_of(&self, tool_id: String) -> Option<String> {
        if !self.linked(&tool_id).await {
            return None;
        }
        let state = self.hub.call(&tool_id, "get_state", serde_json::json!({}), READ_TIMEOUT).await.ok()?;
        let path = connect::own_path(state["file"].as_str()?);
        // On another computer: only looking would already send the user's name there.
        if path.starts_with(['/', '\\']) && path[1..].starts_with(['/', '\\']) {
            return None;
        }
        std::path::Path::new(&path).is_file().then_some(path)
    }

    /// Open a tool's app, on the user's click. An app with a live link gets the
    /// Taricha's add-on first and links by itself once it is up.
    /// With `another` it is one more window, also when the app is open:
    /// for the view `slot` in the workspace, or outside without one.
    pub async fn open_tool(&self, tool_id: String, another: bool, slot: Option<u32>) -> Result<launch::Opened> {
        let live = links::link_of(&tool_id) == links::Link::Live;
        if live && !another && self.hub.live(&tool_id).is_some() {
            // Already open: bring its window to the front where that works.
            // Without a window any more, it is started again.
            if !screens::supported() || self.focus_tool(tool_id.clone(), slot.unwrap_or(1), 0).await.unwrap_or(true) {
                return Ok(launch::Opened { help: None });
            }
        }
        let (id, name) = (tool_id.clone(), tool_name(&tool_id));
        let ready = if live { self.hub_runs(&name) } else { Ok(()) };
        let outcome = if let Err(e) = ready {
            Err(e)
        } else {
            let outside = another && slot.is_none();
            let screens = (tool_id == "blender" && !outside && screens::supported() && self.shown(&tool_id).await.is_ok()).then(|| self.screens.clone());
            tokio::task::spawn_blocking(move || {
                let spot = screens.and_then(|s| s.spot(&id, slot.unwrap_or(1)));
                launch::open(&id, &name, None, spot, another)
            })
            .await?
        };
        record(&mut *self.workspace.lock().await, &tool_id, "open", &outcome);
        outcome
    }

    /// The user connected the tool and took it out of Outside: windows and
    /// pictures are only ever taken with both.
    async fn shown(&self, tool_id: &str) -> Result<()> {
        let ws = self.workspace.lock().await;
        let tool = ws.get_tool(tool_id).context("tool not found")?;
        anyhow::ensure!(tool.connected && tool.display_mode != DisplayMode::Outside, "{} isn't shown in Taricha", tool.name);
        Ok(())
    }

    /// Where windows can't be shown: a picture of the work from the add-on.
    pub async fn view_tool(&self, tool_id: String) -> Result<serde_json::Value> {
        self.shown(&tool_id).await?;
        self.hub.call(&tool_id, "get_view", serde_json::json!({}), READ_TIMEOUT).await
    }

    /// A picture of the app's window, as its view in the workspace shows it.
    pub async fn shot_tool(&self, tool_id: String, slot: u32, again: bool, parts: bool) -> Result<screens::Shot> {
        self.shown(&tool_id).await?;
        let screens = self.screens.clone();
        tokio::task::spawn_blocking(move || screens.shot(&tool_id, slot, again, parts)).await?
    }

    /// Fit these tools' windows to their views; all others go back.
    pub async fn place_tools(&self, page: screens::Page, places: Vec<screens::Place>) -> Result<Vec<String>> {
        // A tool that was just disconnected or put Outside must not hold up
        // the others: it only counts as closed.
        let (mut asked, mut inside) = (Vec::new(), Vec::new());
        for p in places {
            let shown = self.shown(&p.tool).await.is_ok();
            asked.push(shown);
            if shown {
                inside.push(p);
            }
        }
        let screens = self.screens.clone();
        let mut states = tokio::task::spawn_blocking(move || screens.place(&page, &inside)).await??.into_iter();
        Ok(asked.into_iter().map(|shown| if shown { states.next() } else { None }.unwrap_or_else(|| "closed".into())).collect())
    }

    /// The app's own icon for the taskbar; None when there is none to read.
    pub async fn tool_icon(&self, tool_id: String) -> Result<Option<String>> {
        let screens = self.screens.clone();
        tokio::task::spawn_blocking(move || screens.icon(&tool_id)).await?
    }

    /// Bring a connected app's window to the front, on the user's click.
    pub async fn focus_tool(&self, tool_id: String, slot: u32, window: i64) -> Result<bool> {
        let connected = self.workspace.lock().await.get_tool(&tool_id).is_some_and(|t| t.connected);
        anyhow::ensure!(connected, "{} isn't connected", tool_name(&tool_id));
        let screens = self.screens.clone();
        tokio::task::spawn_blocking(move || screens.focus(&tool_id, slot, window)).await?
    }

    /// The windows of the connected apps that are on the desktop, for the user
    /// to put inside. Only their titles are read.
    pub async fn outside_windows(&self, page: screens::Page) -> Result<Vec<screens::Guest>> {
        let tools: Vec<String> = self.get_tools().await.into_iter().filter(|t| t.connected).map(|t| t.id).collect();
        let screens = self.screens.clone();
        tokio::task::spawn_blocking(move || screens.outside(&page, &tools)).await?
    }

    /// Get the window helpers ready in the background.
    pub async fn warm_screens(&self) {
        let screens = self.screens.clone();
        let _ = tokio::task::spawn_blocking(move || screens.warm()).await;
    }

    /// Tell the page when the window of an app shown in Taricha changes.
    pub fn on_screens_change(&self, f: impl Fn(Option<screens::Guest>) + Send + Sync + 'static) {
        self.screens.on_change(f);
    }

    /// Taricha is closing: put moved windows back.
    pub fn close_screens(&self) {
        self.screens.close();
    }

    /// End the running file, with everything it started.
    pub fn stop_run(&self) {
        if let Some(stop) = lock(&self.running).as_ref() {
            stop.store(true, Ordering::Relaxed);
        }
    }

    pub fn is_running(&self) -> bool {
        lock(&self.running).is_some()
    }

    /// Open a document in the app the system uses for it.
    pub async fn open_file(&self, path: String) -> Result<&'static str> {
        tokio::task::spawn_blocking(move || files::open(path.as_ref())).await?
    }

    /// Activity log entries, oldest first.
    pub async fn get_activity_log(&self) -> Vec<String> {
        self.workspace.lock().await.get_activity_log()
    }

    /// Empty the activity log.
    pub async fn clear_activity_log(&self) {
        self.workspace.lock().await.clear_activity_log()
    }
}

impl Default for Core {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests;
