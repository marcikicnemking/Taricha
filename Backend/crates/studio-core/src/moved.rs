//! Carries over what a version from before the app was called Taricha kept
//! under its first name. Can go once nobody has such a version any more.

use std::path::Path;

/// Settings, chats, versions of files, and what the page keeps (`page` is the
/// app's identifier). Before anything reads them. Never replaces anything.
pub fn from_the_first_name(page: &str) {
    let Some(home) = crate::home_dir() else { return };
    let home = Path::new(&home);
    if carry(&home.join(".universal-creation-studio"), &home.join(".taricha")) {
        // A list of files with their old places; it is made again.
        let _ = std::fs::remove_file(home.join(".taricha/found.json"));
    }
    let data = match std::env::var_os("LOCALAPPDATA") {
        Some(d) if cfg!(windows) => d.into(),
        _ => home.join(".local/share"),
    };
    carry(&data.join("studio.universal.creation"), &data.join(page));
    // Only the window helper was in it, and that is written again.
    let _ = std::fs::remove_dir_all(data.join("UniversalCreationStudio"));
}

/// True when it is in its new place now, and wasn't before.
fn carry(old: &Path, new: &Path) -> bool {
    if !old.is_dir() || new.exists() {
        return false;
    }
    // A version that has just closed may hold it for a moment.
    for _ in 0..20 {
        if std::fs::rename(old, new).is_ok() {
            return true;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    // Something still holds it: work with a copy, and leave the old one there.
    copy(old, new).is_ok()
}

fn copy(old: &Path, new: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(new)?;
    for e in std::fs::read_dir(old)?.flatten() {
        let to = new.join(e.file_name());
        if e.file_type()?.is_dir() {
            copy(&e.path(), &to)?;
        } else {
            let _ = std::fs::copy(e.path(), to); // a locked one is only a cache
        }
    }
    Ok(())
}

/// The add-on as Blender had it before: two of them would both link.
pub(crate) fn old_blender_addon(folder: &Path) {
    for name in ["ucs_link.py", "ucs_link_code.py", "ucs_link.key", "ucs_link_opengl.txt"] {
        let _ = std::fs::remove_file(folder.join(name));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn carries_over_once_and_replaces_nothing() {
        let dir = std::env::temp_dir().join(format!("taricha-moved-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (old, new) = (dir.join("old"), dir.join("new"));
        std::fs::create_dir_all(old.join("chats")).unwrap();
        std::fs::write(old.join("chats/a.json"), "mine").unwrap();
        copy(&old, &dir.join("copy")).unwrap();
        assert_eq!(std::fs::read_to_string(dir.join("copy/chats/a.json")).unwrap(), "mine");
        assert!(carry(&old, &new) && !old.exists());
        assert_eq!(std::fs::read_to_string(new.join("chats/a.json")).unwrap(), "mine");
        std::fs::create_dir_all(old.join("chats")).unwrap();
        std::fs::write(old.join("chats/a.json"), "other").unwrap();
        assert!(!carry(&old, &new));
        assert_eq!(std::fs::read_to_string(new.join("chats/a.json")).unwrap(), "mine");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
