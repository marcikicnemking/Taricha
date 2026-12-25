//! runner: runs solvers and exporters as child processes.
//! Wraps existing engines (CalculiX, OpenSCAD, slicers, Python); does not rewrite them.
//!
//! No shell (argv only), an explicit working directory, a timeout, a Stop flag
//! and a cap on how much output is kept. Stopping or timing out ends the
//! program and everything it started. This is not a security sandbox: a program
//! has the user's own rights. The caller decides what may run.

use anyhow::{Context, Result};
use std::io::Read;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// How much of stdout and of stderr is kept (the end of it).
const KEEP: usize = 200_000;

/// Why the program ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ended {
    /// By itself.
    Exited,
    /// The Stop flag was set.
    Stopped,
    TimedOut,
}

/// Outcome of running a child process.
#[derive(Debug, Clone)]
pub struct CommandResult {
    pub success: bool,
    pub exit_code: Option<i32>,
    pub ended: Ended,
    pub stdout: String,
    pub stderr: String,
}

/// Run `command` directly (no shell) with `args` in `workdir`, until it exits,
/// `timeout` passes or `stop` becomes true.
pub fn run(command: &Path, args: &[String], workdir: &Path, timeout: Duration, stop: &AtomicBool) -> Result<CommandResult> {
    run_shown(command, args, workdir, timeout, stop, &|_| {})
}

/// The same, and `show` gets what was printed so far a few times a second.
pub fn run_shown(command: &Path, args: &[String], workdir: &Path, timeout: Duration, stop: &AtomicBool, show: &dyn Fn(&str)) -> Result<CommandResult> {
    let mut cmd = Command::new(command);
    cmd.args(args).current_dir(workdir).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    // Python holds back what it prints to a program unless told not to.
    cmd.env("PYTHONUNBUFFERED", "1");
    // And on Windows it can't print every letter to one.
    cmd.env("PYTHONIOENCODING", "utf-8");
    #[cfg(unix)]
    {
        // Its own process group, so Stop reaches the programs it starts.
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let mut child = cmd.spawn().with_context(|| format!("couldn't start {}", command.display()))?;
    let out = drain(child.stdout.take().context("no stdout pipe")?);
    let err = drain(child.stderr.take().context("no stderr pipe")?);

    let deadline = Instant::now() + timeout;
    let (mut next_show, mut shown) = (Instant::now(), 0);
    let printed = || lock(&out.0).total + lock(&err.0).total;
    let (ended, status) = loop {
        if let Some(status) = child.try_wait().context("couldn't wait for the program")? {
            break (Ended::Exited, Some(status));
        }
        let why = if stop.load(Ordering::Relaxed) {
            Ended::Stopped
        } else if Instant::now() >= deadline {
            Ended::TimedOut
        } else {
            if Instant::now() >= next_show {
                let now = printed();
                if now != shown {
                    // The first words at once, then a few times a second.
                    next_show = Instant::now() + Duration::from_millis(300);
                    shown = now;
                    show(&(text(&out.0) + &text(&err.0)));
                }
            }
            std::thread::sleep(Duration::from_millis(5));
            continue;
        };
        kill_tree(&mut child);
        let _ = child.wait();
        break (why, None);
    };
    // A program left running in the background can hold the pipes open, so
    // don't wait for them forever.
    let patience = Instant::now() + Duration::from_secs(2);
    while !(out.1.is_finished() && err.1.is_finished()) && Instant::now() < patience {
        std::thread::sleep(Duration::from_millis(10));
    }
    Ok(CommandResult {
        success: status.map(|s| s.success()).unwrap_or(false),
        exit_code: status.and_then(|s| s.code()),
        ended,
        stdout: text(&out.0),
        stderr: text(&err.0),
    })
}

/// The end of what was printed, and how much it was in all.
#[derive(Default)]
struct Printed {
    end: Vec<u8>,
    total: u64,
}
type Kept = Arc<Mutex<Printed>>;

fn lock(kept: &Kept) -> std::sync::MutexGuard<'_, Printed> {
    kept.lock().unwrap_or_else(|e| e.into_inner())
}

/// Read a pipe on a thread so a chatty program can't block, keeping the end.
fn drain(mut pipe: impl Read + Send + 'static) -> (Kept, std::thread::JoinHandle<()>) {
    let kept: Kept = Arc::default();
    let into = kept.clone();
    let handle = std::thread::spawn(move || {
        let mut chunk = [0u8; 16 * 1024];
        while let Ok(n) = pipe.read(&mut chunk) {
            if n == 0 {
                break;
            }
            let mut kept = lock(&into);
            kept.total += n as u64;
            kept.end.extend_from_slice(&chunk[..n]);
            if kept.end.len() > KEEP * 2 {
                let cut = kept.end.len() - KEEP;
                kept.end.drain(..cut);
            }
        }
    });
    (kept, handle)
}

fn text(kept: &Kept) -> String {
    let kept = lock(kept);
    let from = kept.end.len().saturating_sub(KEEP);
    let s = String::from_utf8_lossy(&kept.end[from..]).to_string();
    if kept.total > (kept.end.len() - from) as u64 { format!("[start of the output left out]\n{s}") } else { s }
}

fn kill_tree(child: &mut Child) {
    #[cfg(unix)]
    // SAFETY: a plain signal call; the group was created for this child.
    unsafe {
        libc::kill(-(child.id() as i32), libc::SIGKILL);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let _ = Command::new("taskkill").args(["/T", "/F", "/PID", &child.id().to_string()]).creation_flags(0x0800_0000).output(); // CREATE_NO_WINDOW
    }
    let _ = child.kill();
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    fn sh(script: &str, timeout: Duration, stop: &AtomicBool) -> Result<CommandResult> {
        run(Path::new("sh"), &["-c".into(), script.into()], Path::new("/tmp"), timeout, stop)
    }

    #[test]
    fn missing_program_errors() {
        let r = run(Path::new("definitely-not-a-binary-12345"), &[], Path::new("/tmp"), Duration::from_secs(5), &AtomicBool::new(false));
        assert!(r.is_err());
    }

    #[test]
    fn output_and_exit_code() {
        let r = sh("echo out; echo err >&2; exit 3", Duration::from_secs(5), &AtomicBool::new(false)).unwrap();
        assert_eq!((r.stdout.trim(), r.stderr.trim(), r.exit_code, r.success), ("out", "err", Some(3), false));
    }

    #[test]
    fn timeout_ends_the_children_too() {
        let t = Instant::now();
        let r = sh("sleep 30 & sleep 30", Duration::from_millis(200), &AtomicBool::new(false)).unwrap();
        assert_eq!(r.ended, Ended::TimedOut);
        // Had the background sleep survived, it would hold the pipe for 2 s.
        assert!(t.elapsed() < Duration::from_millis(1500));
    }

    #[test]
    fn stop_flag_ends_it() {
        let r = sh("sleep 30", Duration::from_secs(30), &AtomicBool::new(true)).unwrap();
        assert_eq!(r.ended, Ended::Stopped);
    }

    #[test]
    fn long_output_keeps_the_end() {
        let r = sh("yes line | head -c 2000000; echo THE_END", Duration::from_secs(20), &AtomicBool::new(false)).unwrap();
        assert!(r.stdout.len() < KEEP + 100 && r.stdout.trim_end().ends_with("THE_END"));
    }
}
