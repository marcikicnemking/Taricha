use super::*;

fn dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("taricha-files-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}
fn id_of(verb: &str) -> usize {
    RUNS.iter().position(|r| r.verb == verb).unwrap()
}

#[test]
fn every_run_belongs_to_a_known_tool() {
    for r in RUNS {
        assert!(r.tool == STUDIO || crate::KNOWN_TOOLS.iter().any(|(id, _)| *id == r.tool), "{}", r.tool);
    }
}

#[test]
fn picks_runs_by_file_name() {
    let verbs = |n: &str| matching(Path::new(n)).map(|(_, r)| r.verb).collect::<Vec<_>>();
    assert_eq!(verbs("/a/test_x.py"), ["Test with pytest", "Run with Python"]);
    assert_eq!(verbs("/a/part.SCAD"), ["Export STL"]);
    assert!(verbs("/a/notes.txt").is_empty());
}

#[test]
fn the_studio_writes_step_itself() {
    let d = dir("own");
    let f = d.join("flat.stl");
    std::fs::write(&f, "solid a\nfacet normal 0 0 1\nouter loop\nvertex 0 0 0\nvertex 50 0 0\nvertex 0 20 10\nendloop\nendfacet\nendsolid a\n").unwrap();
    std::fs::write(d.join("flat.step"), "the user's own").unwrap();
    let r = run(id_of("Convert to STEP"), &f, &AtomicBool::new(false)).unwrap();
    assert!(r.ok && r.stdout.contains("not a solid") && r.made == Some(d.join("flat-1.step")), "{r:?}");
    assert_eq!(std::fs::read_to_string(d.join("flat.step")).unwrap(), "the user's own");
    std::fs::write(&f, "nothing").unwrap();
    let r = run(id_of("Convert to IFC"), &f, &AtomicBool::new(false)).unwrap();
    assert!(!r.ok && !r.stderr.is_empty() && !d.join("flat.ifc").exists(), "{r:?}");
}

/// With the apps of this computer: `cargo test -p studio-core -- --ignored real_apps --nocapture`.
/// TARICHA_TEST_DIR is a folder Windows sees too.
#[test]
#[ignore]
fn real_apps_read_what_the_studio_writes() {
    let d = std::env::var("TARICHA_TEST_DIR").map(PathBuf::from).unwrap_or_else(|_| std::env::temp_dir()).join("written");
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    let go = |file: &Path, verb: &str| {
        let id = matching(file).find(|(_, r)| r.verb == verb).unwrap().0;
        let r = run(id, file, &AtomicBool::new(false)).unwrap_or_else(|e| panic!("{verb}: {e:#}"));
        println!("{verb}: {} in {:.1} s {} {}", r.outcome, r.seconds, r.stdout.trim(), r.stderr.trim());
        assert!(r.ok, "{verb}: {r:?}");
        r.made.unwrap()
    };
    let has = |tool: &str, programs: &[&str]| { let p = locate(tool, programs); println!("{tool}: {p:?}"); p.is_some() };
    // A block with a hole, 40 x 30 x 10 with a 10 mm bore of 48 sides.
    let volume = |p: &Path| {
        let m = formats::read(p).unwrap();
        m.faces.iter().map(|f| { let [a, b, c] = [f[0], f[1], f[2]].map(|i| m.vertices[i]); (a[0] * (b[1] * c[2] - b[2] * c[1]) + a[1] * (b[2] * c[0] - b[0] * c[2]) + a[2] * (b[0] * c[1] - b[1] * c[0])) / 6.0 }).sum::<f64>()
    };
    // A drawing for LibreCAD, QCAD and AutoCAD: a plain block of 40 x 30 x 10.
    let corner = |i: usize| [[0, 40][i & 1], [0, 30][i >> 1 & 1], [0, 10][i >> 2]];
    let sides = [[0, 2, 3, 1], [4, 5, 7, 6], [0, 1, 5, 4], [2, 6, 7, 3], [0, 4, 6, 2], [1, 3, 7, 5]];
    let triangle = |t: [usize; 3]| format!("facet normal 0 0 0\nouter loop\n{}endloop\nendfacet\n", t.map(corner).map(|[x, y, z]| format!("vertex {x} {y} {z}\n")).concat());
    let plain = d.join("plain.stl");
    std::fs::write(&plain, format!("solid a\n{}endsolid a\n", sides.map(|[a, b, c, d]| triangle([a, b, c]) + &triangle([a, c, d])).concat())).unwrap();
    assert!((volume(&plain) - 12000.0).abs() < 0.5);
    let dxf = go(&plain, "Convert to DXF");
    if let Some(librecad) = locate("librecad", &["librecad", "LibreCAD"]) {
        println!("librecad: {librecad:?}");
        let path = |p: &Path| if librecad.extension().is_some_and(|x| x == "exe") && cfg!(unix) { windows_path(p) } else { p.to_string_lossy().to_string() };
        let svg = d.join("plain.svg");
        let args = ["dxf2svg".to_string(), "-o".into(), path(&svg), path(&dxf)];
        runner::run(&librecad, &args, &d, std::time::Duration::from_secs(60), &AtomicBool::new(false)).unwrap();
        let drawn = std::fs::read_to_string(&svg).unwrap();
        assert!(drawn.contains("width=\"40mm\" height=\"30mm\"") && drawn.matches("<path").count() == 12, "{drawn}");
    }
    if has("openscad", &["openscad"]) {
        let scad = d.join("block.scad");
        std::fs::write(&scad, "difference() { cube([40,30,10]); translate([20,15,-1]) cylinder(d=10, h=12, $fn=48); }").unwrap();
        let stl = go(&scad, "Export STL");
        let real = volume(&stl);
        println!("volume {real:.1} mm3");
        for verb in ["Convert to STEP", "Convert to IFC", "Convert to DXF"] {
            go(&stl, verb);
        }
        if has("freecad", &["freecadcmd", "FreeCADCmd"]) {
            let back = go(&d.join("block.step"), "Convert to STL");
            assert!((volume(&back) - real).abs() < 0.5, "{} there, {real} here", volume(&back));
        }
    }
    if has("inkscape", &["inkscape"]) {
        let svg = d.join("plate.svg");
        std::fs::write(&svg, "<svg xmlns='http://www.w3.org/2000/svg' width='50mm' height='30mm' viewBox='0 0 50 30'><path d='M0 0H50V30H0Z' fill='none' stroke='black' stroke-width='.1'/></svg>").unwrap();
        for verb in ["Convert to PNG", "Export PDF"] {
            go(&svg, verb);
        }
        let dxf = go(&svg, "Convert to DXF");
        go(&dxf, "Make a Gerber outline");
        go(&dxf, "Convert to SVG");
    }
    if has("kicad", &["kicad-cli"]) {
        let board = d.join("board.kicad_pcb");
        std::fs::write(&board, "(kicad_pcb (version 20240108) (generator \"taricha\") (general (thickness 1.6)) (paper \"A4\") (layers (0 \"F.Cu\" signal) (31 \"B.Cu\" signal) (44 \"Edge.Cuts\" user)) (net 0 \"\") (gr_rect (start 0 0) (end 50 30) (stroke (width 0.1) (type default)) (fill none) (layer \"Edge.Cuts\")))").unwrap();
        for verb in ["Check design rules", "Export STEP", "Export 3D model"] {
            go(&board, verb);
        }
    }
}

#[test]
fn scripts_are_never_opened() {
    for bad in ["a.py", "a.sh", "a.exe", "a.bat", "a.js", "a.m", "a.lnk", "a"] {
        assert_eq!(opens_in(Path::new(bad)), None, "{bad}");
    }
}

#[test]
fn windows_paths_from_wsl() {
    assert_eq!(windows_path(Path::new("/mnt/c/My Files/a.stl")), "C:\\My Files\\a.stl");
}

#[cfg(unix)]
#[test]
fn runs_python_and_lists_new_files() {
    if links::find_program(PYTHON).is_none() {
        return;
    }
    let d = dir("py it's $HOME"); // a name a shell would trip on
    let f = d.join("job.py");
    std::fs::write(&f, "import math\nprint(math.pi)\nopen('out.txt','w').write('x')\n").unwrap();
    let r = run(id_of("Run with Python"), &f, &AtomicBool::new(false)).unwrap();
    assert!(r.ok && r.stdout.starts_with("3.14"), "{r:?}");
    assert_eq!(r.files, [d.join("out.txt").to_string_lossy()]);
    std::fs::write(&f, "raise SystemExit('broken')").unwrap();
    let r = run(id_of("Run with Python"), &f, &AtomicBool::new(false)).unwrap();
    assert_eq!((r.ok, r.outcome, r.exit_code, r.stderr.trim()), (false, "failed", Some(1), "broken"));
    // The wrong tool for a file is refused.
    assert!(run(id_of("Export STL"), &f, &AtomicBool::new(false)).is_err());
}

#[test]
fn knows_scripts_written_for_an_app() {
    let f = dir("written").join("a.py");
    let app = |text: &str| {
        std::fs::write(&f, text).unwrap();
        written_for(&f)
    };
    assert_eq!(app("import math\nimport bpy\n"), Some("Blender"));
    assert_eq!(app("import os, FreeCAD as App  # x\n"), Some("FreeCAD"));
    assert_eq!(app("try:\n    from mathutils.geometry import a\n"), Some("Blender"));
    assert_eq!(app("import math  # not bpy\nx = 'import bpy'\n"), None);
}

#[test]
fn keeps_existing_exports() {
    let d = dir("free");
    std::fs::write(d.join("a.stl"), "").unwrap();
    assert_eq!(free_name(&d.join("a.scad"), "stl", &[]), d.join("a-1.stl"));
}

#[cfg(unix)]
#[test]
fn finds_a_program_inside_an_app_folder() {
    use std::os::unix::fs::PermissionsExt;
    let d = dir("app");
    let bin = d.join("App-9/mingw64/bin");
    std::fs::create_dir_all(&bin).unwrap();
    let exe = bin.join("octave-cli.exe");
    std::fs::write(&exe, "x").unwrap();
    std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(search(&d, &["octave-cli"]), Some(exe));
    assert_eq!(search(&d, &["other"]), None);
}
