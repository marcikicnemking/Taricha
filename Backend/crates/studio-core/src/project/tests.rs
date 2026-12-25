use super::*;

fn dir(name: &str) -> PathBuf {
    let base = std::env::var("TARICHA_TEST_DIR").map(PathBuf::from).unwrap_or_else(|_| std::env::temp_dir());
    let d = base.join(format!("taricha-project-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}
fn s(p: &Path) -> &str {
    p.to_str().unwrap()
}

#[test]
fn nothing_is_replaced_and_nothing_leaves_the_folder() {
    let d = dir("safe");
    let (root, out) = (d.join("work"), d.join("secret.txt"));
    std::fs::create_dir(&root).unwrap();
    std::fs::write(&out, "mine").unwrap();
    let r = s(&root);
    let a = new_file(r, r, "a.txt", "").unwrap();
    assert!(new_file(r, r, "a.txt", "").is_err() && new_folder(r, r, "a.txt").is_err());
    std::fs::write(&a, "one").unwrap();
    assert_eq!(name_of(&duplicate(r, s(&a)).unwrap()), "a (2).txt");
    assert!(rename(r, s(&a), "a (2).txt").is_err());
    let up = rename(r, s(&a), "A.txt").unwrap();
    assert_eq!(std::fs::read_to_string(&up).unwrap(), "one");
    // Outside, also by a way around.
    let around = root.join("..").join("secret.txt");
    for bad in [s(&out), s(&around), r, "/", "..", ""] {
        assert!(rename(r, bad, "x").is_err() && duplicate(r, bad).is_err() && trash(r, bad).is_err(), "{bad}");
    }
    assert!(new_file(r, s(&d), "x", "").is_err() && add(r, s(&d), &[s(&up).into()]).is_err());
    assert!(new_file("/", "/", "x", "").is_err());
    for bad in ["", " ", "..", "a/b", "a\\b", "con", "LPT1.txt", "x.", "a:b", "a\nb"] {
        assert!(new_file(r, r, bad, "").is_err(), "{bad:?}");
    }
    #[cfg(unix)]
    if std::os::unix::fs::symlink(&d, root.join("link")).is_ok() {
        assert!(new_file(r, s(&root.join("link")), "x", "").is_err());
        assert!(rename(r, s(&root.join("link/secret.txt")), "x").is_err());
    }
    // From outside in, twice; never into itself.
    assert_eq!(name_of(&add(r, r, &[s(&out).into()]).unwrap()[0]), "secret.txt");
    assert_eq!(name_of(&add(r, r, &[s(&out).into()]).unwrap()[0]), "secret (2).txt");
    assert!(add(r, r, &[s(&d).into()]).is_err());
    assert_eq!(std::fs::read_to_string(&out).unwrap(), "mine");
    std::fs::remove_dir_all(&d).unwrap();
}

/// A project from someone else can hold links. Its files are read and written
/// for the user, so a link must not lead to the user's other files.
#[cfg(unix)]
#[test]
fn a_link_leads_nowhere() {
    use crate::{scm, versions};
    let d = dir("links");
    let (root, out) = (d.join("work"), d.join("secret.txt"));
    std::fs::create_dir(&root).unwrap();
    let (r, note) = (s(&root), root.join("note.txt"));
    let link = |to: &str, name: &str| std::os::unix::fs::symlink(d.join(to), root.join(name)).unwrap();
    std::fs::write(&note, "theirs").unwrap();
    scm::init(r).unwrap();
    scm::commit(r, "x", true).unwrap();
    let old = format!("git:{}", scm::log(r, 1).unwrap()[0].hash);
    std::fs::remove_file(&note).unwrap();
    std::fs::write(&out, "mine").unwrap();
    link("secret.txt", "note.txt");
    let mut wrong = Vec::new();
    let mut check = |what: &str, fine: bool| {
        if !fine || std::fs::read(&out).unwrap() != b"mine" {
            wrong.push(what.to_string());
            std::fs::write(&out, "mine").unwrap();
        }
    };
    let refused = |e: Option<anyhow::Error>| e.is_some_and(|e| e.to_string().contains("is a link"));
    check("open", refused(versions::open(r, s(&note)).err()));
    check("save", refused(versions::save(r, s(&note), "x", "").err()));
    check("restore", refused(versions::restore(r, s(&note), &old).err()));
    check("replace", versions::replace(r, &[s(&note).into()], "mine", "x", true).is_err());
    check("compare", versions::compare(r, s(&note), &old).unwrap().new_size.is_none());
    check("compare in source control", scm::compare(r, "note.txt", false).unwrap().new_size.is_none());
    link("secret.txt", "new.txt");
    check("a new file in source control", !scm::diff(r, "new.txt", false).unwrap().diff.contains("mine"));
    link("secret.txt", ".work.zip.part");
    check("zip", zip(r).is_ok());
    link("nothing", "a.stl");
    check("a free name", files::free_name(&root.join("a.scad"), "stl", &[]) == root.join("a-1.stl"));
    link("nothing", "b-motion.csv");
    check("two free names", files::two_names(&root.join("b.py"), "-motion", "glb", "csv").0 == root.join("b-motion-1.glb"));
    std::fs::remove_file(root.join(".gitignore")).unwrap();
    link("nothing", ".gitignore");
    check("ignore list", scm::skip_backups(r).is_err() && scm::init(r).is_ok() && !d.join("nothing").exists());
    // Another name for the link is fine: that is the link itself.
    check("rename", rename(r, s(&note), "other.txt").is_ok_and(|p| p.is_symlink()));
    assert!(wrong.is_empty(), "these got through: {wrong:?}");
    std::fs::remove_dir_all(&d).unwrap();
}

#[test]
fn knows_files_with_passwords() {
    for yes in [".env", ".ENV.local", ".envrc", "prod.env", ".npmrc", ".git-credentials", "id_ecdsa", "Server.PFX", "a.key"] {
        assert!(secret(yes), "{yes}");
    }
    for no in [".env.example", ".env.local.example", "id_rsa.pub", "keys.txt", "environment.py", "pem", ".gitignore"] {
        assert!(!secret(no), "{no}");
    }
}

#[test]
fn a_project_and_its_starters() {
    let d = dir("new");
    let p = new_project(s(&d), "Robot arm").unwrap();
    assert!(p.join("exports").is_dir() && new_project(s(&d), "Robot arm").is_err());
    for x in STARTERS {
        assert!(x.app.is_empty() || crate::KNOWN_TOOLS.iter().any(|(id, _)| *id == x.app), "{}", x.app);
        let f = new_file(s(&p), s(&p.join("code")), &format!("my {}", x.id), x.id).unwrap();
        assert!(f.metadata().unwrap().len() > 0 && name_of(&f).ends_with(&x.file[x.file.find('.').unwrap()..]), "{f:?}");
        // The app it is for can run it, or it goes there over a connection.
        let runs = files::runs_for(&f).any(|(id, _)| files::run_tool(id) == x.app);
        assert!(runs || x.app.is_empty() || x.file.ends_with(".py"), "{}", x.id);
    }
    let copy = duplicate(s(&d), s(&p)).unwrap();
    assert!(copy.join("code/my cube.py").is_file(), "{copy:?}");
    std::fs::remove_dir_all(&d).unwrap();
}

#[test]
fn finds_names_and_text() {
    let d = dir("find");
    for (f, t) in [("sub/Gear.txt", "x"), ("notes.md", "first\n the big GEAR turns\n"), ("node_modules/gear.js", "gear"), ("pic.bin", "gear\0"), ("other.txt", "no")] {
        std::fs::create_dir_all(d.join(f).parent().unwrap()).unwrap();
        std::fs::write(d.join(f), t).unwrap();
    }
    let find = Arc::new(Search::default());
    let old = find.start(s(&d), "other").unwrap();
    let turn = find.start(s(&d), "gear").unwrap();
    assert!(find.more(old, 0).hits.is_empty());
    let mut got = Vec::new();
    loop {
        let f = find.more(turn, got.len());
        got.extend(f.hits);
        if f.done { break; }
    }
    let mut names: Vec<_> = got.iter().map(|h| (h.name.as_str(), h.line, h.text.as_str())).collect();
    names.sort();
    assert_eq!(names, [("Gear.txt", None, ""), ("notes.md", Some(2), "the big GEAR turns")]);
    std::fs::remove_dir_all(&d).unwrap();
}

#[test]
fn packs_what_python_can_unpack() {
    let d = dir("zip").join("Mój project");
    std::fs::create_dir_all(d.join("sub")).unwrap();
    std::fs::write(d.join("sub/ž.txt"), "text ".repeat(100_000)).unwrap();
    std::fs::write(d.join("empty.txt"), "").unwrap();
    std::fs::write(d.join(".env"), "KEY=1").unwrap();
    zip(s(&d)).unwrap();
    let z = zip(s(&d)).unwrap();
    assert!(z.path.ends_with("Mój project (2).zip") && z.files == 2 && z.left_out == [".env"], "{z:?}");
    assert_eq!(z.size, std::fs::metadata(&z.path).unwrap().len());
    let look = "import sys,zipfile;z=zipfile.ZipFile(sys.argv[1]);assert z.testzip() is None;print(sorted((i.filename,i.file_size,i.date_time[0]>2020) for i in z.infolist()))";
    if let Some(o) = crate::links::find_program(&["python3"]).and_then(|p| std::process::Command::new(p).args(["-c", look, &z.path]).env("PYTHONIOENCODING", "utf-8").output().ok()) {
        assert_eq!(String::from_utf8_lossy(&o.stdout).trim(), "[('Mój project/empty.txt', 0, True), ('Mój project/sub/ž.txt', 500000, True)]", "{}", String::from_utf8_lossy(&o.stderr));
    }
    std::fs::remove_dir_all(d.parent().unwrap()).unwrap();
}

/// Prints how long each click takes. TARICHA_TEST_DIR picks the drive; a
/// deleted file goes to the real recycle bin.
#[test]
#[ignore]
fn how_fast() {
    let d = dir("fast");
    let r = s(&d).to_string();
    let time = |what: &str, f: &mut dyn FnMut()| {
        let t = Instant::now();
        f();
        println!("{what}: {:?}", t.elapsed());
    };
    time("places", &mut || drop(places()));
    time("new file", &mut || drop(new_file(&r, &r, "a", "cube").unwrap()));
    time("new folder", &mut || drop(new_folder(&r, &r, "sub").unwrap()));
    time("new project", &mut || drop(new_project(&r, "p1").unwrap()));
    std::fs::write(d.join("big.bin"), vec![7u8; 10_000_000]).unwrap();
    time("add 10 MB", &mut || drop(add(&r, s(&d.join("sub")), &[s(&d.join("big.bin")).into()]).unwrap()));
    time("duplicate", &mut || drop(duplicate(&r, s(&d.join("a.py"))).unwrap()));
    time("rename", &mut || drop(rename(&r, s(&d.join("a.py")), "b.py").unwrap()));
    for i in 0..300 { std::fs::write(d.join(format!("sub/f{i}.txt")), format!("line\nword{i}\n")).unwrap(); }
    time("list 300 files", &mut || drop(crate::list_dir(s(&d.join("sub"))).unwrap()));
    let find = Arc::new(Search::default());
    time("first find", &mut || { let t = find.start(&r, "word7").unwrap(); while find.more(t, 0).hits.is_empty() {} });
    time("whole search", &mut || { let t = find.start(&r, "nothing at all").unwrap(); while !find.more(t, 0).done {} });
    time("zip", &mut || println!("{:?}", zip(&r).unwrap()));
    let (mut bin_b, mut bin_p) = (String::new(), String::new());
    time("delete", &mut || bin_b = trash(&r, s(&d.join("b.py"))).unwrap());
    time("delete a folder", &mut || bin_p = trash(&r, s(&d.join("p1"))).unwrap());
    assert!(!d.join("b.py").exists() && !d.join("p1").exists());
    time("take back a file", &mut || untrash(&r, s(&d.join("b.py")), &bin_b).unwrap());
    time("take back a folder", &mut || untrash(&r, s(&d.join("p1")), &bin_p).unwrap());
    assert!(d.join("b.py").metadata().unwrap().len() > 0 && d.join("p1/code").is_dir());
    time("move", &mut || drop(move_into(&r, s(&d.join("sub")), s(&d.join("b.py"))).unwrap()));
    let f = s(&d.join("sub/f1.txt")).to_string();
    time("open text", &mut || drop(crate::versions::open(&r, &f).unwrap()));
    time("save text", &mut || drop(crate::versions::save(&r, &f, "x", "").unwrap()));
    time("timeline", &mut || drop(crate::versions::timeline(&r, &f).unwrap()));
    time("find in 300 files to replace", &mut || drop(crate::versions::places(&r, "word", true).unwrap()));
    std::fs::remove_dir_all(&d).unwrap();
}
