//! Finding local AI models anywhere on this computer:
//! - every TCP port a program listens on, asked for a model list by `ai_client::scan_local`;
//! - model apps and files on disk that aren't running (Ollama, LM Studio, Jan,
//!   GPT4All, the Hugging Face cache, loose .gguf files).
//!
//! Read-only: lists names, never opens model files or starts programs.

use ai_client::{ScanTarget, KNOWN_PORTS};
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

/// Ports never worth asking: the bridge hub, and the OS's own services below 1024.
const SKIP_BELOW: u16 = 1024;
const HUB_PORT: u16 = 8765;
/// Upper bound on ports asked in one scan, so a busy machine still scans in seconds.
const MAX_TARGETS: usize = 400;

/// A listening TCP port and, when known, the program behind it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listener {
    pub port: u16,
    /// Bound to every interface (0.0.0.0 / ::), so reachable from WSL over NAT too.
    pub any_iface: bool,
    pub program: Option<String>,
}

/// Models found on disk for an app that isn't serving them right now.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct InstalledModels {
    pub app: String,
    pub path: String,
    pub models: Vec<String>,
    /// What to do so the studio can use them.
    pub hint: String,
}

pub fn in_wsl() -> bool {
    std::env::var_os("WSL_DISTRO_NAME").is_some()
        || std::fs::read_to_string("/proc/version").is_ok_and(|v| v.to_lowercase().contains("microsoft"))
}

/// Run a program (argv only, no shell) and return its stdout, or "" on any failure.
fn run(program: &str, args: &[&str]) -> String {
    crate::quiet(program)
        .args(args)
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
        .unwrap_or_default()
}

/*──────────────── Listening ports ────────────────*/

/// `netstat -ano -p tcp` (Windows): "TCP  127.0.0.1:11434  0.0.0.0:0  LISTENING  8232".
/// The state is in the system's language; only a listening port has no other end (port 0).
pub fn parse_netstat(text: &str) -> Vec<(u16, bool, u32)> {
    text.lines()
        .filter_map(|line| {
            let cols: Vec<&str> = line.split_whitespace().collect();
            if cols.len() < 5 || !cols[0].eq_ignore_ascii_case("TCP") || !cols[2].ends_with(":0") {
                return None;
            }
            let (addr, port) = cols[1].rsplit_once(':')?;
            Some((port.parse().ok()?, addr == "0.0.0.0" || addr == "[::]", cols[4].parse().ok()?))
        })
        .collect()
}

/// `tasklist /fo csv /nh`: "\"ollama.exe\",\"8232\",..." -> pid -> "ollama".
pub fn parse_tasklist(text: &str) -> HashMap<u32, String> {
    text.lines()
        .filter_map(|line| {
            let mut cols = line.split("\",\"");
            let name = cols.next()?.trim_start_matches('"');
            let pid = cols.next()?.parse().ok()?;
            Some((pid, name.trim_end_matches(".exe").trim_end_matches(".EXE").to_string()))
        })
        .collect()
}

/// /proc/net/tcp and tcp6 (Linux): state 0A is LISTEN; addresses are hex.
pub fn parse_proc_net_tcp(text: &str) -> Vec<(u16, bool, u64)> {
    text.lines()
        .skip(1)
        .filter_map(|line| {
            let cols: Vec<&str> = line.split_whitespace().collect();
            if cols.get(3) != Some(&"0A") {
                return None;
            }
            let (addr, port) = cols.get(1)?.split_once(':')?;
            let any = addr.chars().all(|c| c == '0');
            Some((u16::from_str_radix(port, 16).ok()?, any, cols.get(9)?.parse().ok()?))
        })
        .collect()
}

/// `lsof -nP -iTCP -sTCP:LISTEN` (macOS): "ollama 812 me 3u IPv4 ... TCP 127.0.0.1:11434 (LISTEN)".
pub fn parse_lsof(text: &str) -> Vec<Listener> {
    text.lines()
        .skip(1)
        .filter_map(|line| {
            let cols: Vec<&str> = line.split_whitespace().collect();
            let addr = cols.iter().rev().find(|c| c.contains(':'))?;
            let (host, port) = addr.rsplit_once(':')?;
            Some(Listener { port: port.parse().ok()?, any_iface: host == "*", program: cols.first().map(|s| s.to_string()) })
        })
        .collect()
}

/// Socket inode -> program name, from /proc/<pid>/fd (only our own processes are readable).
fn linux_socket_owners() -> HashMap<u64, String> {
    let mut owners = HashMap::new();
    let Ok(procs) = std::fs::read_dir("/proc") else { return owners };
    for p in procs.flatten() {
        let pid = p.file_name();
        if !pid.to_string_lossy().chars().all(|c| c.is_ascii_digit()) {
            continue;
        }
        let comm = std::fs::read_to_string(p.path().join("comm")).unwrap_or_default().trim().to_string();
        let Ok(fds) = std::fs::read_dir(p.path().join("fd")) else { continue };
        for fd in fds.flatten() {
            if let Ok(link) = std::fs::read_link(fd.path()) {
                let link = link.to_string_lossy();
                if let Some(inode) = link.strip_prefix("socket:[").and_then(|s| s.strip_suffix(']')) {
                    if let Ok(inode) = inode.parse() {
                        owners.insert(inode, comm.clone());
                    }
                }
            }
        }
    }
    owners
}

fn linux_listeners() -> Vec<Listener> {
    let owners = linux_socket_owners();
    ["/proc/net/tcp", "/proc/net/tcp6"]
        .iter()
        .flat_map(|f| parse_proc_net_tcp(&std::fs::read_to_string(f).unwrap_or_default()))
        .map(|(port, any_iface, inode)| Listener { port, any_iface, program: owners.get(&inode).cloned() })
        .collect()
}

/// Windows listeners via netstat + tasklist. Works natively and, through WSL
/// interop (netstat.exe), from inside WSL.
fn windows_listeners(exe: &str) -> Vec<Listener> {
    let (names, ports) = std::thread::scope(|s| {
        let names = s.spawn(|| parse_tasklist(&run(&format!("tasklist{exe}"), &["/fo", "csv", "/nh"])));
        let ports = parse_netstat(&run(&format!("netstat{exe}"), &["-ano", "-p", "tcp"]));
        (names.join().unwrap_or_default(), ports)
    });
    ports
        .into_iter()
        .map(|(port, any_iface, pid)| Listener { port, any_iface, program: names.get(&pid).cloned() })
        .collect()
}

/// Every host:port worth asking for models on this machine.
/// `windows_host` is the Windows side as seen from WSL over NAT (None when mirrored or not WSL).
pub fn scan_targets(windows_host: Option<&str>) -> Vec<ScanTarget> {
    let mut targets: Vec<ScanTarget> = Vec::new();
    let mut seen = HashSet::new();
    let mut add = |host: &str, l: &Listener| {
        if l.port < SKIP_BELOW || l.port == HUB_PORT || !seen.insert((host.to_string(), l.port)) {
            return;
        }
        targets.push(ScanTarget { host: host.to_string(), port: l.port, label: l.program.clone() });
    };

    // Default ports first, so they're asked even if listing ports fails.
    for (port, _) in KNOWN_PORTS {
        add("127.0.0.1", &Listener { port: *port, any_iface: false, program: None });
    }
    if cfg!(target_os = "windows") {
        windows_listeners("").iter().for_each(|l| add("127.0.0.1", l));
    } else if cfg!(target_os = "macos") {
        parse_lsof(&run("lsof", &["-nP", "-iTCP", "-sTCP:LISTEN"])).iter().for_each(|l| add("127.0.0.1", l));
    } else {
        linux_listeners().iter().for_each(|l| add("127.0.0.1", l));
        if in_wsl() {
            // Windows programs: on localhost with mirrored networking, on the
            // Windows host over NAT (then only those bound to every interface).
            for l in windows_listeners(".exe") {
                match windows_host {
                    Some(host) if l.any_iface => add(host, &l),
                    Some(_) => {}
                    None => add("127.0.0.1", &l),
                }
            }
        }
    }
    targets.truncate(MAX_TARGETS);
    targets
}

/*──────────────── Model apps and files on disk ────────────────*/

/// Home folders to look in: ours, plus the Windows user folders under WSL.
pub(crate) fn homes() -> Vec<PathBuf> {
    let mut homes: Vec<PathBuf> = crate::home_dir().map(PathBuf::from).into_iter().collect();
    if in_wsl() {
        if let Ok(users) = std::fs::read_dir("/mnt/c/Users") {
            for u in users.flatten() {
                let skip = ["Public", "Default", "Default User", "All Users", "WsiAccount"];
                if !skip.contains(&u.file_name().to_string_lossy().as_ref()) && u.path().join("AppData").is_dir() {
                    homes.push(u.path());
                }
            }
        }
    }
    homes
}

/// .gguf files under `dir`, at most `depth` folders down, as paths relative to `dir`.
fn gguf_files(dir: &Path, depth: usize) -> Vec<String> {
    fn walk(dir: &Path, depth: usize, out: &mut Vec<String>, root: &Path) {
        if out.len() >= 200 {
            return;
        }
        for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let (path, name) = (e.path(), e.file_name().to_string_lossy().to_lowercase());
            let Ok(kind) = e.file_type() else { continue };
            if name.starts_with('.') {
                continue;
            }
            if kind.is_dir() && depth > 0 {
                walk(&path, depth - 1, out, root);
            } else if name.ends_with(".gguf") && (kind.is_file() || path.is_file()) {
                out.push(path.strip_prefix(root).unwrap_or(&path).to_string_lossy().replace('\\', "/"));
            }
        }
    }
    let mut out = Vec::new();
    walk(dir, depth, &mut out, dir);
    out
}

/// Ollama keeps one manifest per model: manifests/<registry>/<namespace>/<name>/<tag>.
pub fn ollama_models(models_dir: &Path) -> Vec<String> {
    let mut out = Vec::new();
    let Ok(registries) = std::fs::read_dir(models_dir.join("manifests")) else { return out };
    for reg in registries.flatten() {
        for ns in std::fs::read_dir(reg.path()).into_iter().flatten().flatten() {
            for model in std::fs::read_dir(ns.path()).into_iter().flatten().flatten() {
                for tag in std::fs::read_dir(model.path()).into_iter().flatten().flatten() {
                    let ns_name = ns.file_name().to_string_lossy().to_string();
                    let prefix = if ns_name == "library" { String::new() } else { format!("{ns_name}/") };
                    out.push(format!("{prefix}{}:{}", model.file_name().to_string_lossy(), tag.file_name().to_string_lossy()));
                }
            }
        }
    }
    out.sort();
    out
}

/// Hugging Face cache folders "models--org--name" that hold .gguf files.
fn hf_gguf_repos(hub: &Path) -> Vec<String> {
    let mut out = Vec::new();
    for e in std::fs::read_dir(hub).into_iter().flatten().flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        let Some(repo) = name.strip_prefix("models--") else { continue };
        if !gguf_files(&e.path(), 4).is_empty() {
            out.push(repo.replacen("--", "/", 1));
        }
    }
    out.sort();
    out
}

/// Model apps and files on disk, by app and folder.
pub fn installed_models() -> Vec<InstalledModels> {
    let mut places: Vec<(&str, PathBuf, &str)> = Vec::new();
    for home in homes() {
        let mut add = |app, hint, dirs: &[&str]| places.extend(dirs.iter().map(|d| (app, home.join(d), hint)));
        // An absolute OLLAMA_MODELS takes the place of the home folder.
        let ollama = std::env::var("OLLAMA_MODELS").ok();
        add("Ollama", "Start Ollama, then scan again.", &[ollama.as_deref().unwrap_or(".ollama/models")]);
        add("LM Studio", "In LM Studio, open the Developer tab and start the server, then scan again.", &[".lmstudio/models", ".cache/lm-studio/models"]);
        add("Jan", "In Jan, turn on the local API server, then scan again.", &["jan/models", "AppData/Roaming/Jan/data/models", ".config/Jan/data/models"]);
        add(
            "GPT4All",
            "In GPT4All settings, turn on the local API server, then scan again.",
            &["AppData/Local/nomic.ai/GPT4All", ".local/share/nomic.ai/GPT4All", "Library/Application Support/nomic.ai/GPT4All"],
        );
        add("Hugging Face cache", "Load one in a server such as LM Studio or llama.cpp to use it here.", &[".cache/huggingface/hub"]);
        add("Model files", "Open one in LM Studio, Jan or llama.cpp's server to use it here.", &["Downloads", "Desktop", "Documents", "models"]);
    }
    places.sort();
    places.dedup();
    let read = crate::par_map(places, |(app, dir, hint)| {
        let models = match app {
            "Ollama" => ollama_models(&dir),
            "Hugging Face cache" => hf_gguf_repos(&dir),
            "GPT4All" => gguf_files(&dir, 1),
            _ => gguf_files(&dir, 3),
        };
        InstalledModels { app: app.into(), path: dir.to_string_lossy().to_string(), models, hint: hint.into() }
    });
    read.into_iter().filter(|i| !i.models.is_empty()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_windows_netstat_and_tasklist() {
        let netstat = "\nActive Connections\n\n  Proto  Local Address  Foreign Address  State  PID\n  \
                       TCP    127.0.0.1:11434   0.0.0.0:0   LISTENING   8232\n  \
                       TCP    0.0.0.0:1234      0.0.0.0:0   ABHÖREN     900\n  \
                       TCP    127.0.0.1:50000   127.0.0.1:1 ESTABLISHED 1\n  \
                       TCP    [::]:4891         [::]:0      LISTENING   77\n";
        assert_eq!(parse_netstat(netstat), vec![(11434, false, 8232), (1234, true, 900), (4891, true, 77)]);
        let tasks = parse_tasklist("\"ollama.exe\",\"8232\",\"Console\",\"1\",\"500 K\"\n\"LM Studio.exe\",\"900\",\"Console\",\"1\",\"9 K\"\n");
        assert_eq!(tasks.get(&8232).map(String::as_str), Some("ollama"));
        assert_eq!(tasks.get(&900).map(String::as_str), Some("LM Studio"));
    }

    #[test]
    fn reads_proc_net_tcp_and_lsof() {
        let tcp = "  sl  local_address rem_address   st tx_queue rx_queue tr tm->when retrnsmt   uid  timeout inode\n   \
                   0: 0100007F:2CAA 00000000:0000 0A 00000000:00000000 00:00000000 00000000  1000        0 4242 1\n   \
                   1: 00000000:04D2 00000000:0000 0A 00000000:00000000 00:00000000 00000000  1000        0 4343 1\n   \
                   2: 0100007F:9C40 0100007F:2CAA 01 00000000:00000000 00:00000000 00000000  1000        0 4444 1\n";
        assert_eq!(parse_proc_net_tcp(tcp), vec![(11434, false, 4242), (1234, true, 4343)]);
        let lsof = "COMMAND PID USER FD TYPE DEVICE SIZE/OFF NODE NAME\n\
                    ollama  812 me   3u IPv4 0x1  0t0  TCP 127.0.0.1:11434 (LISTEN)\n\
                    koboldcpp 90 me  5u IPv4 0x2  0t0  TCP *:5001 (LISTEN)\n";
        let l = parse_lsof(lsof);
        assert_eq!(l[0], Listener { port: 11434, any_iface: false, program: Some("ollama".into()) });
        assert_eq!(l[1], Listener { port: 5001, any_iface: true, program: Some("koboldcpp".into()) });
    }

    #[test]
    fn finds_ollama_manifests_and_gguf_files() {
        let root = std::env::temp_dir().join(format!("taricha-discover-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let lib = root.join("ollama/manifests/registry.ollama.ai/library/qwen3");
        std::fs::create_dir_all(&lib).unwrap();
        std::fs::write(lib.join("4b"), "{}").unwrap();
        let user = root.join("ollama/manifests/registry.ollama.ai/someone/coder");
        std::fs::create_dir_all(&user).unwrap();
        std::fs::write(user.join("latest"), "{}").unwrap();
        assert_eq!(ollama_models(&root.join("ollama")), vec!["qwen3:4b", "someone/coder:latest"]);

        let models = root.join("lms/publisher/repo");
        std::fs::create_dir_all(&models).unwrap();
        std::fs::write(models.join("Model-Q4_K_M.gguf"), b"x").unwrap();
        std::fs::write(models.join("notes.txt"), b"x").unwrap();
        assert_eq!(gguf_files(&root.join("lms"), 3), vec!["publisher/repo/Model-Q4_K_M.gguf"]);

        // The Hugging Face cache holds links to files named by their hash.
        #[cfg(unix)]
        {
            let repo = root.join("hub/models--org--name");
            std::fs::create_dir_all(repo.join("snapshots/abc")).unwrap();
            std::fs::create_dir_all(repo.join("blobs")).unwrap();
            std::fs::write(repo.join("blobs/123"), b"x").unwrap();
            std::os::unix::fs::symlink("../../blobs/123", repo.join("snapshots/abc/m.gguf")).unwrap();
            assert_eq!(hf_gguf_repos(&root.join("hub")), ["org/name"]);
        }
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn scan_targets_always_include_default_ports_and_skip_the_hub() {
        let t = scan_targets(None);
        assert!(t.iter().any(|t| t.port == 11434 && t.host == "127.0.0.1"));
        assert!(t.iter().all(|t| t.port != HUB_PORT && t.port >= SKIP_BELOW));
        assert!(t.len() <= MAX_TARGETS);
    }
}
