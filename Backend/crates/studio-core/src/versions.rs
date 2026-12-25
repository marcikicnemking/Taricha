//! Text files of the open project: read and save them for the editor, replace
//! text in many at once, and keep what was there before (the Timeline, with the
//! commits of source control). Only the page calls this, on the user's click or
//! key: no bridge message gets here, and of the AI only what the user allowed (agent.rs). Copies stay on this computer, in
//! ~/.taricha/history.

use anyhow::{bail, ensure, Context, Result};
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::project::{inside, machine_made, name_of, real_file};
use crate::{par_map, scm};

pub const MOST_TEXT: u64 = 2 * 1024 * 1024;
const MOST_KEPT: u64 = 50 * 1024 * 1024;
const VERSIONS: usize = 40;
const DAYS: u64 = 60;

/*──────────────── Read and save ────────────────*/

#[derive(Debug, Serialize)]
pub struct Text {
    pub text: String,
    /// Changes when the file does.
    pub stamp: String,
}

pub fn stamp(path: &Path) -> String {
    let Ok(m) = path.metadata() else { return String::new() };
    let t = m.modified().unwrap_or(UNIX_EPOCH).duration_since(UNIX_EPOCH).unwrap_or_default();
    format!("{}-{}", t.as_nanos(), m.len())
}

/// The file as the editor shows it, and how its lines end.
fn read(path: &Path) -> Result<(String, bool)> {
    let name = name_of(path);
    let meta = path.metadata().with_context(|| format!("{name} isn't there any more"))?;
    ensure!(meta.is_file(), "{name} isn't a file");
    ensure!(meta.len() <= MOST_TEXT, "{name} is over 2 MB, too large to edit here");
    let bytes = std::fs::read(path)?;
    ensure!(!bytes.contains(&0), "{name} isn't a text file");
    let text = String::from_utf8(bytes).ok().with_context(|| format!("{name} isn't saved as UTF-8 text, so Taricha can't edit it safely"))?;
    let crlf = text.contains("\r\n");
    Ok((if crlf { text.replace("\r\n", "\n") } else { text }, crlf))
}

pub fn open(root: &str, path: &str) -> Result<Text> {
    let p = real_file(root, path)?;
    let stamp = stamp(&p);
    Ok(Text { text: read(&p)?.0, stamp })
}

pub fn stamps(root: &str, paths: &[String]) -> Vec<String> {
    paths.iter().map(|p| inside(root, p).map(|p| stamp(&p)).unwrap_or_default()).collect()
}

/// Save, unless another program changed the file since `seen`. An empty `seen`
/// is the user's own choice to replace that.
pub fn save(root: &str, path: &str, text: &str, seen: &str) -> Result<String> {
    let p = real_file(root, path)?;
    ensure!(seen.is_empty() || stamp(&p) == seen, "CHANGED");
    ensure!(text.len() as u64 <= MOST_TEXT, "The text is over 2 MB");
    // The line endings the file has.
    let crlf = read(&p).map(|r| r.1).unwrap_or(false);
    put(&p, text, crlf, "Saved")?;
    Ok(stamp(&p))
}

fn put(p: &Path, text: &str, crlf: bool, why: &str) -> Result<()> {
    keep(p, why)?;
    let bytes = if crlf { text.replace('\n', "\r\n").into_bytes() } else { text.as_bytes().to_vec() };
    // In place: apps that watch the file see one that changed, not a new one.
    std::fs::write(p, bytes).with_context(|| format!("Couldn't save {}. Is it open in another app?", name_of(p)))
}

/*──────────────── What was there before ────────────────*/

/// Where the versions of a file are.
fn shelf(path: &Path) -> Result<PathBuf> {
    let real = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    let text = real.to_string_lossy().to_string();
    // FNV-1a: the same in every version of Taricha.
    let id = text.bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3));
    Ok(crate::custom::studio_dir().context("no home folder")?.join("history").join(format!("{id:016x}-{:x}", text.len())))
}

/// Copy the file as it is now. `why` says what changes it.
fn keep(p: &Path, why: &str) -> Result<String> {
    let size = p.metadata()?.len();
    ensure!(size <= MOST_KEPT, "{} is over 50 MB, so Taricha can't keep its present version", name_of(p));
    let shelf = shelf(p)?;
    std::fs::create_dir_all(&shelf)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(shelf.parent().unwrap_or(&shelf), std::fs::Permissions::from_mode(0o700));
    }
    let mut at = SystemTime::now().duration_since(UNIX_EPOCH)?.as_millis();
    let id = loop {
        let id = format!("{at}.{why}");
        if !kept(&shelf).iter().any(|k| k.0 == at) {
            break id;
        }
        at += 1;
    };
    std::fs::copy(p, shelf.join(&id)).context("Couldn't keep the version before")?;
    let old = too_old();
    for (i, (at, id)) in kept(&shelf).into_iter().enumerate() {
        if i >= VERSIONS || at < old {
            let _ = std::fs::remove_file(shelf.join(id));
        }
    }
    Ok(id)
}

/// Versions from before this moment go (milliseconds since 1970).
fn too_old() -> u128 {
    let at = SystemTime::now() - Duration::from_secs(DAYS * 86400);
    at.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis())
}

/// Throws away the versions that are too old, when Taricha starts. `keep` does
/// it for a file that is saved, but a deleted file is never saved again, so its
/// versions stayed for ever.
pub fn clear_old() {
    if let Some(d) = crate::custom::studio_dir() {
        clear(&d.join("history"));
    }
}

fn clear(history: &Path) {
    let old = too_old();
    for shelf in std::fs::read_dir(history).into_iter().flatten().flatten() {
        // Only real folders: a link could lead to files that aren't Taricha's.
        if !shelf.file_type().is_ok_and(|t| t.is_dir()) {
            continue;
        }
        let shelf = shelf.path();
        let gone: Vec<_> = kept(&shelf).into_iter().filter(|k| k.0 < old).collect();
        for (_, id) in &gone {
            let _ = std::fs::remove_file(shelf.join(id));
        }
        if !gone.is_empty() {
            let _ = std::fs::remove_dir(&shelf); // stays while anything is in it
        }
    }
}

/// Newest first.
fn kept(shelf: &Path) -> Vec<(u128, String)> {
    let mut all: Vec<_> = std::fs::read_dir(shelf).into_iter().flatten().flatten()
        .filter_map(|e| { let n = e.file_name().to_string_lossy().to_string(); Some((n.split('.').next()?.parse().ok()?, n)) }).collect();
    all.sort_by(|a, b| b.cmp(a));
    all
}

/// The newest copy that was kept of a file.
pub(crate) fn newest(p: &Path) -> Option<String> {
    kept(&shelf(p).ok()?).into_iter().next().map(|k| k.1)
}

/// The versions go with a file that gets another name.
/// shortcut: not those of files in a folder that is moved; keep the path beside
/// the versions when that is wanted.
pub fn moved(from: &Path, to: &Path) {
    // `from` is gone, so its folder says what it was called.
    let old = from.parent().and_then(|d| d.canonicalize().ok()).map(|d| d.join(name_of(from)));
    if let (Some(Ok(old)), Ok(new)) = (old.map(|o| shelf(&o)), shelf(to)) {
        if old.is_dir() && !new.exists() {
            let _ = std::fs::rename(old, new);
        }
    }
}

#[derive(Debug, Serialize)]
pub struct Version {
    /// `git:` and the commit, or the name of the copy.
    pub id: String,
    /// Milliseconds since 1970.
    pub at: u64,
    pub what: String,
    pub by: String,
}

/// Newest first: what Taricha kept, and the commits with this file.
pub fn timeline(root: &str, path: &str) -> Result<Vec<Version>> {
    let p = inside(root, path)?;
    let mut all: Vec<Version> = kept(&shelf(&p)?).into_iter()
        .map(|(at, id)| Version { at: at as u64, what: id.split_once('.').map(|x| x.1.to_string()).unwrap_or_default(), id, by: String::new() }).collect();
    all.extend(scm::file_log(&p).into_iter().map(|c| Version { id: format!("git:{}", c.hash), at: c.at * 1000, what: c.subject, by: c.author }));
    all.sort_by_key(|v| std::cmp::Reverse(v.at));
    Ok(all)
}

fn bytes_of(p: &Path, id: &str) -> Result<Vec<u8>> {
    if let Some(hash) = id.strip_prefix("git:") {
        return scm::file_at(p, hash);
    }
    ensure!(!id.contains(['/', '\\']) && !id.starts_with('.'), "There is no such version");
    std::fs::read(shelf(p)?.join(id)).context("That version isn't kept any more")
}

/// The text of a version, or none when it isn't text.
pub fn version_text(root: &str, path: &str, id: &str) -> Result<Option<String>> {
    let bytes = bytes_of(&inside(root, path)?, id)?;
    if bytes.len() as u64 > MOST_TEXT || bytes.contains(&0) {
        return Ok(None);
    }
    Ok(Some(String::from_utf8_lossy(&bytes).replace("\r\n", "\n")))
}

/// Put a version back. The answer is the version that was there until now.
/// An older version of an app's file, beside the one there now.
pub fn compare(root: &str, path: &str, id: &str) -> Result<crate::compare::Comparison> {
    let p = inside(root, path)?;
    Ok(crate::compare::compare(&name_of(&p), Some(bytes_of(&p, id)?), scm::read_some(&p)))
}

/// Save an older version as a file of its own, so that it can be opened.
pub fn copy(root: &str, path: &str, id: &str) -> Result<String> {
    let p = inside(root, path)?;
    let bytes = bytes_of(&p, id)?;
    let name = p.file_stem().unwrap_or_default().to_string_lossy().to_string();
    let ext = p.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
    let to = crate::project::free(p.parent().context("no folder")?, &format!("{name} (older){ext}"));
    std::fs::write(&to, bytes).with_context(|| format!("Couldn't write {}", name_of(&to)))?;
    Ok(to.to_string_lossy().to_string())
}

/// Put an older version back; what was there is kept. Answers with its name, for undo.
pub fn restore(root: &str, path: &str, id: &str) -> Result<String> {
    let p = real_file(root, path)?;
    let bytes = bytes_of(&p, id)?;
    let before = keep(&p, "Before another version was put back")?;
    std::fs::write(&p, bytes).with_context(|| format!("Couldn't write {}. Is it open in another app?", name_of(&p)))?;
    Ok(before)
}

/*──────────────── Replace in many files ────────────────*/

#[derive(Debug, Serialize)]
pub struct Place {
    pub path: String,
    pub name: String,
    pub count: usize,
    /// The first lines with the text: number and line.
    pub lines: Vec<(usize, String)>,
}

fn pattern(find: &str, case: bool) -> Result<regex::Regex> {
    ensure!(!find.is_empty(), "Type what to look for");
    // Looking for a text of 100,000 characters in a file full of them takes hours.
    ensure!(find.chars().count() <= 1000, "The text to look for can have 1,000 characters at most");
    Ok(regex::RegexBuilder::new(&regex::escape(find)).case_insensitive(!case).build()?)
}

/// Where the text is, in the text files of the project.
pub fn places(root: &str, find: &str, case: bool) -> Result<Vec<Place>> {
    let what = pattern(find, case)?;
    let mut level = vec![PathBuf::from(root)];
    let mut out: Vec<Place> = Vec::new();
    let mut seen = 0;
    while !level.is_empty() {
        let lists = par_map(level, |d: PathBuf| {
            std::fs::read_dir(d).into_iter().flatten().flatten().filter_map(|e| Some((e.path(), e.file_type().ok()?))).collect::<Vec<_>>()
        });
        let (mut next, mut read_these) = (Vec::new(), Vec::new());
        for (p, kind) in lists.into_iter().flatten() {
            if kind.is_dir() && !machine_made(&p) {
                next.push(p);
            } else if kind.is_file() && !name_of(&p).starts_with('.') {
                read_these.push(p);
            }
        }
        seen += read_these.len();
        ensure!(seen < 50_000, "There are too many files in this folder. Open a smaller one");
        out.extend(par_map(read_these, |p| {
            let text = read(&p).ok()?.0;
            let count = what.find_iter(&text).count();
            let lines = text.lines().enumerate().filter(|(_, l)| what.is_match(l)).take(4).map(|(i, l)| (i + 1, l.trim().chars().take(160).collect())).collect();
            (count > 0).then(|| Place { path: p.to_string_lossy().to_string(), name: name_of(&p), count, lines })
        }).into_iter().flatten());
        level = next;
    }
    out.sort_by_key(|p| p.path.to_lowercase());
    Ok(out)
}

#[derive(Debug, Serialize)]
pub struct Replaced {
    pub path: String,
    /// The version before, for undo.
    pub before: String,
}

/// Replace in these files. When one can't be written, the ones before it go back.
pub fn replace(root: &str, paths: &[String], find: &str, to: &str, case: bool) -> Result<Vec<Replaced>> {
    let what = pattern(find, case)?;
    let mut done: Vec<Replaced> = Vec::new();
    for path in paths {
        let one = || -> Result<Option<String>> {
            let p = real_file(root, path)?;
            let (text, crlf) = read(&p)?;
            // A long text in many places would fill the memory before it is written.
            let more = what.find_iter(&text).count() as u64 * to.len() as u64;
            ensure!(more <= MOST_TEXT, "{} would get over 2 MB of new text", name_of(&p));
            let new = what.replace_all(&text, regex::NoExpand(to));
            if new == text {
                return Ok(None);
            }
            put(&p, &new, crlf, "Before Replace in files")?;
            Ok(newest(&p))
        };
        match one() {
            Ok(Some(before)) => done.push(Replaced { path: path.clone(), before }),
            Ok(None) => {}
            Err(e) => {
                // Every file goes back, also when one of them can't: stopping at
                // the first would leave the rest replaced under the message below.
                let stuck: Vec<String> = done.iter()
                    .filter(|d| restore(root, &d.path, &d.before).is_err())
                    .map(|d| name_of(Path::new(&d.path)))
                    .collect();
                ensure!(stuck.is_empty(), "{e:#} Putting back {} failed too: look at it in the Timeline.", stuck.join(", "));
                bail!("Nothing was replaced. {e:#}");
            }
        }
    }
    Ok(done)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_of_a_deleted_file_go_after_sixty_days() {
        let d = std::env::temp_dir().join(format!("taricha-old-versions-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let history = d.join("history");
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_millis();
        let put = |shelf: &str, name: String| {
            std::fs::create_dir_all(history.join(shelf)).unwrap();
            std::fs::write(history.join(shelf).join(name), "x").unwrap();
        };
        let from = |days: u128| format!("{}.Saved", now - days * 86_400_000);
        put("deleted", from(61));
        put("used", from(61));
        put("used", from(59));
        put("someone's", from(61));
        put("someone's", "notes.txt".into());
        // A folder of the user with a number for a name in it, behind a link.
        std::fs::create_dir_all(d.join("photos")).unwrap();
        std::fs::write(d.join("photos/20260101.jpg"), "x").unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(d.join("photos"), history.join("link")).unwrap();

        clear(&history);
        assert!(!history.join("deleted").exists());
        assert_eq!(kept(&history.join("used")).len(), 1);
        assert_eq!(std::fs::read_dir(history.join("someone's")).unwrap().count(), 1);
        assert!(d.join("photos/20260101.jpg").exists());
        clear(&d.join("not there"));
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn saves_keeps_and_puts_back() {
        let base = std::env::var("TARICHA_TEST_DIR").map(PathBuf::from).unwrap_or_else(|_| std::env::temp_dir());
        let d = base.join(format!("taricha-versions-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("sub")).unwrap();
        let (r, a, b) = (d.to_str().unwrap(), d.join("a.txt"), d.join("sub/b.py"));
        let (a, b) = (a.to_str().unwrap(), b.to_str().unwrap());
        std::fs::write(a, "one\r\nTwo $1\r\n").unwrap();
        std::fs::write(b, "two = 2\n").unwrap();
        std::fs::write(d.join("pic.bin"), "two\0").unwrap();

        let t = open(r, a).unwrap();
        assert_eq!(t.text, "one\nTwo $1\n");
        let next = save(r, a, "one\nTwo $1\nthree\n", &t.stamp).unwrap();
        assert_eq!(std::fs::read_to_string(a).unwrap(), "one\r\nTwo $1\r\nthree\r\n");
        std::fs::write(a, "from another app: two\r\n").unwrap();
        assert_eq!(save(r, a, "mine", &next).unwrap_err().to_string(), "CHANGED");
        assert!(open(r, d.join("pic.bin").to_str().unwrap()).is_err());
        assert!(open(r, "/etc/hostname").is_err() && save(r, "/etc/hostname", "", "").is_err());

        // Replace, with signs that mean something elsewhere, and undo it.
        let found = places(r, "TWO", false).unwrap();
        assert_eq!(found.iter().map(|p| (p.name.as_str(), p.count)).collect::<Vec<_>>(), [("a.txt", 1), ("b.py", 1)]);
        assert!(places(r, "TWO", true).unwrap().is_empty() && places(r, ".*", false).unwrap().is_empty());
        let done = replace(r, &[a.into(), b.into()], "two", "$0x", false).unwrap();
        assert_eq!(std::fs::read_to_string(b).unwrap(), "$0x = 2\n");
        for x in &done { restore(r, &x.path, &x.before).unwrap(); }
        assert_eq!(std::fs::read_to_string(b).unwrap(), "two = 2\n");
        assert_eq!(std::fs::read_to_string(a).unwrap(), "from another app: two\r\n");
        // One that can't be read: the others stay as they were.
        assert!(replace(r, &[b.into(), d.join("no.txt").to_str().unwrap().into()], "two", "x", false).is_err());
        assert_eq!(std::fs::read_to_string(b).unwrap(), "two = 2\n");

        // The first version is still there, also under another name.
        let new = crate::project::rename(r, a, "c.txt").unwrap();
        let new = new.to_str().unwrap();
        let line = timeline(r, new).unwrap();
        assert_eq!(version_text(r, new, &line.last().unwrap().id).unwrap().unwrap(), "one\nTwo $1\n");
        assert!(version_text(r, new, "../../chats/x").is_err());
        for f in [new, b] { let _ = std::fs::remove_dir_all(shelf(Path::new(f)).unwrap()); }

        // Commits of the file.
        if std::process::Command::new("git").arg("--version").output().is_ok() {
            scm::init(r).unwrap();
            for (k, v) in [("user.name", "Me"), ("user.email", "me@example.com")] {
                std::process::Command::new("git").args(["-C", r, "config", k, v]).status().unwrap();
            }
            scm::commit(r, "First", true).unwrap();
            std::fs::write(b, "changed").unwrap();
            let line = timeline(r, b).unwrap();
            assert_eq!((line.len(), line[0].what.as_str()), (1, "First"));
            restore(r, b, &line[0].id).unwrap();
            assert_eq!(std::fs::read_to_string(b).unwrap(), "two = 2\n");
            assert!(bytes_of(Path::new(b), "git:--help").is_err());
            let _ = std::fs::remove_dir_all(shelf(Path::new(b)).unwrap());
        }
        std::fs::remove_dir_all(&d).unwrap();
    }
}
