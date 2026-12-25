//! Source control for the folder open in Explorer, through the `git` program.
//! Git runs as a child process with an argument list (no shell), never asks
//! for credentials, and only local commands are offered: no fetch, pull or push.

use crate::compare::{self, Comparison};
use crate::connect::lock;
use anyhow::{bail, Context, Result};
use serde::Serialize;
use std::io::Read;
use std::path::{Component, Path};
use std::process::Output;

/// Largest diff passed to the UI.
const MAX_DIFF_BYTES: usize = 400 * 1024;
/// Largest untracked text file shown in full as a new-file diff.
const MAX_NEW_FILE_BYTES: u64 = 256 * 1024;
/// Most of git's own messages kept. Long enough for a line about every file of
/// a large project, far short of filling the memory.
const MOST_ERRORS: u64 = 4 * 1024 * 1024;

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Change {
    /// Path relative to the repository root, with forward slashes.
    pub path: String,
    /// The old path of a rename or copy.
    pub orig_path: Option<String>,
    /// Status letter in the index (staged), e.g. 'M', 'A', 'D', 'R'; None if unchanged there.
    pub staged: Option<char>,
    /// Status letter in the working folder; '?' for untracked files.
    pub unstaged: Option<char>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq, Default)]
pub struct RepoStatus {
    pub root: String,
    pub branch: Option<String>,
    pub upstream: Option<String>,
    pub ahead: u32,
    pub behind: u32,
    /// True before the first commit.
    pub no_commits: bool,
    pub changes: Vec<Change>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Commit {
    pub hash: String,
    pub author: String,
    pub when: String,
    pub subject: String,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct FileDiff {
    /// Unified diff text; empty for binary files.
    pub diff: String,
    pub binary: bool,
    /// Size in the last commit (or index for staged diffs) and now, when known.
    pub old_size: Option<u64>,
    pub new_size: Option<u64>,
    pub truncated: bool,
}

/// Under WSL a folder on the Windows side belongs to the Windows git: the one
/// here reads every file again (seconds instead of a quarter of one), shows
/// files as changed that only differ in line endings, and lacks the user's name.
fn windows_git(dir: &str) -> Option<(&'static Path, String)> {
    static GIT: std::sync::OnceLock<Option<std::path::PathBuf>> = std::sync::OnceLock::new();
    let (drive, rest) = dir.strip_prefix("/mnt/")?.split_at_checked(1)?;
    if !drive.starts_with(|c: char| c.is_ascii_alphabetic()) || !(rest.is_empty() || rest.starts_with('/')) {
        return None;
    }
    let git = GIT.get_or_init(|| crate::discover::in_wsl().then(|| crate::links::find_program(&["git.exe"])).flatten());
    Some((git.as_deref()?, format!("{}:{}", drive.to_uppercase(), if rest.is_empty() { "/" } else { rest })))
}

/// Settings of a repository whose value git runs as a program.
fn runs_something(key: &str) -> bool {
    let k = key.to_lowercase();
    let last = k.rsplit('.').next().unwrap_or_default();
    k.starts_with("alias.") || k.starts_with("lfs.customtransfer.") || ["standalonetransferagent", "command", "cmd", "program", "helper", "driver", "textconv", "clean", "smudge", "process", "external", "editor", "pager", "askpass", "fsmonitor", "hook", "hookspath", "proxy", "filter"].iter().any(|end| last.ends_with(end))
}

/// What to switch off for the repository `dir` is in. Its settings came with
/// the folder, maybe from someone else, and may name programs that git would
/// start as soon as it looks. The user's own settings stay.
fn switched_off(dir: &str) -> Result<Vec<String>> {
    type Stamp = Vec<Option<(u64, std::time::SystemTime)>>;
    static KNOWN: std::sync::Mutex<Vec<(String, Stamp, Vec<String>)>> = std::sync::Mutex::new(Vec::new());
    let Some(at) = Path::new(dir).ancestors().map(|d| d.join(".git")).find(|g| g.exists()) else { return Ok(Vec::new()) };
    // A .git that is a file points elsewhere: then it is asked each time.
    let stamp: Stamp = ["config", "config.worktree", "HEAD", "commondir"].iter().map(|f| std::fs::metadata(at.join(f)).ok().and_then(|m| Some((m.len(), m.modified().ok()?)))).collect();
    let name = at.to_string_lossy().to_string();
    if let Some((_, _, off)) = lock(&KNOWN).iter().find(|(n, s, _)| at.is_dir() && *n == name && *s == stamp) {
        return Ok(off.clone());
    }
    // Without this list nothing is safe, so an error ends it here.
    let text = answer(&run_git(dir, &[], &["config", "--list", "--show-scope", "--includes", "-z"])?)?;
    let mut fields = text.split('\0');
    let mut off = Vec::new();
    let mut elsewhere = at.join("commondir").exists(); // settings in a file that `stamp` doesn't watch
    while let (Some(scope), Some(setting)) = (fields.next(), fields.next()) {
        let (key, value) = setting.split_once('\n').unwrap_or((setting, ""));
        elsewhere |= matches!(scope, "local" | "worktree") && key.to_lowercase().starts_with("include");
        // Git LFS, as it sets itself up: a program the user installed.
        let lfs = ["git-lfs clean -- %f", "git-lfs smudge -- %f", "git-lfs filter-process"].contains(&value);
        if !matches!(scope, "local" | "worktree") || !runs_something(key) || lfs {
            continue;
        }
        // `-c a=b.clean=` would set `a`, not `a=b.clean`, and a name that isn't text can't be repeated.
        anyhow::ensure!(!key.contains(['=', '\u{FFFD}']), "This project's git settings start a program under a hidden name ({key}). Taricha doesn't open it");
        off.push(format!("{key}="));
        // Without its program a filter that must work would refuse the file.
        if let Some((filter, _)) = key.strip_prefix("filter.").and_then(|k| k.rsplit_once('.')) {
            off.push(format!("filter.{filter}.required=false"));
        }
    }
    let mut known = lock(&KNOWN);
    known.retain(|(n, _, _)| *n != name);
    known.truncate(50);
    if !elsewhere {
        known.insert(0, (name, stamp, off.clone()));
    }
    Ok(off)
}

fn git(dir: &str, args: &[&str]) -> Result<Output> {
    run_git(dir, &switched_off(dir)?, args)
}

fn run_git(dir: &str, off: &[String], args: &[&str]) -> Result<Output> {
    let mut cmd;
    if let Some((program, folder)) = windows_git(dir) {
        // WSLENV names the variables a Windows program gets from here.
        let pass = std::env::var("WSLENV").unwrap_or_default();
        cmd = crate::quiet(program);
        cmd.arg("-C").arg(folder).current_dir(dir).env("WSLENV", format!("{pass}:GIT_TERMINAL_PROMPT:GIT_OPTIONAL_LOCKS:LANGUAGE:GIT_NO_LAZY_FETCH:GIT_ALLOW_PROTOCOL"));
    } else {
        cmd = crate::quiet("git");
        cmd.arg("-C").arg(dir);
    }
    // Paths as they are: to git `part[1].step` would also mean `part1.step`.
    cmd.args(["--literal-pathspecs", "-c", "core.quotepath=false", "-c", "color.ui=false"])
        // No hooks: they are programs in the folder. In a terminal git runs them.
        .args(["-c", "core.fsmonitor=false", "-c", "core.hooksPath=/dev/null"])
        // A folder that only looks like a repository isn't one: its settings weren't looked at.
        .args(["-c", "safe.bareRepository=explicit"])
        // Discard stays out of submodules: their settings weren't looked at either.
        .args(["-c", "submodule.recurse=false"])
        .args(off.iter().flat_map(|o| ["-c", o.as_str()]));
    // The files are where the repository is, whatever its settings say. A new
    // one is made in the folder itself, also inside another repository.
    if let Some(root) = Path::new(dir).ancestors().find(|d| args[0] != "init" && d.join(".git").exists()) {
        let root = root.to_string_lossy();
        cmd.arg(format!("--work-tree={}", windows_git(&root).map_or(root.to_string(), |(_, folder)| folder)));
    }
    let mut git = cmd.args(args)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_OPTIONAL_LOCKS", "0")
        // Nothing here needs another computer, or a program that says it is one.
        .env("GIT_NO_LAZY_FETCH", "1")
        .env("GIT_ALLOW_PROTOCOL", "none")
        .env("LANGUAGE", "en") // its messages are read below
        .spawn()
        .context("Source control works with Git, a free program that isn't on this computer. Get it from git-scm.com, then start Taricha again")?;
    // A repository of 1 MB can hold a file of many GB.
    let (mut out, errors) = (git.stdout.take().context("no output")?.take(compare::MOST + 1), git.stderr.take().context("no output")?);
    let (mut stdout, mut stderr) = (Vec::new(), Vec::new());
    std::thread::scope(|s| {
        // Capped like the output: a repository from someone else can make git
        // complain about every one of its files, and that filled the memory.
        s.spawn(|| errors.take(MOST_ERRORS).read_to_end(&mut stderr));
        let read = out.read_to_end(&mut stdout);
        if read.is_err() || stdout.len() as u64 > compare::MOST {
            let _ = git.kill();
        }
    });
    let status = git.wait()?;
    anyhow::ensure!(stdout.len() as u64 <= compare::MOST, "This is over 300 MB, too big to show here");
    Ok(Output { status, stdout, stderr })
}

/// Not where a filter was switched off: it may be what keeps the files secret
/// (git-crypt), and without it they would be stored, or written back, wrong.
/// `lfs`: what of Git LFS counts too.
fn no_filter_is_missing(root: &str, lfs: &str) -> Result<()> {
    if let Some(f) = switched_off(root)?.iter().find(|o| o.starts_with("filter.") || o.starts_with(lfs)) {
        bail!("This project changes its files with a program of its own when they are saved ({}). Taricha doesn't start it, so use git in a terminal here", f.trim_end_matches('='));
    }
    Ok(())
}

/// To stage or commit, git starts another git in each submodule, which follows
/// the settings there.
fn no_submodule_starts_something(root: &str) -> Result<()> {
    for path in git_ok(root, &["ls-files", "-s", "-z"])?.split('\0').filter_map(|l| Some(l.strip_prefix("160000 ")?.split_once('\t')?.1)) {
        check_rel(path)?;
        anyhow::ensure!(!path.contains('\u{FFFD}'), "A project inside this one has a name that Taricha can't read, so use git in a terminal here");
        let sub = Path::new(root).join(path);
        if !sub.join(".git").exists() {
            continue;
        }
        let sub = sub.to_string_lossy();
        // Hooks are always off, there too, and git runs no alias by itself.
        if let Some(o) = switched_off(&sub)?.iter().find(|o| !o.starts_with("core.hookspath=") && !o.starts_with("alias.")) {
            bail!("The project in {path} starts a program of its own when git looks at it ({}). Taricha doesn't start it, so use git in a terminal here", o.trim_end_matches('='));
        }
        no_submodule_starts_something(&sub)?;
    }
    Ok(())
}

/// Run git on many paths, in as many calls as a command line's length needs.
fn git_paths(root: &str, args: &[&str], paths: &[String]) -> Result<()> {
    paths.iter().try_for_each(|p| check_rel(p))?;
    let mut rest = paths;
    while !rest.is_empty() {
        let mut long = 0;
        let fit = rest.iter().take_while(|p| { long += p.len() + 3; long < 20_000 }).count().max(1);
        let (now, later) = rest.split_at(fit);
        git_ok(root, &args.iter().copied().chain(now.iter().map(String::as_str)).collect::<Vec<_>>())?;
        rest = later;
    }
    Ok(())
}

/// Git's reason, in words that say what to do. A folder belongs to someone else
/// on many USB drives too.
fn plain(why: &str) -> String {
    match why.split_once("dubious ownership in repository at '") {
        Some((_, at)) => {
            let at = at.trim_end_matches('\'');
            format!("Git doesn't open {at}, because the folder belongs to another user or is on a drive that doesn't say whose it is. If you trust what is in it, run this in the terminal, then try again: git config --global --add safe.directory \"{at}\"")
        }
        None if why.contains("unknown option") => "The Git on this computer is too old for Taricha. Get the newest one from git-scm.com, then start Taricha again".into(),
        None => why.to_string(),
    }
}

/// Run git and return stdout, or fail with git's own message.
fn git_ok(dir: &str, args: &[&str]) -> Result<String> {
    answer(&git(dir, args)?)
}

fn answer(out: &Output) -> Result<String> {
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        // Its warnings (line endings, for one) come before the reason.
        let why = err.lines().find(|l| l.starts_with("fatal: ") || l.starts_with("error: "));
        let line = why.or(err.lines().find(|l| !l.trim().is_empty())).unwrap_or("git failed");
        bail!("{}", plain(line.trim().trim_start_matches("fatal: ").trim_start_matches("error: ")));
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// A path from the UI must stay inside the repository.
fn check_rel(path: &str) -> Result<()> {
    let p = Path::new(path);
    if path.is_empty() || p.is_absolute() || path.starts_with('-')
        || p.components().any(|c| !matches!(c, Component::Normal(_)))
    {
        bail!("not a path inside the repository: {path}");
    }
    Ok(())
}

/// Repository status for `folder`, or None when it isn't inside a git repository.
pub fn status(folder: &str) -> Result<Option<RepoStatus>> {
    // The folder with .git, here or above: asking git would take a call more.
    let Some(root) = Path::new(folder).ancestors().find(|d| d.join(".git").exists()) else { return Ok(None) };
    let root = root.to_string_lossy().to_string();
    // A whole user folder: only the names of new folders in it. Every file there takes git a minute.
    let new = if not_everything(&root).is_ok() { "--untracked-files=all" } else { "--untracked-files=normal" };
    let text = match git_ok(&root, &["status", "--porcelain=v1", "-z", "--branch", "--ignore-submodules=dirty", new]) {
        Err(e) if e.to_string().contains("not a git repository") => return Ok(None),
        t => t?,
    };
    let mut st = parse_status(&text);
    st.root = root;
    Ok(Some(st))
}

/// Parse `git status --porcelain=v1 -z --branch`.
pub fn parse_status(text: &str) -> RepoStatus {
    let mut st = RepoStatus::default();
    let mut fields = text.split('\0').filter(|f| !f.is_empty());
    while let Some(entry) = fields.next() {
        if let Some(head) = entry.strip_prefix("## ") {
            parse_branch(head, &mut st);
            continue;
        }
        // "XY path". The length is in bytes, so a line of two letters and one
        // sign is long enough for it without holding two letters and a path.
        let mut chars = entry.chars();
        let (Some(x), Some(y), Some(path)) = (chars.next(), chars.next(), entry.get(3..).filter(|p| !p.is_empty())) else {
            continue;
        };
        let path = path.to_string();
        // Renames and copies are followed by the old path.
        let orig_path = if matches!(x, 'R' | 'C') || matches!(y, 'R' | 'C') { fields.next().map(str::to_string) } else { None };
        let letter = |c: char| (c != ' ' && c != '?' && c != '!').then_some(c);
        let (staged, unstaged) = if x == '?' { (None, Some('?')) } else { (letter(x), letter(y)) };
        if x == '!' {
            continue;
        }
        st.changes.push(Change { path, orig_path, staged, unstaged });
    }
    st
}

fn parse_branch(head: &str, st: &mut RepoStatus) {
    // "main...origin/main [ahead 1, behind 2]", "No commits yet on main", "HEAD (no branch)"
    if let Some(b) = head.strip_prefix("No commits yet on ") {
        st.no_commits = true;
        st.branch = Some(b.trim().to_string());
        return;
    }
    let (names, counts) = match head.find(" [") {
        Some(i) => (&head[..i], &head[i + 2..head.len().saturating_sub(1)]),
        None => (head, ""),
    };
    let (branch, upstream) = match names.split_once("...") {
        Some((b, u)) => (b, Some(u.to_string())),
        None => (names, None),
    };
    st.branch = (!branch.starts_with("HEAD (")).then(|| branch.to_string());
    st.upstream = upstream;
    for part in counts.split(", ") {
        if let Some(n) = part.strip_prefix("ahead ") { st.ahead = n.parse().unwrap_or(0) }
        if let Some(n) = part.strip_prefix("behind ") { st.behind = n.parse().unwrap_or(0) }
    }
}

/// Diff of one file: staged (index vs last commit) or working (folder vs index).
pub fn diff(root: &str, path: &str, staged: bool) -> Result<FileDiff> {
    check_rel(path)?;
    let full = Path::new(root).join(path);
    let size = |what: String| git_ok(root, &["cat-file", "-s", &what]).ok().and_then(|s| s.trim().parse::<u64>().ok());
    let mut new_size = if staged { None } else { std::fs::metadata(&full).ok().map(|m| m.len()) };
    let mut args = vec!["diff", "--no-ext-diff", "--no-textconv", "--ignore-submodules=dirty", "--submodule=short", "--no-color"];
    if staged {
        args.push("--cached");
    }
    args.extend(["--", path]);
    // Both at once: starting git is what takes the time.
    let (text, tracked) = std::thread::scope(|s| {
        let text = s.spawn(|| git_ok(root, &args));
        let tracked = staged || git(root, &["ls-files", "--error-unmatch", "--", path])?.status.success();
        anyhow::Ok((text.join().unwrap_or_else(|_| bail!("git failed")), tracked))
    })?;
    let text = if !staged && !tracked {
        // Untracked: show the whole file as added, if it is text.
        let small = new_size.is_some_and(|n| n <= MAX_NEW_FILE_BYTES);
        let bytes = if small { read_some(&full).unwrap_or_default() } else { Vec::new() };
        if bytes.contains(&0) || (bytes.is_empty() && new_size.unwrap_or(0) > 0) {
            return Ok(FileDiff { diff: String::new(), binary: true, old_size: None, new_size, truncated: false });
        }
        let body = String::from_utf8_lossy(&bytes);
        let lines: Vec<&str> = body.lines().collect();
        let mut d = format!("--- /dev/null\n+++ b/{path}\n@@ -0,0 +1,{} @@\n", lines.len());
        for l in lines {
            d.push('+');
            d.push_str(l);
            d.push('\n');
        }
        d
    } else {
        text?
    };
    let binary = text.lines().any(|l| l.starts_with("Binary files ") || l == "GIT binary patch");
    // Sizes are shown for files without a line-by-line diff.
    let mut old_size = None;
    if binary {
        std::thread::scope(|s| {
            let old = s.spawn(|| size(if staged { format!("HEAD:{path}") } else { format!(":{path}") }));
            if staged {
                new_size = size(format!(":{path}"));
            }
            old_size = old.join().unwrap_or_default();
        });
    }
    let truncated = text.len() > MAX_DIFF_BYTES;
    let diff = if binary {
        String::new()
    } else if truncated {
        let mut cut = MAX_DIFF_BYTES;
        while !text.is_char_boundary(cut) { cut -= 1 }
        text[..cut].to_string()
    } else {
        text
    };
    Ok(FileDiff { diff, binary, old_size, new_size, truncated })
}

/// A user's whole folder, or one above it: gigabytes, and private files such as keys.
pub(crate) fn not_everything(folder: &str) -> Result<()> {
    let at = Path::new(folder).canonicalize().with_context(|| format!("{folder} isn't there any more"))?;
    if crate::discover::homes().iter().filter_map(|h| h.canonicalize().ok()).any(|h| h.starts_with(&at)) {
        bail!("This is your whole user folder, with private files in it. Open the folder of one project in the Explorer first");
    }
    Ok(())
}

pub fn stage(root: &str, paths: &[String]) -> Result<()> {
    if paths.len() > 1000 {
        not_everything(root)?;
    }
    no_filter_is_missing(root, "lfs.extension.")?;
    no_submodule_starts_something(root)?;
    git_paths(root, &["add", "-A", "--"], paths)
}

pub fn unstage(root: &str, paths: &[String]) -> Result<()> {
    match git_paths(root, &["restore", "--staged", "--"], paths) {
        // Before the first commit there is nothing to go back to. -f: also when the
        // file was changed since. With --cached the file itself stays.
        Err(e) if e.to_string().contains("could not resolve") => git_paths(root, &["rm", "--cached", "-f", "-q", "-r", "--"], paths),
        done => done,
    }
}

/// Throw away working-folder changes to tracked files (back to the staged or
/// committed version). Untracked files are never deleted here.
pub fn discard(root: &str, paths: &[String]) -> Result<()> {
    // LFS may have to get the file first, with a program the settings name.
    no_filter_is_missing(root, "lfs.")?;
    git_paths(root, &["restore", "--worktree", "--"], paths)
}

/// Commit what is staged. With nothing staged, `all` stages every change first.
pub fn commit(root: &str, message: &str, all: bool) -> Result<String> {
    let message = message.trim();
    if message.is_empty() {
        bail!("write a commit message first");
    }
    no_submodule_starts_something(root)?;
    if all {
        not_everything(root)?;
        no_filter_is_missing(root, "lfs.extension.")?;
        git_ok(root, &["add", "-A"])?;
    }
    let said = match git_ok(root, &["commit", "-m", message]) {
        // Git was never told a name. Versions here stay on this computer, so the computer's name for the user will do.
        Err(e) if e.to_string().contains("ident") || e.to_string().contains("auto-detect") => {
            let who = std::env::var("USERNAME").or(std::env::var("USER")).unwrap_or_else(|_| "Me".into());
            git_ok(root, &["-c", &format!("user.name={who}"), "-c", "user.email=me@localhost", "commit", "-m", message])?
        }
        said => said?,
    };
    // "[branch 1a2b3c4] subject", so git needn't be asked again.
    let hash = said.lines().find_map(|l| l.strip_prefix('[')?.split_once(']')?.0.split(' ').next_back().map(String::from));
    match hash.filter(|h| h.len() >= 4 && h.chars().all(|c| c.is_ascii_hexdigit())) {
        Some(h) => Ok(h),
        None => Ok(git_ok(root, &["rev-parse", "--short", "HEAD"])?.trim().to_string()),
    }
}

pub fn init(folder: &str) -> Result<()> {
    if !Path::new(folder).is_dir() {
        bail!("{folder} is not a folder");
    }
    not_everything(folder)?;
    git_ok(folder, &["init", "-q"])?;
    if Path::new(folder).join(".gitignore").symlink_metadata().is_err() {
        skip_backups(folder)?;
    }
    Ok(())
}

/// Files the apps make by themselves. `BACKUP` in scm.js knows the ones apps make most.
const LEFT_OUT: &str = "\
*.blend[0-9]\n*.blend[0-9][0-9]\n*.FCStd[0-9]*\n*.FCBak\n*~\n*.bak\n
*.kicad_prl\n*-backups/\nfp-info-cache\n*.dwl\n*.dwl2\n*.sv$\n*.[0-9][0-9][0-9][0-9].rvt\n*.[0-9][0-9][0-9][0-9].rfa\n
~$*\n.~lock.*\n~*.tmp\n_autosave-*\n.godot/\n__pycache__/\nnode_modules/\nThumbs.db\ndesktop.ini\n.DS_Store\n";

/// Add those, and files with passwords, to the folder's .gitignore. What is in it stays.
pub fn skip_backups(root: &str) -> Result<()> {
    let file = Path::new(root).join(".gitignore");
    anyhow::ensure!(!file.is_symlink(), "The .gitignore here is a link to another file. Change that file itself");
    let had = match std::fs::read_to_string(&file) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        t => t.context("Couldn't read .gitignore")?,
    };
    let new: Vec<&str> = LEFT_OUT.lines().chain(crate::project::SECRETS.iter().copied()).filter(|l| !l.is_empty() && !had.lines().any(|h| h.trim() == *l)).collect();
    if new.is_empty() {
        return Ok(());
    }
    let gap = if had.is_empty() || had.ends_with('\n') { "" } else { "\n" };
    std::fs::write(&file, format!("{had}{gap}# Backups and other files that apps make by themselves, and files for passwords\n{}\n", new.join("\n"))).context("Couldn't write .gitignore")
}

/// The file before and now, for an app's file: staged compares the last
/// commit with what is staged, else what is staged with the folder.
pub fn compare(root: &str, path: &str, staged: bool) -> Result<Comparison> {
    check_rel(path)?;
    let show = |what: String| git(root, &["cat-file", "blob", &what]).ok().filter(|o| o.status.success()).map(|o| o.stdout);
    let (old, new) = std::thread::scope(|s| {
        let old = s.spawn(|| show(format!("{}:{path}", if staged { "HEAD" } else { "" })));
        let new = if staged { show(format!(":{path}")) } else { read_some(&Path::new(root).join(path)) };
        (old.join().unwrap_or_default(), new)
    });
    Ok(compare::compare(path, old, new))
}

/// A file, unless it is too big to look into, or a link to one somewhere else.
pub(crate) fn read_some(p: &Path) -> Option<Vec<u8>> {
    std::fs::symlink_metadata(p).ok().filter(|m| m.is_file() && m.len() <= compare::MOST)?;
    std::fs::read(p).ok()
}

/// A commit with one file in it.
pub struct FileCommit {
    pub hash: String,
    pub author: String,
    /// Seconds since 1970.
    pub at: u64,
    pub subject: String,
}

/// The repository a file is in, and its path there. Git always starts in the
/// repository itself: a folder further down may pose as another one.
fn root_and_path(file: &Path) -> Option<(String, String)> {
    let root = file.parent()?.ancestors().find(|d| d.join(".git").exists())?;
    let path: Vec<_> = file.strip_prefix(root).ok()?.components().map(|c| c.as_os_str().to_string_lossy()).collect();
    Some((root.to_string_lossy().to_string(), path.join("/")))
}

/// The commits that changed this file, newest first. None without a repository.
pub fn file_log(file: &Path) -> Vec<FileCommit> {
    let Some((root, path)) = root_and_path(file) else { return Vec::new() };
    let Ok(text) = git_ok(&root, &["log", "-n50", "--pretty=format:%h%x1f%an%x1f%at%x1f%s%x1e", "--", &path]) else { return Vec::new() };
    text.split('\x1e').filter_map(|rec| {
        let mut f = rec.trim_start_matches('\n').split('\x1f').map(str::to_string);
        Some(FileCommit { hash: f.next()?, author: f.next()?, at: f.next()?.parse().ok()?, subject: f.next()? })
    }).collect()
}

/// The file as it was in a commit.
pub fn file_at(file: &Path, hash: &str) -> Result<Vec<u8>> {
    if hash.len() < 4 || !hash.chars().all(|c| c.is_ascii_hexdigit()) {
        bail!("not a commit: {hash}");
    }
    let (root, path) = root_and_path(file).context("not under source control")?;
    let out = git(&root, &["show", &format!("{hash}:{path}")])?;
    if !out.status.success() {
        bail!("The file isn't in that commit");
    }
    Ok(out.stdout)
}

/// The latest commits, newest first.
pub fn log(root: &str, count: u32) -> Result<Vec<Commit>> {
    let n = format!("-n{}", count.clamp(1, 200));
    let out = git(root, &["log", &n, "--pretty=format:%h%x1f%an%x1f%ar%x1f%s%x1e"])?;
    if !out.status.success() {
        return Ok(Vec::new()); // no commits yet
    }
    Ok(String::from_utf8_lossy(&out.stdout)
        .split('\x1e')
        .filter_map(|rec| {
            let mut f = rec.trim_start_matches('\n').split('\x1f');
            Some(Commit {
                hash: f.next()?.to_string(),
                author: f.next()?.to_string(),
                when: f.next()?.to_string(),
                subject: f.next()?.to_string(),
            })
        })
        .collect())
}

#[cfg(test)]
mod tests;
