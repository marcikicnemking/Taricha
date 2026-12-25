//! Terminal sessions for the bottom panel: the user's own shell in a
//! pseudo-terminal. Only keystrokes the user types reach it; the AI has no
//! command that writes here.

use crate::connect::lock;
use anyhow::{ensure, Context, Result};
use portable_pty::{native_pty_system, Child, CommandBuilder, MasterPty, PtySize};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::path::Path;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{mpsc, Arc, Mutex};

/// Most sessions open at once.
const MAX_SESSIONS: usize = 8;

struct Session {
    master: Box<dyn MasterPty + Send>,
    /// What the user types, written by a thread of its own: a program that
    /// doesn't read its input must not hold up the other terminals, or Close.
    input: mpsc::Sender<Vec<u8>>,
    child: Box<dyn Child + Send + Sync>,
}

#[derive(Default)]
pub struct Terminals {
    sessions: Arc<Mutex<HashMap<u32, Session>>>,
    next: AtomicU32,
}

/// The shell to start: $SHELL on Linux and macOS, PowerShell on Windows.
pub fn default_shell() -> String {
    if cfg!(windows) {
        "powershell.exe".to_string()
    } else {
        std::env::var("SHELL").ok().filter(|s| Path::new(s).exists()).unwrap_or_else(|| "/bin/bash".into())
    }
}

fn size(cols: u16, rows: u16) -> PtySize {
    PtySize { rows: rows.clamp(2, 500), cols: cols.clamp(10, 1000), pixel_width: 0, pixel_height: 0 }
}

impl Terminals {
    /// Start a shell in `cwd` (the home folder when missing). `on_output` gets
    /// (session id, output bytes); an empty slice means the shell ended.
    pub fn open(&self, cwd: Option<&str>, cols: u16, rows: u16, on_output: impl Fn(u32, &[u8]) + Send + 'static) -> Result<(u32, String)> {
        ensure!(lock(&self.sessions).len() < MAX_SESSIONS, "{MAX_SESSIONS} terminals are open already; close one first");
        let pair = native_pty_system().openpty(size(cols, rows)).context("could not open a terminal")?;
        let shell = default_shell();
        let mut cmd = CommandBuilder::new(&shell);
        cmd.env("TERM", "xterm-256color");
        cmd.env("COLORTERM", "truecolor");
        if cfg!(target_os = "macos") {
            // As Terminal does it: the user's PATH is set for login shells only,
            // and an app started from the Dock has no language set.
            cmd.arg("-l");
            if std::env::var_os("LANG").is_none() {
                cmd.env("LANG", "en_US.UTF-8");
            }
        }
        if let Some(dir) = cwd.filter(|d| Path::new(d).is_dir()).map(str::to_string).or_else(crate::home_dir) {
            cmd.cwd(dir);
        }
        let child = pair.slave.spawn_command(cmd).with_context(|| format!("could not start {shell}"))?;
        drop(pair.slave);
        let mut reader = pair.master.try_clone_reader().context("could not read the terminal")?;
        let mut writer = pair.master.take_writer().context("could not write to the terminal")?;

        let id = self.next.fetch_add(1, Ordering::Relaxed) + 1;
        std::thread::spawn(move || {
            let mut buf = [0u8; 8192];
            loop {
                match reader.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => on_output(id, &buf[..n]),
                }
            }
            on_output(id, &[]);
        });
        let (input, typed) = mpsc::channel::<Vec<u8>>();
        std::thread::spawn(move || {
            for data in typed {
                if writer.write_all(&data).and_then(|()| writer.flush()).is_err() {
                    break;
                }
            }
        });
        lock(&self.sessions).insert(id, Session { master: pair.master, input, child });
        // Windows keeps the output open after the shell ended, until its
        // console is closed too: that is what dropping the session does.
        if cfg!(windows) {
            let sessions = self.sessions.clone();
            std::thread::spawn(move || loop {
                std::thread::sleep(std::time::Duration::from_millis(250));
                let mut open = lock(&sessions);
                let Some(s) = open.get_mut(&id) else { break };
                if !matches!(s.child.try_wait(), Ok(None)) {
                    let ended = open.remove(&id);
                    drop(open);
                    drop(ended);
                    break;
                }
            });
        }
        Ok((id, shell))
    }

    pub fn write(&self, id: u32, data: &[u8]) -> Result<()> {
        lock(&self.sessions).get(&id).and_then(|s| s.input.send(data.to_vec()).ok()).context("that terminal has closed")
    }

    pub fn resize(&self, id: u32, cols: u16, rows: u16) -> Result<()> {
        lock(&self.sessions).get(&id).context("that terminal has closed")?.master.resize(size(cols, rows))
    }

    /// End the shell and everything it started in this terminal.
    pub fn close(&self, id: u32) {
        // Taken out first: ending a shell takes up to a quarter of a second.
        let session = lock(&self.sessions).remove(&id);
        if let Some(mut s) = session {
            let _ = s.child.kill();
            let _ = s.child.wait();
        }
    }

    pub fn close_all(&self) {
        let ids: Vec<u32> = lock(&self.sessions).keys().copied().collect();
        for id in ids {
            self.close(id);
        }
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    #[test]
    fn runs_a_command_and_reports_the_end() {
        std::env::set_var("SHELL", "/bin/sh");
        let out = Arc::new(Mutex::new((Vec::<u8>::new(), false)));
        let sink = out.clone();
        let terms = Terminals::default();
        let dir = std::env::temp_dir();
        let (id, shell) = terms
            .open(dir.to_str(), 80, 24, move |_, b: &[u8]| {
                let mut o = sink.lock().unwrap();
                if b.is_empty() { o.1 = true } else { o.0.extend_from_slice(b) }
            })
            .unwrap();
        assert_eq!(shell, "/bin/sh");
        terms.resize(id, 100, 30).unwrap();
        terms.write(id, b"echo taricha-$((40+2))\nexit\n").unwrap();
        let start = Instant::now();
        while !out.lock().unwrap().1 && start.elapsed() < Duration::from_secs(10) {
            std::thread::sleep(Duration::from_millis(20));
        }
        let (bytes, ended) = out.lock().unwrap().clone();
        assert!(String::from_utf8_lossy(&bytes).contains("taricha-42"));
        assert!(ended);
        terms.close(id);
        assert!(terms.write(id, b"x").is_err());
    }

    #[test]
    fn a_program_that_reads_nothing_holds_up_nobody() {
        let terms = Terminals::default();
        let (id, _) = terms.open(None, 80, 24, |_, _| {}).unwrap();
        terms.write(id, b"sleep 20\n").unwrap();
        std::thread::sleep(Duration::from_millis(300));
        let start = Instant::now();
        terms.write(id, &b"x\n".repeat(200_000)).unwrap();
        terms.resize(id, 100, 30).unwrap();
        terms.close(id);
        assert!(start.elapsed() < Duration::from_secs(3), "{:?}", start.elapsed());
    }
}
