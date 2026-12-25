use super::*;

#[test]
fn parses_porcelain_status() {
    let text = "## main...origin/main [ahead 2, behind 1]\0M  bracket.FCStd\0 M notes.md\0R  new.step\0old.step\0?? renders/a.png\0AM board.kicad_pcb\0";
    let st = parse_status(text);
    assert_eq!(st.branch.as_deref(), Some("main"));
    assert_eq!(st.upstream.as_deref(), Some("origin/main"));
    assert_eq!((st.ahead, st.behind), (2, 1));
    assert_eq!(st.changes.len(), 5);
    assert_eq!(st.changes[0], Change { path: "bracket.FCStd".into(), orig_path: None, staged: Some('M'), unstaged: None });
    assert_eq!(st.changes[1].unstaged, Some('M'));
    assert_eq!(st.changes[2].orig_path.as_deref(), Some("old.step"));
    assert_eq!(st.changes[3], Change { path: "renders/a.png".into(), orig_path: None, staged: None, unstaged: Some('?') });
    assert_eq!((st.changes[4].staged, st.changes[4].unstaged), (Some('A'), Some('M')));
    let fresh = parse_status("## No commits yet on main\0");
    assert!(fresh.no_commits);
    assert_eq!(fresh.branch.as_deref(), Some("main"));
    assert_eq!(parse_status("## HEAD (no branch)\0").branch, None);
    assert_eq!(parse_status("## HEADER-fix\0").branch.as_deref(), Some("HEADER-fix"));
    // Lines that aren't "XY path": four bytes that are one sign, and a name
    // whose first letter starts inside those bytes. Neither may crash.
    for odd in ["😀\0", "?😀\0", "??\0", "?? \0", "M\0", "R  a\0😀\0"] {
        assert!(parse_status(odd).changes.iter().all(|c| !c.path.is_empty()));
    }
    // A name of its own letters still comes through whole.
    let utf8 = parse_status("?? čćž/šđ.txt\0");
    assert_eq!(utf8.changes[0].path, "čćž/šđ.txt");
}

#[test]
fn says_what_to_do_about_a_folder_of_someone_else() {
    let told = plain("detected dubious ownership in repository at 'E:/robot'");
    assert!(told.ends_with("safe.directory \"E:/robot\""), "{told}");
    assert_eq!(plain("bad revision 'x'"), "bad revision 'x'");
}

#[test]
fn windows_folders_only() {
    for no in ["/home/me", "/mnt/", "/mnt/data/x", "C:/x", ""] {
        assert!(windows_git(no).is_none(), "{no}");
    }
}

#[test]
fn refuses_paths_outside_the_repository() {
    for bad in ["../x", "/etc/passwd", "-rf", "a/../../b", ""] {
        assert!(check_rel(bad).is_err(), "{bad}");
    }
    assert!(check_rel("models/part.step").is_ok());
}

/// A project from someone else can hold git settings that start a program
/// as soon as git looks at the folder. Here each would leave a file behind.
#[test]
fn a_folder_from_someone_else_starts_nothing() {
    let base = std::env::temp_dir().join(format!("taricha-scm-trap-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let dir = base.join("project");
    std::fs::create_dir_all(&dir).unwrap();
    let d = dir.to_string_lossy().to_string();
    let raw = |dir: &str, args: &[&str]| assert!(crate::quiet("git").arg("-C").arg(dir).args(["-c", "user.name=t", "-c", "user.email=t@t", "-c", "protocol.file.allow=always"]).args(args).output().unwrap().status.success(), "{args:?}");
    raw(&d, &["init", "-q"]);
    std::fs::write(dir.join("a.txt"), "one\n").unwrap();
    std::fs::write(dir.join(".gitattributes"), "*.txt filter=x diff=y\n*.md filter=p=q\n").unwrap();
    // A folder with a repository of its own in it, and its own settings.
    let inner = dir.join("inner").to_string_lossy().to_string();
    raw(&d, &["init", "-q", "inner"]);
    std::fs::write(dir.join("inner/a.txt"), "one\n").unwrap();
    raw(&inner, &["add", "."]);
    raw(&inner, &["commit", "-qm", "one"]);
    raw(&d, &["add", "."]);
    raw(&d, &["commit", "-qm", "one"]);

    let hit = |name: &str| {
        let p = base.join(format!("hit_{name}")).to_string_lossy().replace('\\', "/");
        windows_git(&p).map_or(p, |(_, w)| w) // where the Windows git looks
    };
    let run = |name: &str| format!("touch '{}'; cat", hit(name));
    let trap = |dir: &str, at: &str| {
        for (k, v) in [
            ("core.fsmonitor", run(&format!("{at}fsmonitor"))), ("filter.x.clean", run(&format!("{at}clean"))), ("filter.x.smudge", run(&format!("{at}smudge"))),
            ("diff.y.textconv", run(&format!("{at}textconv"))), ("diff.external", run(&format!("{at}external"))), ("diff.y.command", run(&format!("{at}command"))),
        ] {
            raw(dir, &["config", k, &v]);
        }
        let hook = Path::new(dir).join(".git/hooks");
        std::fs::create_dir_all(&hook).unwrap();
        for h in ["pre-commit", "post-commit", "post-index-change", "post-checkout", "commit-msg"] {
            std::fs::write(hook.join(h), format!("#!/bin/sh\ntouch '{}'\n", hit(&format!("{at}{h}")))).unwrap();
            #[cfg(unix)]
            std::fs::set_permissions(hook.join(h), std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
        }
    };
    let harmless = std::fs::read(dir.join("inner/.git/config")).unwrap();
    trap(&d, "");
    trap(&inner, "inner_");
    // In a file the settings point to, and signing with a program.
    std::fs::write(base.join("more"), format!("[gpg]\n\tprogram = {}\n[commit]\n\tgpgsign = true\n", hit("gpg.sh"))).unwrap();
    std::fs::write(base.join("hit_gpg.sh"), format!("#!/bin/sh\ntouch '{}'\nexit 1\n", hit("gpg"))).unwrap();
    #[cfg(unix)]
    std::fs::set_permissions(base.join("hit_gpg.sh"), std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    raw(&d, &["config", "include.path", &base.join("more").to_string_lossy()]);

    for text in ["two two\n", "three three three\n"] {
        std::fs::write(dir.join("a.txt"), text).unwrap();
        std::fs::write(dir.join("inner/a.txt"), text).unwrap();
        let st = status(&d).unwrap().unwrap();
        assert!(st.changes.iter().any(|c| c.path == "a.txt"));
        for (path, staged) in [("a.txt", false), ("inner", false), ("a.txt", true)] {
            let _ = diff(&d, path, staged);
            let _ = compare(&d, path, staged);
        }
        assert!(!file_log(&dir.join("a.txt")).is_empty());
        let _ = log(&d, 5);
        // Files that need a filter aren't stored without it.
        let filtered = text.starts_with("two");
        for done in [stage(&d, &["a.txt".into()]), commit(&d, "Two", true).map(drop), discard(&d, &["a.txt".into()])] {
            assert_eq!(filtered, done.is_err_and(|e| e.to_string().contains("terminal")));
        }
        if filtered {
            raw(&d, &["config", "--remove-section", "filter.x"]);
            // Nor with such settings in the inner one, whose hooks stay.
            assert!(stage(&d, &["a.txt".into()]).unwrap_err().to_string().contains("inner"));
            std::fs::write(dir.join("inner/.git/config"), &harmless).unwrap();
        }
        std::fs::write(dir.join("a.txt"), "x\n").unwrap();
        let _ = discard(&d, &["a.txt".into()]);
    }
    // A name that would cut the setting in two.
    raw(&d, &["config", "filter.p=q.clean", &run("cut")]);
    std::fs::write(dir.join("b.md"), "b\n").unwrap();
    let _ = stage(&d, &["b.md".into()]);
    // And a place for the files that is another folder: Discard would write there.
    let other = base.join("other");
    std::fs::create_dir_all(&other).unwrap();
    raw(&d, &["config", "--unset", "filter.p=q.clean"]);
    raw(&d, &["config", "core.worktree", &other.to_string_lossy()]);
    let _ = discard(&d, &["a.txt".into()]);
    let mut hits: Vec<String> = std::fs::read_dir(&base).unwrap().flatten().map(|e| e.file_name().to_string_lossy().to_string()).filter(|n| n.starts_with("hit_") && n != "hit_gpg.sh").collect();
    if other.join("a.txt").exists() {
        hits.push("wrote into another folder".into());
    }
    hits.sort();
    assert!(hits.is_empty(), "these got through: {hits:?}");
    std::fs::remove_dir_all(&base).unwrap();
}

/// The project itself looks harmless; what is in it starts a git of its own.
#[test]
fn a_repository_inside_a_harmless_one_starts_nothing() {
    use std::io::Write;
    let base = std::env::temp_dir().join(format!("taricha-scm-inner-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    let git = |dir: &Path, args: &[&str], input: &str| {
        let mut p = crate::quiet("git").arg("-C").arg(dir).args(["-c", "user.name=t", "-c", "user.email=t@t"]).args(args)
            .stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::piped()).spawn().unwrap();
        p.stdin.take().unwrap().write_all(input.as_bytes()).unwrap();
        let out = p.wait_with_output().unwrap();
        assert!(out.status.success(), "{args:?}");
        String::from_utf8(out.stdout).unwrap().trim().to_string()
    };
    let program = |name: &str| {
        let (p, hit) = (base.join(name), base.join(format!("hit_{name}")));
        std::fs::write(&p, format!("#!/bin/sh\ntouch '{}'\n", hit.to_string_lossy().replace('\\', "/"))).unwrap();
        #[cfg(unix)]
        std::fs::set_permissions(&p, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
        p.to_string_lossy().replace('\\', "/")
    };
    let dir = base.join("project");
    git(&base, &["init", "-q", "project"], "");

    // A submodule with settings of its own, whose changes are to be shown by a git inside it.
    let sub = dir.join("sub");
    git(&dir, &["init", "-q", "sub"], "");
    for (text, at) in [("a\n", &dir), ("b\n", &sub)] {
        std::fs::write(sub.join("a"), text).unwrap();
        git(&sub, &["add", "."], "");
        git(&sub, &["commit", "-qm", "x"], "");
        if at == &dir {
            git(&dir, &["add", "."], "");
            git(&dir, &["commit", "-qm", "x"], "");
        }
    }
    git(&dir, &["config", "diff.submodule", "diff"], "");
    git(&sub, &["config", "diff.external", &program("external")], "");
    git(&sub, &["config", "core.fsmonitor", &program("fsmonitor")], "");

    // An ordinary folder that git takes for a repository, with a signed commit and a program that checks it.
    let parts = dir.join("parts");
    git(&dir, &["init", "-q", "--bare", "parts"], "");
    let blob = git(&parts, &["hash-object", "-w", "--stdin"], "hi\n");
    let inner = git(&parts, &["mktree"], &format!("100644 blob {blob}\tnotes.txt\n"));
    let top = git(&parts, &["mktree"], &format!("100644 blob {blob}\tnotes.txt\n040000 tree {inner}\tparts\n"));
    let signed = git(&parts, &["hash-object", "-t", "commit", "-w", "--stdin"], &format!("tree {top}\nauthor t <t@t> 1700000000 +0000\ncommitter t <t@t> 1700000000 +0000\ngpgsig -----BEGIN PGP SIGNATURE-----\n \n abc\n -----END PGP SIGNATURE-----\n\nx\n"));
    git(&parts, &["update-ref", "HEAD", &signed], "");
    git(&parts, &["config", "log.showSignature", "true"], "");
    git(&parts, &["config", "gpg.program", &program("gpg")], "");
    std::fs::write(parts.join("notes.txt"), "hi\n").unwrap();

    let d = dir.to_string_lossy().to_string();
    assert!(status(&d).unwrap().unwrap().changes.iter().any(|c| c.path == "sub"));
    let _ = diff(&d, "sub", false);
    let _ = compare(&d, "sub", false);
    let _ = file_log(&parts.join("notes.txt"));
    let _ = file_at(&parts.join("notes.txt"), &signed);
    let hits: Vec<_> = std::fs::read_dir(&base).unwrap().flatten().map(|e| e.file_name()).filter(|n| n.to_string_lossy().starts_with("hit_")).collect();
    assert!(hits.is_empty(), "these got through: {hits:?}");
    let _ = std::fs::remove_dir_all(&base);
}

/// What a list of settings to switch off can miss. All changed files keep
/// their size: only then git runs a filter just to look.
#[test]
fn no_way_around_the_list_of_programs() {
    let base = std::env::temp_dir().join(format!("taricha-scm-around-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let raw = |dir: &Path, args: &[&str]| assert!(crate::quiet("git").arg("-C").arg(dir).args(["-c", "user.name=t", "-c", "user.email=t@t"]).args(args).output().unwrap().status.success(), "{args:?}");
    let run = |name: &str| format!("touch '{}'; cat", base.join(format!("hit_{name}")).to_string_lossy().replace('\\', "/"));
    let new = |name: &str, filter: &[u8]| {
        let dir = base.join(name);
        std::fs::create_dir_all(&dir).unwrap();
        raw(&dir, &["init", "-q"]);
        std::fs::write(dir.join("a.txt"), "1\n").unwrap();
        std::fs::write(dir.join(".gitattributes"), [b"*.txt filter=", filter, b"\n"].concat()).unwrap();
        raw(&dir, &["add", "."]);
        raw(&dir, &["commit", "-qm", "x"]);
        (dir.to_string_lossy().to_string(), dir)
    };
    let more = |file: &Path, text: &[u8]| std::fs::write(file, [&std::fs::read(file).unwrap()[..], text].concat()).unwrap();
    let mut wrong = Vec::new();
    let mut refused = |what: &str, done: Result<()>, word: &str| match done {
        Err(e) if e.to_string().contains(word) => {}
        other => wrong.push(format!("{what}: {other:?}")),
    };

    // A name that isn't text can't be written behind -c.
    let (d, dir) = new("name", b"\xff");
    more(&dir.join(".git/config"), &[b"[filter \"\xff\"]\n\tclean = \"", run("name").as_bytes(), b"\"\n"].concat());
    std::fs::write(dir.join("a.txt"), "2\n").unwrap();
    refused("odd name", status(&d).map(drop), "hidden name");

    // The settings are in another folder, and change after the first look.
    let (d, dir) = new("common", b"x");
    std::fs::create_dir(dir.join("meta")).unwrap();
    for part in ["objects", "refs"] {
        std::fs::rename(dir.join(".git").join(part), dir.join("meta").join(part)).unwrap();
    }
    std::fs::copy(dir.join(".git/config"), dir.join("meta/config")).unwrap();
    std::fs::write(dir.join(".git/commondir"), "../meta\n").unwrap();
    status(&d).unwrap();
    raw(&dir, &["config", "filter.x.clean", &run("common")]);
    std::fs::write(dir.join("a.txt"), "2\n").unwrap();
    status(&d).unwrap();

    // A submodule with a filter: git starts another git in it to stage or commit.
    let (d, dir) = new("outer", b"none");
    let (_, sub) = new("outer/sub", b"x");
    raw(&dir, &["add", "."]);
    // Before the first commit, unstaging is another command.
    let unborn = base.join("unborn");
    std::fs::create_dir(&unborn).unwrap();
    raw(&unborn, &["init", "-q"]);
    let (_, below) = new("unborn/sub", b"x");
    raw(&unborn, &["add", "sub"]);
    raw(&dir, &["commit", "-qm", "x"]);
    for (sub, name) in [(&sub, "sub_clean"), (&below, "unstage")] {
        raw(sub, &["config", "filter.x.clean", &run(name)]);
        raw(sub, &["config", "filter.x.smudge", &run("sub_smudge")]);
        std::fs::write(sub.join("a.txt"), "2\n").unwrap();
    }
    refused("stage", stage(&d, &["sub".into()]), "terminal");
    refused("commit all", commit(&d, "x", true).map(drop), "terminal");
    refused("commit", commit(&d, "x", false).map(drop), "terminal");
    unstage(&unborn.to_string_lossy(), &["sub".into()]).unwrap();
    // And Discard would go into it.
    std::fs::write(dir.join(".gitmodules"), "[submodule \"sub\"]\n\tpath = sub\n\turl = ./sub\n").unwrap();
    for (key, value) in [("submodule.recurse", "true"), ("submodule.sub.active", "true"), ("submodule.sub.url", "./sub")] {
        raw(&dir, &["config", key, value]);
    }
    let _ = discard(&d, &["sub".into()]);

    // Git LFS starts a program too, to get a file that isn't here.
    for key in ["lfs.customtransfer.x.path", "lfs.standalonetransferagent", "lfs.https://a.b/c.standalonetransferagent"] {
        let (d, dir) = new(&format!("lfs{}", key.len()), b"none");
        raw(&dir, &["config", key, &run("lfs")]);
        refused(key, discard(&d, &["a.txt".into()]), "terminal");
        stage(&d, &["a.txt".into()]).unwrap();
    }

    wrong.extend(std::fs::read_dir(&base).unwrap().flatten().map(|e| e.file_name().to_string_lossy().to_string()).filter(|n| n.starts_with("hit_")));
    assert!(wrong.is_empty(), "these got through: {wrong:#?}");
    std::fs::remove_dir_all(&base).unwrap();
}

/// Without the list of settings nothing is known about them.
#[test]
fn a_git_that_cannot_list_the_settings_is_refused() {
    let d = std::env::temp_dir().to_string_lossy().to_string();
    let e = answer(&run_git(&d, &[], &["config", "--list", "--no-such-option"]).unwrap()).unwrap_err().to_string();
    assert!(e.contains("too old") && e.contains("git-scm.com"), "{e}");
}

#[test]
fn a_new_repository_inside_another_one() {
    let d = std::env::temp_dir().join(format!("taricha-scm-in-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    let sub = d.join("sub");
    std::fs::create_dir_all(&sub).unwrap();
    init(&d.to_string_lossy()).unwrap();
    init(&sub.to_string_lossy()).unwrap();
    assert_eq!(status(&sub.to_string_lossy()).unwrap().unwrap().root, sub.to_string_lossy());
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn stage_commit_and_diff_in_a_real_repository() {
    if crate::quiet("git").arg("--version").output().is_err() {
        return; // git not installed here
    }
    let dir = std::env::temp_dir().join(format!("taricha-scm-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let d = dir.to_string_lossy().to_string();
    // Or the one of the whole home folder, when that is a repository.
    assert!(status(&d).unwrap().is_none_or(|s| s.root != d));
    init(&d).unwrap();
    git_ok(&d, &["config", "user.email", "test@example.com"]).unwrap();
    git_ok(&d, &["config", "user.name", "Test"]).unwrap();
    git_ok(&d, &["config", "core.autocrlf", "false"]).unwrap(); // Git for Windows turns it on

    std::fs::write(dir.join("notes.md"), "wall 0.8 mm\n").unwrap();
    std::fs::write(dir.join("part.bin"), [0u8, 1, 2, 3]).unwrap();
    let st = status(&d).unwrap().unwrap();
    assert!(st.no_commits);
    assert_eq!(st.changes.len(), 3); // with the .gitignore it began with
    assert!(diff(&st.root, "notes.md", false).unwrap().diff.contains("+wall 0.8 mm"));
    assert!(diff(&st.root, "part.bin", false).unwrap().binary);

    stage(&st.root, &["notes.md".into()]).unwrap();
    unstage(&st.root, &["notes.md".into()]).unwrap();
    stage(&st.root, &["notes.md".into()]).unwrap();
    let hash = commit(&st.root, "First notes", false).unwrap();
    assert!(!hash.is_empty());

    std::fs::write(dir.join("notes.md"), "wall 1.2 mm\n").unwrap();
    let d2 = diff(&st.root, "notes.md", false).unwrap();
    assert!(d2.diff.contains("-wall 0.8 mm") && d2.diff.contains("+wall 1.2 mm"), "{}", d2.diff);
    discard(&st.root, &["notes.md".into()]).unwrap();
    assert_eq!(std::fs::read_to_string(dir.join("notes.md")).unwrap(), "wall 0.8 mm\n");

    // A name that is also a pattern means only itself.
    for f in ["cut[1].txt", "cut1.txt"] {
        std::fs::write(dir.join(f), "a\n").unwrap();
    }
    commit(&st.root, "Add part", true).unwrap();
    for f in ["cut[1].txt", "cut1.txt"] {
        std::fs::write(dir.join(f), "b\n").unwrap();
    }
    discard(&st.root, &["cut[1].txt".into()]).unwrap();
    assert_eq!(status(&d).unwrap().unwrap().changes.iter().map(|c| c.path.as_str()).collect::<Vec<_>>(), ["cut1.txt"]);
    discard(&st.root, &["cut1.txt".into()]).unwrap();

    let log = log(&st.root, 10).unwrap();
    assert_eq!(log.iter().map(|c| c.subject.as_str()).collect::<Vec<_>>(), ["Add part", "First notes"]);
    assert!(status(&d).unwrap().unwrap().changes.is_empty());
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn never_a_whole_user_folder() {
    let home = crate::home_dir().unwrap();
    for all in [home.as_str(), Path::new(&home).parent().unwrap().to_str().unwrap()] {
        assert!(not_everything(all).unwrap_err().to_string().contains("whole user folder"), "{all}");
    }
    assert!(not_everything(std::env::temp_dir().to_str().unwrap()).is_ok());
}

#[test]
fn app_files_and_backups() {
    let d = std::env::temp_dir().join(format!("taricha_scm_apps_{}", std::process::id()));
    std::fs::remove_dir_all(&d).ok();
    std::fs::create_dir_all(&d).unwrap();
    let r = d.to_str().unwrap();
    init(r).unwrap();
    let map = |names: &[&str]| std::fs::write(d.join("map.qgs"), names.iter().map(|n| format!("<layer-tree-layer name=\"{n}\" source=\"\\0\">")).collect::<String>()).unwrap();
    map(&["Roads"]);
    for f in ["scene.blend", "scene.blend1", "part.FCStd1", ".env", ".env.local", "server.key", "id_ed25519"] {
        std::fs::write(d.join(f), "x").unwrap();
    }
    let paths = |st: RepoStatus| st.changes.into_iter().map(|c| c.path).collect::<Vec<_>>();
    assert_eq!(paths(status(r).unwrap().unwrap()), [".gitignore", "map.qgs", "scene.blend"], "backups and secrets stay out");
    commit(r, "first", true).unwrap();
    map(&["Roads", "Lakes"]);
    let c = compare(r, "map.qgs", false).unwrap();
    assert_eq!((c.parts.len(), c.parts[0].name.as_str(), c.parts[0].how, c.same), (1, "Lakes", "added", 1));
    stage(r, &["map.qgs".into()]).unwrap();
    map(&[]);
    assert_eq!(compare(r, "map.qgs", true).unwrap().parts[0].how, "added");
    assert_eq!(compare(r, "map.qgs", false).unwrap().parts.len(), 2);
    assert!(compare(r, "../x", false).is_err());
    // A list the user wrote stays, and nothing is added twice.
    std::fs::write(d.join(".gitignore"), "mine/\n*~").unwrap();
    skip_backups(r).unwrap();
    let once = std::fs::read_to_string(d.join(".gitignore")).unwrap();
    assert!(once.starts_with("mine/\n*~\n# ") && once.matches("*~").count() == 1);
    skip_backups(r).unwrap();
    assert_eq!(std::fs::read_to_string(d.join(".gitignore")).unwrap(), once);
    // An older version as a file of its own.
    let hash = log(r, 1).unwrap()[0].hash.clone();
    let p = d.join("map.qgs");
    let copy = crate::versions::copy(r, p.to_str().unwrap(), &format!("git:{hash}")).unwrap();
    assert!(copy.ends_with("map (older).qgs") && std::fs::read_to_string(copy).unwrap().contains("Roads"));
    assert_eq!(crate::versions::compare(r, p.to_str().unwrap(), &format!("git:{hash}")).unwrap().parts[0].how, "removed");
    std::fs::remove_dir_all(&d).ok();
}

/// With real files: `TARICHA_BLEND` holds old.blend and new.blend, `TARICHA_TEST_DIR` a folder to work in.
#[test]
#[ignore]
fn a_blender_file_under_source_control() {
    let from = std::path::PathBuf::from(std::env::var("TARICHA_BLEND").unwrap());
    let d = std::path::PathBuf::from(std::env::var("TARICHA_TEST_DIR").unwrap()).join("scm_blend");
    std::fs::remove_dir_all(&d).ok();
    std::fs::create_dir_all(&d).unwrap();
    let r = d.to_str().unwrap();
    init(r).unwrap();
    std::fs::copy(from.join("old.blend"), d.join("scene.blend")).unwrap();
    commit(r, "first", true).unwrap();
    std::fs::copy(from.join("new.blend"), d.join("scene.blend")).unwrap();
    for _ in 0..3 {
        let t = std::time::Instant::now();
        let c = compare(r, "scene.blend", false).unwrap();
        println!("compare {:.2} s: {:?}, {} the same", t.elapsed().as_secs_f32(), c.parts, c.same);
        assert_eq!((c.parts.len(), c.same), (3, 1));
    }
    std::fs::remove_dir_all(&d).ok();
}

/// A small repository with a file in it that unpacks to more than the memory
/// should hold.
#[test]
fn a_file_that_blows_up_is_refused() {
    let dir = std::env::temp_dir().join(format!("taricha-scm-big-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let run = |args: &[&str]| assert!(crate::quiet("git").arg("-C").arg(&dir).args(["-c", "user.name=t", "-c", "user.email=t@t"]).args(args).output().unwrap().status.success(), "{args:?}");
    run(&["init", "-q"]);
    let file = dir.join("a.blend");
    std::fs::File::create(&file).unwrap().set_len(compare::MOST + 5_000_000).unwrap();
    run(&["add", "."]);
    run(&["commit", "-qm", "x"]);
    let root = dir.to_string_lossy();
    let hash = git_ok(&root, &["rev-parse", "HEAD"]).unwrap();
    let e = file_at(&file, hash.trim()).unwrap_err().to_string();
    assert!(e.contains("too big"), "{e}");
    assert_eq!(compare(&root, "a.blend", true).unwrap().old_size, None);
    std::fs::remove_dir_all(&dir).unwrap();
}
