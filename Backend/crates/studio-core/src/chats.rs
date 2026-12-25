//! The AI assistant's saved sessions: one JSON file each in
//! ~/.taricha/chats, readable only by the user. They stay on
//! this computer; deleting a session deletes its file.

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Attached images are stored in the session, so files can be large.
const MAX_BYTES: usize = 100 * 1024 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Chat {
    pub id: String,
    pub title: String,
    /// Milliseconds since 1970.
    pub updated: u64,
    /// What the UI needs to show and continue the chat.
    pub messages: Vec<serde_json::Value>,
}

/// A session in the list, without its messages.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ChatInfo {
    pub id: String,
    pub title: String,
    pub updated: u64,
}

fn folder() -> Result<PathBuf> {
    Ok(crate::custom::studio_dir().context("no home folder")?.join("chats"))
}

/// The id becomes a file name, so only letters, digits and dashes are allowed.
fn file(dir: &Path, id: &str) -> Result<PathBuf> {
    let ok = (1..=64).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-');
    anyhow::ensure!(ok, "bad session id");
    Ok(dir.join(format!("{id}.json")))
}

/// Saved sessions, newest first. Files that can't be read are left out.
pub fn list() -> Result<Vec<ChatInfo>> {
    list_in(&folder()?)
}
pub fn read(id: &str) -> Result<Chat> {
    read_in(&folder()?, id)
}
pub fn save(chat: &Chat) -> Result<()> {
    save_in(&folder()?, chat)
}
pub fn delete(id: &str) -> Result<()> {
    delete_in(&folder()?, id)
}

fn list_in(dir: &Path) -> Result<Vec<ChatInfo>> {
    let files = std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "json")).collect();
    let read = crate::par_map(files, |path: PathBuf| {
        // Skips over the messages without keeping them.
        let info: ChatInfo = serde_json::from_reader(std::io::BufReader::new(std::fs::File::open(&path).ok()?)).ok()?;
        file(dir, &info.id).is_ok_and(|p| p == path).then_some(info)
    });
    let mut out: Vec<ChatInfo> = read.into_iter().flatten().collect();
    out.sort_by_key(|c| std::cmp::Reverse(c.updated));
    Ok(out)
}

fn read_in(dir: &Path, id: &str) -> Result<Chat> {
    let text = std::fs::read_to_string(file(dir, id)?).context("couldn't open the saved session")?;
    serde_json::from_str(&text).context("the saved session is damaged")
}

fn save_in(dir: &Path, chat: &Chat) -> Result<()> {
    let path = file(dir, &chat.id)?;
    let text = serde_json::to_vec(chat)?;
    anyhow::ensure!(text.len() <= MAX_BYTES, "this session is over 100 MB, too large to save");
    crate::write_private(&path, &text).context("couldn't save the session")
}

fn delete_in(dir: &Path, id: &str) -> Result<()> {
    match std::fs::remove_file(file(dir, id)?) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e).context("couldn't delete the session"),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saves_lists_reads_and_deletes() {
        let dir = std::env::temp_dir().join(format!("taricha-chats-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        assert!(list_in(&dir).unwrap().is_empty());
        let mut a = Chat { id: "a-1".into(), title: "Bracket".into(), updated: 1, messages: vec![serde_json::json!({ "role": "user", "content": "hi" })] };
        save_in(&dir, &a).unwrap();
        save_in(&dir, &Chat { id: "b".into(), title: "Board".into(), updated: 2, messages: vec![] }).unwrap();
        std::fs::write(dir.join("broken.json"), "{").unwrap();
        a.updated = 3;
        save_in(&dir, &a).unwrap();
        assert_eq!(list_in(&dir).unwrap().iter().map(|c| c.id.as_str()).collect::<Vec<_>>(), ["a-1", "b"]);
        assert_eq!(read_in(&dir, "a-1").unwrap(), a);
        delete_in(&dir, "a-1").unwrap();
        delete_in(&dir, "a-1").unwrap();
        assert!(read_in(&dir, "a-1").is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn ids_cannot_leave_the_folder() {
        for bad in ["", "../x", "a/b", "a\\b", "a.b", "C:x"] {
            assert!(file(Path::new("/d"), bad).is_err(), "{bad}");
        }
    }
}
