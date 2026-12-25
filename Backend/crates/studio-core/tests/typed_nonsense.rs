//! Everything a user can type, filled with things meant to break the app or to
//! get out of the project folder. Nothing may crash, hang or change a file
//! outside the folder. A process of its own: it moves the home folder.

use std::collections::HashMap;
use std::path::Path;
use std::sync::mpsc;
use std::time::{Duration, Instant};
use studio_core::*;

fn nasty() -> Vec<String> {
    let mut all: Vec<String> = [
        "", " ", ".", "..", "/", "\\", "../canary.txt", "..\\canary.txt", "../../../../etc/passwd", "sub/../../canary.txt", "/etc/passwd",
        "C:\\Windows\\win.ini", "\\\\?\\C:\\Windows", "\\\\server\\share\\x", "//server/share/x", "file:///etc/passwd", "~", "$HOME", "%USERPROFILE%",
        "a\0b", "a\nb", "a\r\nb", "\u{1b}[2J", "\u{202e}gnp.exe", "\u{feff}", "👩‍👩‍👧‍👦", "e\u{301}\u{301}\u{301}", "ſ", "İ", "NUL", "con.txt", "COM1", "x.", "x:hidden.exe", "-rf", "--",
        "--upload-pack=touch canary.txt", "--output=../canary.txt", "-F../canary.txt", "$(touch ../canary.txt)", "`touch ../canary.txt`", "; rm -rf ..", "& del ..", "| cat",
        "'; DROP TABLE x; --", "\"", "'", "\"\"\"", "'''", "<img src=x onerror=alert(1)>", "</script><script>alert(1)</script>", "{{7*7}}", "%s%s%n", "{0}", "$1$2${name}",
        "(((((a+)+)+)+)+)$", "[", "(?R)", "nan", "inf", "-0", "1e999", "99999999999999999999999999", "0x", "1/0", "a = a", "a = b\nb = a", "x = 9^9^9^9^9", "x = 2 ** 999999999",
        "x = __import__('os').system('touch ../canary.txt')", "x = 1); import os; os.system('x'); (", "x = 1 in ''; quit", "t = 1", "import = 1", "x = sqrt(-1)", "x = 1 mm + 1 kg", "[[]]", "{", "null", "true",
    ].iter().map(|s| s.to_string()).collect();
    all.push("a".repeat(500_000));
    all.push("(".repeat(100_000));
    all.push(format!("x = {}1{}", "(".repeat(50_000), ")".repeat(50_000)));
    all.push(format!("x = {}1", "-".repeat(50_000)));
    all.push(format!("x = 1{}", " + 1".repeat(50_000)));
    all.push((0..20_000).map(|i| format!("a{} = a{} * 2\n", i + 1, i)).collect());
    all.push("[".repeat(100_000));
    all.push("é\n".repeat(50_000));
    all
}

/// Runs `f` beside the test and reports a crash or more than `most` seconds.
fn guarded(what: &str, input: &str, wrong: &mut Vec<String>, f: impl FnOnce() + Send + 'static) {
    let (tx, rx) = mpsc::channel();
    let from = Instant::now();
    let short: String = input.chars().take(40).collect();
    // The stack a Tauri command gets.
    std::thread::Builder::new().stack_size(2 << 20).spawn(move || {
        let ok = std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).is_ok();
        let _ = tx.send(ok);
    }).unwrap();
    match rx.recv_timeout(Duration::from_secs(20)) {
        Ok(true) if from.elapsed() > Duration::from_secs(4) => wrong.push(format!("{what} took {:?} for {short:?}", from.elapsed())),
        Ok(true) => {}
        Ok(false) => wrong.push(format!("{what} crashed on {short:?}")),
        Err(_) => wrong.push(format!("{what} hangs on {short:?}")),
    }
}

fn fresh(root: &Path) {
    let _ = std::fs::remove_dir_all(root);
    std::fs::create_dir_all(root.join("sub")).unwrap();
    std::fs::write(root.join("a.txt"), "one two\n").unwrap();
}

#[test]
fn typed_nonsense_breaks_nothing() {
    let top = std::env::temp_dir().join(format!("taricha-nonsense-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&top);
    let (root, home) = (top.join("project"), top.join("home"));
    std::fs::create_dir_all(&home).unwrap();
    std::env::set_var("HOME", &home);
    std::env::set_var("USERPROFILE", &home);
    std::env::set_current_dir(&home).unwrap(); // what `..` and such are taken from
    let canary = top.join("canary.txt");
    std::fs::write(&canary, "alive").unwrap();
    std::fs::write(home.join("own.txt"), "alive").unwrap();
    let mut wrong = Vec::new();

    for n in nasty() {
        fresh(&root);
        let r = root.to_string_lossy().to_string();
        let a = root.join("a.txt").to_string_lossy().to_string();
        macro_rules! go { ($what:literal, |$n:ident, $r:ident, $a:ident| $body:block) => {{
            let ($n, $r, $a) = (n.clone(), r.clone(), a.clone());
            let _ = (&$r, &$a);
            guarded($what, &n, &mut wrong, move || { $body });
        }}; }
        go!("project", |n, r, a| {
            let _ = project::new_file(&r, &r, &n, "empty");
            let _ = project::new_file(&r, &r, "b.txt", &n);
            let _ = project::new_file(&r, &n, "b.txt", "empty");
            let _ = project::new_folder(&r, &r, &n);
            let _ = project::new_project(&r, &n);
            let _ = project::rename(&r, &a, &n);
            let _ = project::rename(&r, &n, "c.txt");
            let _ = project::move_to(&r, &a, &n);
            let _ = project::move_into(&r, &n, &a);
            let _ = project::duplicate(&r, &n);
            let _ = project::add(&r, &r, std::slice::from_ref(&n));
            let _ = project::untrash(&r, &a, &n);
            let _ = project::path_text(&n);
        });
        // Only what is outside the folder: a real trash is no place for a test.
        if !root.join(&n[..n.len().min(200).min(n.char_indices().nth(150).map_or(n.len(), |x| x.0))]).exists() {
            go!("trash", |n, r, _a| { let _ = project::trash(&r, &n); });
        }
        go!("versions", |n, r, a| {
            let _ = versions::open(&r, &n);
            let _ = versions::save(&r, &n, "x", "");
            if let Ok(t) = versions::open(&r, &a) { let _ = versions::save(&r, &a, &n, &t.stamp); }
            let _ = versions::version_text(&r, &a, &n);
            let _ = versions::restore(&r, &a, &n);
            let _ = versions::copy(&r, &a, &n);
            let _ = versions::timeline(&r, &n);
            let _ = versions::places(&r, &n, false);
            let _ = versions::places(&r, &n, true);
            let _ = versions::replace(&r, std::slice::from_ref(&a), "one", &n, true);
            let _ = versions::replace(&r, std::slice::from_ref(&a), &n, "z", false);
            let _ = versions::replace(&r, std::slice::from_ref(&n), "a", "z", false);
            // Many places, each getting the text.
            std::fs::write(Path::new(&r).join("many.txt"), "ab".repeat(500_000)).unwrap();
            let _ = versions::replace(&r, &["many.txt".to_string(), Path::new(&r).join("many.txt").to_string_lossy().to_string()][1..], "a", &n, false);
        });
        go!("chats", |n, _r, _a| {
            let _ = chats::read(&n);
            let _ = chats::delete(&n);
            let _ = chats::save(&chats::Chat { id: n.clone(), title: n.clone(), updated: 1, messages: vec![] });
            chats::save(&chats::Chat { id: "ok-1".into(), title: n.clone(), updated: u64::MAX, messages: vec![serde_json::json!({ "content": n })] }).unwrap();
            assert_eq!(chats::read("ok-1").unwrap().title, n);
        });
        go!("custom", |n, r, _a| {
            for kind in [custom::Kind::Skill, custom::Kind::Prompt] {
                let _ = custom::create(kind, &n, &n, &n);
            }
            let _ = custom::read(Some(&r), &n);
            let _ = custom::remove(&n);
            let _ = custom::add_plugin(&n);
        });
        go!("formulas", |n, r, _a| {
            for t in [0.0, f64::NAN, f64::INFINITY] { glue::formula::work(&n, t); }
            for tool in ["blender", "openscad", "matlab", "ngspice", "godot", "solidworks", &n] {
                let _ = glue::formula::write(&n, 1.0, glue::formula::target(tool).0);
            }
            for e in ["py", "m", "scad", "cir", "csv"] { glue::formula::from_code(&n, e); }
            glue::formula::with_inputs(&n, &HashMap::from([("a".to_string(), f64::NAN), (n.clone(), 1.0)]));
            glue::formula::printed(&n);
            let _ = formulas::keep(&n);
            let _ = formulas::take(&n);
            let _ = formulas::write(&n, "a = 1", 0.0, &r);
            let _ = formulas::write("openscad", &n, 0.0, &r);
            let _ = formulas::table(&n);
            let _ = formulas::solver_text(&n);
            let _ = formulas::pack_lines(&n, &HashMap::new());
            let _ = formulas::pack_lines("mechanical", &HashMap::from([("torque".to_string(), n.clone()), ("shaft_material".to_string(), n.clone())]));
        });
        go!("connect", |n, r, a| {
            let _ = connect::ways(&n, &n);
            let _ = connect::example("blender", Path::new(&n));
            connect::own_path(&n);
            for (from, to, file, unit) in [(n.as_str(), "blender", a.as_str(), "mm"), ("vscode", n.as_str(), a.as_str(), ""), ("vscode", "blender", n.as_str(), ""), ("openscad", "blender", a.as_str(), n.as_str())] {
                if let Ok(c) = serde_json::from_value::<connect::Connection>(serde_json::json!({ "id": n, "group": n, "from": from, "to": to, "file": file, "unit": unit, "up": n, "all": false, "parts": [n], "made": null })) {
                    let _ = connect::check(&c);
                }
            }
            let _ = r;
        });
        go!("files", |n, r, _a| {
            let _ = files::info(Path::new(&n));
            let _ = files::info(&Path::new(&r).join(&n));
            // Of an unknown kind, so nothing opens here.
            if !n.contains(['.', '/']) { assert!(files::open(Path::new(&n)).is_err()); }
            let _ = files::run(usize::MAX, Path::new(&n), &Default::default());
            launch::can_open(&n);
        });
        go!("scm", |n, r, a| {
            let _ = scm::status(&n);
            let _ = scm::diff(&r, &n, false);
            let _ = scm::file_at(Path::new(&a), &n);
        });
        assert_eq!(std::fs::read_to_string(&canary).unwrap(), "alive", "after {:?}", n.chars().take(60).collect::<String>());
        assert_eq!(std::fs::read_to_string(home.join("own.txt")).unwrap(), "alive");
        // Nothing new beside the project either.
        let mut beside: Vec<_> = std::fs::read_dir(&top).unwrap().flatten().map(|e| e.file_name()).collect();
        beside.sort();
        assert_eq!(beside, ["canary.txt", "home", "project"], "after {:?}", n.chars().take(60).collect::<String>());
    }

    // Git gets typed text too: a message, and names that look like options.
    if std::process::Command::new("git").arg("--version").output().is_ok() {
        fresh(&root);
        let r = root.to_string_lossy().to_string();
        scm::init(&r).unwrap();
        for n in nasty().into_iter().filter(|n| n.len() < 5000) {
            let (rr, nn) = (r.clone(), n.clone());
            guarded("commit", &n, &mut wrong, move || {
                let _ = std::fs::write(Path::new(&rr).join("a.txt"), &nn);
                let _ = scm::stage(&rr, std::slice::from_ref(&nn));
                let _ = scm::unstage(&rr, std::slice::from_ref(&nn));
                let _ = scm::discard(&rr, std::slice::from_ref(&nn));
                let _ = scm::commit(&rr, &nn, true);
                let _ = scm::compare(&rr, &nn, true);
            });
            assert_eq!(std::fs::read_to_string(&canary).unwrap(), "alive", "git after {n:?}");
        }
        assert!(scm::log(&r, 100).unwrap().len() > 5, "ordinary odd messages are committed");
    }
    let _ = std::fs::remove_dir_all(&top);
    assert!(wrong.is_empty(), "{} problems:\n{}", wrong.len(), wrong.join("\n"));
}
