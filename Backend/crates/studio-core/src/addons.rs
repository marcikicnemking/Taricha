//! Puts Taricha's add-on into an app and turns it on, when the user clicks Open.
//!
//! The add-on files are built into Taricha. They go into the app's own
//! add-on folder in the user's home, in a folder (or file) named `taricha_link`.
//! Blender and QGIS are told to turn it on when they start; Krita reads one
//! line in its settings file. Nothing else there is touched.

use crate::{discover, files, found, links};
use anyhow::{Context, Result};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::time::Duration;

/// (path inside the add-on folder, contents)
type AddonFiles = &'static [(&'static str, &'static str)];

macro_rules! bridge {
    ($path:literal) => {
        include_str!(concat!("../../../bridges/", $path))
    };
}

const LIVE: &str = bridge!("shared/taricha_live.py");
/// Runs the code of connections (`connect.rs`) inside the app.
const CODE: &str = bridge!("shared/taricha_code.py");

fn addon_files(tool: &str) -> Option<AddonFiles> {
    Some(match tool {
        "blender" => &[("taricha_link_code.py", CODE), ("taricha_link.py", bridge!("tier1/blender/blender_adapter.py"))],
        "freecad" => &[
            ("taricha_link/InitGui.py", bridge!("tier1/freecad/addon/InitGui.py")),
            ("taricha_link/freecad_adapter.py", bridge!("tier1/freecad/freecad_adapter.py")),
            ("taricha_link/taricha_code.py", CODE),
            ("taricha_link/taricha_live.py", LIVE),
        ],
        "kicad" => &[
            ("taricha_link/__init__.py", bridge!("tier1/kicad/addon/__init__.py")),
            ("taricha_link/kicad_adapter.py", bridge!("tier1/kicad/kicad_adapter.py")),
            ("taricha_link/taricha_code.py", CODE),
            ("taricha_link/taricha_live.py", LIVE),
        ],
        "qgis" => &[
            ("taricha_link/__init__.py", bridge!("tier2/qgis/addon/__init__.py")),
            ("taricha_link/enable.py", bridge!("tier2/qgis/addon/enable.py")),
            ("taricha_link/metadata.txt", bridge!("tier2/qgis/addon/metadata.txt")),
            ("taricha_link/qgis_adapter.py", bridge!("tier2/qgis/qgis_adapter.py")),
            ("taricha_link/taricha_code.py", CODE),
            ("taricha_link/taricha_live.py", LIVE),
        ],
        "krita" => &[
            ("taricha_link.desktop", bridge!("tier2/krita/addon/taricha_link.desktop")),
            ("taricha_link/__init__.py", bridge!("tier2/krita/addon/__init__.py")),
            ("taricha_link/krita_adapter.py", bridge!("tier2/krita/krita_adapter.py")),
            ("taricha_link/taricha_code.py", CODE),
            ("taricha_link/taricha_live.py", LIVE),
        ],
        _ => return None,
    })
}

/// Arguments that make the app turn the add-on on by itself. `windows`: the app
/// is a Windows program started from WSL.
pub fn start_args(tool: &str, windows: bool) -> Vec<String> {
    match tool {
        // default_set keeps it on, so later starts link without Taricha's help.
        "blender" => {
            let mut args: Vec<String> = vec!["--python-expr".into(), "import addon_utils; addon_utils.disable('ucs_link', default_set=True); addon_utils.enable('taricha_link', default_set=True, persistent=True)".into()];
            // The add-on's note that Vulkan fails here: no second try and no
            // error box. After a month it is tried again, for a new driver.
            let month = std::time::Duration::from_secs(30 * 24 * 3600);
            let fails = |t: &PathBuf| std::fs::metadata(t.join("taricha_link_opengl.txt")).and_then(|m| m.modified()).is_ok_and(|at| at.elapsed().map_or(true, |age| age < month));
            if all_targets(tool).iter().any(fails) {
                args.extend(["--gpu-backend".into(), "opengl".into()]);
            }
            args
        }
        "qgis" => {
            let script = all_targets(tool).into_iter().map(|t| t.join("taricha_link/enable.py")).find(|p| p.is_file());
            let show = |p: PathBuf| if windows { files::windows_path(&p) } else { p.to_string_lossy().to_string() };
            script.map(|p| vec!["--code".into(), show(p)]).unwrap_or_default()
        }
        // FreeCAD, KiCad and VS Code load every add-on in their folder.
        _ => vec![],
    }
}

/// The app settings folder each system uses, for one home folder.
struct Home {
    dir: PathBuf,
    /// AppData/Roaming, only where it exists (Windows, or Windows through WSL).
    roaming: Option<PathBuf>,
}

/// The key that lets an add-on tell Taricha from another program on the
/// hub's port. Made once, readable only by the user.
pub fn link_key() -> Result<String> {
    let path = crate::custom::studio_dir().context("no home folder")?.join("link.key");
    if let Ok(key) = std::fs::read_to_string(&path) {
        if key.trim().len() >= 32 {
            return Ok(key.trim().to_string());
        }
    }
    let key = format!("{}{}", uuid::Uuid::new_v4().simple(), uuid::Uuid::new_v4().simple());
    crate::write_private(&path, key.as_bytes()).context("couldn't save the link key")?;
    Ok(key)
}

/// Blocking: copy the add-on for `tool` into every version of the app the user has.
/// Files that are already right are left alone.
pub fn install(tool: &str) -> Result<()> {
    if tool == "vscode" {
        return install_vscode();
    }
    let addon = addon_files(tool).context("This bridge has no add-on")?;
    let targets = all_targets(tool);
    anyhow::ensure!(!targets.is_empty(), "this was its first start. Once it has opened, close it and click Open again.");
    let key = link_key()?;
    let key_name = if tool == "blender" { "taricha_link.key" } else { "taricha_link/link.key" };
    let (mut done, mut failed) = (false, None);
    for t in targets {
        if tool == "blender" {
            crate::moved::old_blender_addon(&t);
        }
        match put(&t, addon).and_then(|_| crate::write_private(&t.join(key_name), key.as_bytes())) {
            Ok(()) => done = true,
            // Another user's folder, or a read-only one.
            Err(e) => failed = Some(e),
        }
    }
    match failed {
        Some(e) if !done => return Err(e),
        _ => {}
    }
    if tool == "krita" {
        for settings in homes().iter().flat_map(krita_settings) {
            enable_in_krita(&settings)?;
        }
    }
    Ok(())
}

/// Blocking: put the newest add-on where Taricha put one before. An app that
/// is open keeps the old one until it is opened again, in whatever way.
pub fn refresh(tool: &str) {
    let Some(addon) = addon_files(tool).filter(|_| tool != "vscode") else { return };
    for t in all_targets(tool) {
        if t.join(addon[0].0).is_file() {
            let _ = put(&t, addon);
        }
    }
}

fn homes() -> Vec<Home> {
    discover::homes().into_iter().map(|dir| Home { roaming: Some(dir.join("AppData/Roaming")).filter(|d| d.is_dir()), dir }).collect()
}

/// `.config` or `.local/share`, and what stands for it in each Flatpak app.
fn linux_dirs(h: &Home, own: &str, flatpak: &str) -> Vec<PathBuf> {
    let apps = std::fs::read_dir(h.dir.join(".var/app")).into_iter().flatten().flatten().map(|e| e.path().join(flatpak));
    [h.dir.join(own)].into_iter().chain(apps).collect()
}

fn all_targets(tool: &str) -> Vec<PathBuf> {
    homes().iter().flat_map(|h| targets(tool, h)).collect()
}

/// Krita's settings files that exist under one home.
fn krita_settings(h: &Home) -> Vec<PathBuf> {
    let linux = linux_dirs(h, ".config", "config").into_iter().map(|d| d.join("kritarc"));
    ["AppData/Local/kritarc", "Library/Preferences/kritarc"].iter().map(|p| h.dir.join(p)).chain(linux).filter(|p| p.is_file()).collect()
}

/// Krita turns a Python plugin on with one line in its [python] section.
fn enable_in_krita(settings: &Path) -> Result<()> {
    let text = std::fs::read_to_string(settings).with_context(|| format!("couldn't read {}", settings.display()))?;
    if let Some(new) = with_krita_line(&text) {
        std::fs::write(settings, new).with_context(|| format!("couldn't write {}", settings.display()))?;
    }
    Ok(())
}

/// The settings with the add-on turned on, or None when it already is.
fn with_krita_line(text: &str) -> Option<String> {
    const LINE: &str = "enable_taricha_link=true";
    let end = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let mut out: Vec<&str> = text.lines().filter(|l| !l.starts_with("enable_taricha_link=")).collect();
    if out.len() < text.lines().count() && text.lines().any(|l| l == LINE) {
        return None;
    }
    match out.iter().position(|l| l.trim() == "[python]") {
        Some(i) => out.insert(i + 1, LINE),
        None => out.extend(["", "[python]", LINE]),
    }
    Some(out.join(end) + end)
}

fn put(target: &Path, addon: &[(&str, &str)]) -> Result<()> {
    for (name, text) in addon {
        let p = target.join(name);
        let dir = p.parent().context("no folder")?;
        std::fs::create_dir_all(dir).with_context(|| format!("couldn't create {}", dir.display()))?;
        if std::fs::read(&p).is_ok_and(|now| now == text.as_bytes()) {
            continue;
        }
        std::fs::write(&p, text).with_context(|| format!("couldn't write {}", p.display()))?;
    }
    Ok(())
}

/// The add-on folders of `tool` under one home. Only for apps that have been
/// opened there: their settings folder exists.
fn targets(tool: &str, h: &Home) -> Vec<PathBuf> {
    let mac = h.dir.join("Library/Application Support");
    let data = |name: &str| linux_dirs(h, ".local/share", "data").into_iter().map(|d| d.join(name)).collect::<Vec<_>>();
    let mut out = Vec::new();
    // Every existing `base/<version>` gets `sub`.
    let each = |out: &mut Vec<PathBuf>, base: PathBuf, sub: &str, keep: fn(&str) -> bool| {
        for e in std::fs::read_dir(base).into_iter().flatten().flatten() {
            if e.path().is_dir() && keep(&e.file_name().to_string_lossy()) {
                out.push(e.path().join(sub));
            }
        }
    };
    let version = |n: &str| n.starts_with(|c: char| c.is_ascii_digit());
    let any = |_: &str| true;
    match tool {
        "blender" => {
            if let Some(r) = &h.roaming {
                each(&mut out, r.join("Blender Foundation/Blender"), "scripts/addons", version);
            }
            each(&mut out, mac.join("Blender"), "scripts/addons", version);
            for d in linux_dirs(h, ".config", "config") {
                each(&mut out, d.join("blender"), "scripts/addons", version);
            }
        }
        "kicad" => {
            for docs in ["Documents", "OneDrive/Documents"] {
                each(&mut out, h.dir.join(docs).join("KiCad"), "scripting/plugins", version);
            }
            for d in data("kicad") {
                each(&mut out, d, "scripting/plugins", version);
            }
        }
        "qgis" => {
            for v in ["QGIS3", "QGIS4"] {
                for base in [h.roaming.as_ref().map(|r| r.join("QGIS")), Some(mac.join("QGIS"))].into_iter().flatten().chain(data("QGIS")) {
                    each(&mut out, base.join(v).join("profiles"), "python/plugins", any);
                }
            }
        }
        "freecad" => {
            for base in [h.roaming.as_ref().map(|r| r.join("FreeCAD")), Some(mac.join("FreeCAD"))].into_iter().flatten().chain(data("FreeCAD")) {
                // FreeCAD 1.1 and later keep one folder per version (v1-1), older ones a single Mod.
                let versioned = |n: &str| n.starts_with('v') && n[1..].starts_with(|c: char| c.is_ascii_digit());
                each(&mut out, base.clone(), "Mod", versioned);
                if base.is_dir() {
                    out.push(base.join("Mod"));
                }
            }
        }
        "krita" => {
            for base in [h.roaming.as_ref().map(|r| r.join("krita")), Some(mac.join("krita"))].into_iter().flatten().chain(data("krita")) {
                if base.is_dir() {
                    out.push(base.join("pykrita"));
                }
            }
        }
        _ => {}
    }
    out
}

/// VS Code only takes packaged extensions: build the package, then let its own
/// command-line tool install it.
fn install_vscode() -> Result<()> {
    let folder = "taricha.taricha-link-0.4.2";
    let there = || discover::homes().into_iter().flat_map(|h| [".vscode", ".vscode-oss"].map(|v| h.join(v).join("extensions").join(folder))).filter(|d| d.is_dir()).collect::<Vec<_>>();
    if there().is_empty() {
        let vsix = write_vsix()?;
        let result = install_vsix(&vsix, &[]);
        let _ = std::fs::remove_file(&vsix);
        result?;
    }
    let key = link_key()?;
    there().iter().try_for_each(|d| crate::write_private(&d.join("link.key"), key.as_bytes()))
}

/// Save the package where VS Code can read it. Under WSL that is the Windows
/// temp folder: VS Code on Windows refuses files on the Linux side.
fn write_vsix() -> Result<PathBuf> {
    let windows = discover::homes().into_iter().map(|h| h.join("AppData/Local/Temp")).filter(|d| cfg!(unix) && d.is_dir());
    let name = format!("taricha-vscode-{}.vsix", std::process::id());
    windows
        // Not the temporary folder that all users of a computer share.
        .chain(crate::custom::studio_dir())
        .map(|d| d.join(&name))
        .find(|p| std::fs::write(p, vsix_bytes()).is_ok())
        .context("couldn't write the add-on package")
}

fn install_vsix(vsix: &Path, extra: &[String]) -> Result<()> {
    // Under WSL and on Windows it is bin/code.cmd in the app's folder. (The
    // `code` WSL finds on PATH would install into VS Code's WSL server.)
    let cmd = found::scan_apps("vscode").map(|d| d.join("bin/code.cmd")).filter(|p| p.is_file());
    let mut args: Vec<String>;
    let program = match &cmd {
        Some(code) => {
            let wsl = cfg!(unix);
            let show = |p: &Path| if wsl { files::windows_path(p) } else { p.to_string_lossy().to_string() };
            args = vec!["/C".into(), "call".into(), show(code), "--install-extension".into(), show(vsix)];
            PathBuf::from(if wsl { "/mnt/c/Windows/System32/cmd.exe" } else { "cmd.exe" })
        }
        None => {
            args = vec!["--install-extension".into(), vsix.to_string_lossy().to_string()];
            links::find_program(&["code", "codium"]).context("Taricha couldn't find VS Code's command-line tool (code)")?
        }
    };
    args.push("--force".into());
    args.extend_from_slice(extra);
    let folder = if cfg!(unix) && cmd.is_some() { PathBuf::from("/mnt/c/Windows") } else { std::env::temp_dir() };
    let r = runner::run(&program, &args, &folder, Duration::from_secs(120), &AtomicBool::new(false))?;
    anyhow::ensure!(r.success, "VS Code didn't take the add-on: {}{}", r.stdout.trim(), r.stderr.trim());
    Ok(())
}

fn vsix_bytes() -> Vec<u8> {
    const MANIFEST: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<PackageManifest Version="2.0.0" xmlns="http://schemas.microsoft.com/developer/vsx-schema/2011">
<Metadata><Identity Language="en-US" Id="taricha-link" Version="0.4.2" Publisher="taricha"/>
<DisplayName>Taricha link</DisplayName><Description>Lets Taricha read what is open in this VS Code.</Description>
<Properties><Property Id="Microsoft.VisualStudio.Code.Engine" Value="^1.80.0"/><Property Id="Microsoft.VisualStudio.Code.ExtensionKind" Value="ui"/></Properties></Metadata>
<Installation><InstallationTarget Id="Microsoft.VisualStudio.Code"/></Installation><Dependencies/>
<Assets><Asset Type="Microsoft.VisualStudio.Code.Manifest" Path="extension/package.json" Addressable="true"/></Assets>
</PackageManifest>"#;
    const TYPES: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension=".json" ContentType="application/json"/><Default Extension=".js" ContentType="application/javascript"/><Default Extension=".vsixmanifest" ContentType="text/xml"/></Types>"#;
    zip_stored(&[
        ("extension.vsixmanifest", MANIFEST),
        ("[Content_Types].xml", TYPES),
        ("extension/package.json", bridge!("tier1/vscode/package.json")),
        ("extension/extension.js", bridge!("tier1/vscode/extension.js")),
    ])
}

/// A zip file without compression.
fn zip_stored(entries: &[(&str, &str)]) -> Vec<u8> {
    let crc32 = |data: &[u8]| {
        !data.iter().fold(!0u32, |crc, b| (0..8).fold(crc ^ *b as u32, |c, _| if c & 1 == 1 { c >> 1 ^ 0xEDB8_8320 } else { c >> 1 }))
    };
    let (mut out, mut index) = (Vec::new(), Vec::new());
    for (name, text) in entries {
        let at = out.len() as u32;
        // Version, flags, method (stored), time, date (1980-01-01), CRC, sizes, name length, extra length.
        let mut meta = Vec::new();
        for v in [20u16, 0, 0, 0, 0x21] {
            meta.extend(v.to_le_bytes());
        }
        for v in [crc32(text.as_bytes()), text.len() as u32, text.len() as u32] {
            meta.extend(v.to_le_bytes());
        }
        meta.extend((name.len() as u16).to_le_bytes());
        meta.extend(0u16.to_le_bytes());
        out.extend(b"PK\x03\x04");
        out.extend(&meta);
        out.extend(name.as_bytes());
        out.extend(text.as_bytes());
        index.extend(b"PK\x01\x02\x14\x00");
        index.extend(&meta);
        index.extend([0u8; 10]); // comment length, disk, attributes
        index.extend(at.to_le_bytes());
        index.extend(name.as_bytes());
    }
    let at = out.len() as u32;
    out.extend(&index);
    out.extend(b"PK\x05\x06\0\0\0\0");
    for _ in 0..2 {
        out.extend((entries.len() as u16).to_le_bytes());
    }
    out.extend((index.len() as u32).to_le_bytes());
    out.extend(at.to_le_bytes());
    out.extend([0u8; 2]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_live_tool_has_an_addon() {
        for (id, _) in crate::KNOWN_TOOLS {
            let live = links::link_of(id) == links::Link::Live;
            assert_eq!(live, addon_files(id).is_some() || *id == "vscode", "{id}");
        }
    }

    #[test]
    fn puts_the_addon_in_each_version() {
        let dir = std::env::temp_dir().join(format!("taricha-addons-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let roaming = dir.join("AppData/Roaming");
        for d in ["Blender Foundation/Blender/5.3", "Blender Foundation/Blender/4.2", "FreeCAD/v1-1", "QGIS/QGIS3/profiles/default", "krita"] {
            std::fs::create_dir_all(roaming.join(d)).unwrap();
        }
        std::fs::create_dir_all(dir.join("Documents/KiCad/9.0")).unwrap();
        let h = Home { dir: dir.clone(), roaming: Some(roaming.clone()) };
        assert_eq!(targets("blender", &h).len(), 2);
        assert_eq!(targets("freecad", &h), [roaming.join("FreeCAD/v1-1/Mod"), roaming.join("FreeCAD/Mod")]);
        assert_eq!(targets("kicad", &h), [dir.join("Documents/KiCad/9.0/scripting/plugins")]);
        assert_eq!(targets("qgis", &h), [roaming.join("QGIS/QGIS3/profiles/default/python/plugins")]);
        for t in targets("krita", &h) {
            put(&t, addon_files("krita").unwrap()).unwrap();
        }
        assert!(roaming.join("krita/pykrita/taricha_link/taricha_live.py").is_file());
        assert!(roaming.join("krita/pykrita/taricha_link.desktop").is_file());
        // Flatpak apps keep their settings in a folder of their own.
        let own = dir.join(".var/app/org.blender.Blender/config/blender/5.3");
        std::fs::create_dir_all(&own).unwrap();
        assert!(targets("blender", &h).contains(&own.join("scripts/addons")));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn turns_the_addon_on_in_krita_settings() {
        let on = with_krita_line("[general]\na=1\n[python]\nenable_x=true\n").unwrap();
        assert_eq!(on, "[general]\na=1\n[python]\nenable_taricha_link=true\nenable_x=true\n");
        assert!(with_krita_line(&on).is_none());
        assert_eq!(with_krita_line("a=1\r\n").unwrap(), "a=1\r\n\r\n[python]\r\nenable_taricha_link=true\r\n");
        assert_eq!(with_krita_line("[python]\nenable_taricha_link=false\n").unwrap(), "[python]\nenable_taricha_link=true\n");
    }

    #[test]
    fn vscode_folder_matches_the_package() {
        let p: serde_json::Value = serde_json::from_str(bridge!("tier1/vscode/package.json")).unwrap();
        assert_eq!(
            format!("{}.{}-{}", p["publisher"].as_str().unwrap(), p["name"].as_str().unwrap(), p["version"].as_str().unwrap()),
            "taricha.taricha-link-0.4.2"
        );
    }

    /// Installs into a throwaway VS Code profile: TARICHA_VSCODE_TEST is a Windows
    /// folder path. Run with --ignored --nocapture.
    #[test]
    #[ignore]
    fn vscode_takes_the_package() {
        let base = std::env::var("TARICHA_VSCODE_TEST").unwrap();
        let vsix = write_vsix().unwrap();
        install_vsix(&vsix, &["--extensions-dir".into(), format!("{base}\\ext"), "--user-data-dir".into(), format!("{base}\\data")]).unwrap();
        std::fs::remove_file(&vsix).unwrap();
    }
}
