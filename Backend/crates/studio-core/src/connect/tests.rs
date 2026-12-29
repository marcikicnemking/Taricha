use super::*;

fn dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("taricha-connect-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}
fn conn(from: &str, to: &str, file: &str) -> Connection {
    Connection { from: from.into(), to: to.into(), file: file.into(), ..Connection::default() }
}

#[test]
fn picks_the_way_by_file_and_app() {
    assert_eq!(step("vscode", "blender", "/a/arm.py").unwrap(), Step::Code);
    assert_eq!(step("blender", "freecad", "").unwrap(), Step::Model);
    assert_eq!(step("solidworks", "freecad", "/a/arm.STEP").unwrap(), Step::Read);
    assert!(matches!(step("vscode", "python", "/a/arm.py").unwrap(), Step::Run(_)));
    assert!(matches!(step("openscad", "blender", "/a/arm.scad").unwrap(), Step::RunThen(_, "stl", n) if *n == Step::Read));
    assert!(matches!(step("openscad", "prusaslicer", "/a/arm.scad").unwrap(), Step::RunThen(_, "stl", n) if matches!(*n, Step::Run(_))));
    assert!(matches!(step("kicad", "freecad", "/a/b.kicad_pcb").unwrap(), Step::RunThen(_, "step", _)));
    assert!(matches!(step("kicad", "blender", "/a/b.kicad_pcb").unwrap(), Step::RunThen(_, "glb", _)));
    let why = step("vscode", "freecad", "/a/notes.txt").unwrap_err().to_string();
    assert!(why.starts_with("FreeCAD can't use .txt files. It takes .py, .step"), "{why}");
    assert!(step("blender", "blender", "").is_err() && step("vscode", "blender", "").is_err());
    // Exact shapes come from FreeCAD alone, and without a file.
    assert_eq!((step("freecad", "solidworks", "").unwrap(), step("freecad", "fusion360", "").unwrap()), (Step::Exact, Step::Exact));
    for (from, file) in [("blender", ""), ("freecad", "/a/arm.step"), ("openscad", "/a/arm.scad")] {
        let why = step(from, "solidworks", file).unwrap_err().to_string();
        assert!(why.contains("only from FreeCAD"), "{from} {file}: {why}");
    }
}

#[test]
fn says_what_can_go_over_a_line() {
    let w = ways("blender", "freecad").unwrap();
    assert!(w.parts && w.files.starts_with(&["py".into(), "step".into()]), "{w:?}");
    assert!(!ways("vscode", "freecad").unwrap().parts && !ways("blender", "blender").unwrap().parts && ways(ANY_FILE, "blender").is_ok());
    assert_eq!(ways("vscode", "openfoam").unwrap(), Ways { parts: false, files: vec!["controldict".into()] });
    assert!(ways("nothing", "blender").is_err() && ways("blender", "nothing").is_err() && ways("blender", ANY_FILE).is_err());
    assert_eq!(ways("freecad", "solidworks").unwrap(), Ways { parts: true, files: vec![] });
    assert!(!ways("blender", "solidworks").unwrap().parts);
    for to in targets().into_iter().filter(|t| !EXACT.contains(t)) {
        let files = ways(ANY_FILE, to).unwrap().files;
        assert!(!files.is_empty() && files.iter().enumerate().all(|(i, f)| !files[..i].contains(f) && !f.starts_with('.')), "{to}: {files:?}");
    }
}

#[test]
fn units_go_through_the_converter() {
    assert!((scale("m", "mm").unwrap() - 1000.0).abs() < 1e-9);
    assert!((scale("inch", "mm").unwrap() - 25.4).abs() < 1e-9);
    assert!(scale("kg", "mm").is_err() && scale("", "mm").is_err());
}

#[test]
fn every_name_is_a_known_tool() {
    for t in RUNS_CODE.iter().copied().chain(MODELS.iter().map(|m| m.0)).chain(READS.iter().map(|r| r.0)) {
        assert!(KNOWN_TOOLS.iter().any(|(id, _)| *id == t), "{t}");
    }
    assert!(targets().contains(&"python") && targets().contains(&"solidworks") && !targets().contains(&"autocad"));
}

#[test]
fn example_never_replaces_a_file() {
    let d = dir("example");
    let a = example("blender", &d).unwrap();
    std::fs::write(&a, "mine").unwrap();
    let b = example("blender", &d).unwrap();
    assert!(a != b && std::fs::read_to_string(&a).unwrap() == "mine");
    assert!(example("maya", &d).is_err());
}

#[test]
fn saved_connections_come_back_off() {
    let d = dir("saved");
    let script = d.join("arm.py");
    std::fs::write(&script, "x = 1").unwrap();
    let hub = bridge_hub::BridgeHub::new("127.0.0.1:0").handle();
    let store = d.join("connections.json");
    let c = Connections::new(hub.clone(), Some(store.clone())).save(vec![conn("vscode", "blender", script.to_str().unwrap())]).unwrap().remove(0);
    let again = Connections::new(hub, Some(store));
    let views = again.views();
    assert_eq!((views.len(), views[0].now.state, views[0].plan.as_ref().unwrap().kind), (1, "off", "code"));
    std::fs::remove_file(&script).unwrap();
    assert!(again.views()[0].problem.is_some());
    again.delete(&c.id).unwrap();
    assert!(again.views().is_empty());
}

#[test]
fn one_app_goes_to_several() {
    let d = dir("group");
    let (arm, other) = (d.join("arm.py"), d.join("other.py"));
    std::fs::write(&arm, "x = 1").unwrap();
    std::fs::write(&other, "x = 1").unwrap();
    let (arm, other) = (arm.to_str().unwrap(), other.to_str().unwrap());
    let c = Connections::new(bridge_hub::BridgeHub::new("127.0.0.1:0").handle(), Some(d.join("connections.json")));
    let alone = c.save(vec![conn("vscode", "python", other)]).unwrap().remove(0);
    let mut chain = conn("blender", "freecad", "");
    chain.all = true;
    let made = c.save(vec![conn("vscode", "blender", arm), conn("vscode", "freecad", other), chain]).unwrap();
    assert!(made.iter().all(|m| m.group == made[0].group && !m.id.is_empty()) && alone.group != made[0].group);
    // Changed: one goes, one is new, one keeps its id. Order and the other connection stay.
    let after = c.save(vec![made[1].clone(), conn("vscode", "qgis", arm)]).unwrap();
    assert_eq!((after[0].id.as_str(), after[1].group.as_str()), (made[1].id.as_str(), made[0].group.as_str()));
    assert_eq!(c.views().iter().map(|v| v.connection.to.clone()).collect::<Vec<_>>(), ["python", "freecad", "qgis"]);
    // The same app twice with the same file is refused.
    assert!(c.save(vec![conn("vscode", "blender", arm), conn("vscode", "blender", arm)]).unwrap_err().to_string().contains("twice"));
    assert!(c.save(vec![]).is_err());
    assert_eq!(c.views().len(), 3);
    c.delete(&after[0].group).unwrap();
    assert_eq!(c.views().len(), 1);
    // One saved before there were groups gets one, alone.
    c.with_list(|l| l[0].group.clear());
    c.save(vec![conn("vscode", "blender", arm)]).unwrap();
    let old = c.get(&alone.id).unwrap();
    c.save(vec![old, conn("vscode", "blender", other)]).unwrap();
    assert_eq!(c.views().len(), 3);
}

#[tokio::test(flavor = "multi_thread")]
async fn lines_join_split_and_keep_running() {
    let d = dir("lines");
    let file = |n: &str| {
        let f = d.join(n);
        std::fs::write(&f, "x = 1").unwrap();
        f.to_str().unwrap().to_string()
    };
    let (a, b) = (file("a.py"), file("b.py"));
    let c = Connections::new(bridge_hub::BridgeHub::new("127.0.0.1:0").handle(), Some(d.join("connections.json")));
    let first = c.save(vec![conn("vscode", "blender", &a)]).unwrap().remove(0);
    let second = c.save(vec![conn("file", "python", &b)]).unwrap().remove(0);
    c.start(&first.id).unwrap();
    let mut bridge = conn("blender", "freecad", "");
    bridge.all = true;
    // A line drawn to a third app: the one that runs goes on running.
    let made = c.save(vec![first.clone(), bridge]).unwrap();
    assert!(c.views()[0].now.state != "off" && made[0].group == made[1].group);
    // Two connections joined by a line are one.
    let all = c.save(vec![made[0].clone(), made[1].clone(), second.clone(), conn("vscode", "python", &a)]).unwrap();
    assert!(c.views()[0].now.state != "off" && c.views().len() == 4);
    assert!(c.views().iter().all(|v| v.connection.group == all[0].group));
    // Cut in the middle, they are two again.
    c.delete(&all[3].id).unwrap();
    let groups = c.views().iter().map(|v| v.connection.group.clone()).collect::<Vec<_>>();
    assert!(groups[0] == groups[1] && groups[1] != groups[2], "{groups:?}");
    assert!(c.views()[0].now.state != "off");
    // Moved to another app, the line stops and keeps its id.
    let mut moved = c.get(&first.id).unwrap();
    moved.to = "qgis".into();
    let begun = Instant::now();
    let moved = c.save(vec![moved, c.get(&all[1].id).unwrap()]).unwrap();
    println!("one change saved in {:?}", begun.elapsed());
    assert!(moved[0].id == first.id && c.views()[0].now.state == "off");
    c.stop_all();
}

async fn until(c: &Connections, what: &str, f: impl Fn(&Now) -> bool) -> Now {
    for _ in 0..1500 {
        let now = c.views().remove(0).now;
        if f(&now) {
            return now;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("never {what}: {:?}", c.views()[0].now);
}

#[cfg(unix)]
/// Stop while Taricha looks at the files: what was saved doesn't run after it.
#[tokio::test]
async fn nothing_starts_after_stop() {
    if links::find_program(&["python3"]).is_none() {
        return;
    }
    let d = dir("late");
    let (script, ran) = (d.join("a.py"), d.join("ran"));
    std::fs::write(&script, format!("open({ran:?}, 'w').close()\n")).unwrap();
    for i in 0..1500 {
        std::fs::write(d.join(format!("m{i}.py")), "").unwrap(); // so the look takes a while
    }
    let c = Connections::new(bridge_hub::BridgeHub::new("127.0.0.1:0").handle(), None);
    let id = c.save(vec![conn("vscode", "python", script.to_str().unwrap())]).unwrap().remove(0).id;
    for wait in 0..500 {
        c.start(&id).unwrap();
        tokio::time::sleep(Duration::from_millis(wait)).await;
        let began = c.busy() || ran.exists();
        c.stop(&id);
        if began {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
        assert!(!c.busy() && !ran.exists(), "it ran after Stop, {wait} ms after Start");
    }
}

#[tokio::test]
async fn knows_when_a_running_connection_is_beside_a_file() {
    let d = dir("beside");
    std::fs::create_dir_all(d.join("work/deep")).unwrap();
    let script = d.join("work/arm.py");
    std::fs::write(&script, "x = 1\n").unwrap();
    let c = Connections::new(bridge_hub::BridgeHub::new("127.0.0.1:0").handle(), None);
    let id = c.save(vec![conn("vscode", "blender", script.to_str().unwrap())]).unwrap().remove(0).id;
    assert_eq!(c.running_beside(&d.join("work/new.py")), None, "it is off");
    c.start(&id).unwrap();
    for near in ["work/new.py", "work/arm.py", "work/deep/new.py", "work/not/there/yet.py", "work/deep/../new.py"] {
        assert_eq!(c.running_beside(&d.join(near)).as_deref(), Some("blender"), "{near}");
    }
    assert_eq!(c.running_beside(&d.join("other.py")), None);
    c.stop_all();
    assert_eq!(c.running_beside(&d.join("work/new.py")), None, "it was stopped");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_program_starts_again_when_its_file_is_saved() {
    if links::find_program(&["python3"]).is_none() {
        return;
    }
    let d = dir("rerun");
    let script = d.join("loop.py");
    std::fs::write(&script, "import time\nprint('one')\nwhile True: time.sleep(0.1)\n").unwrap();
    let c = Connections::new(bridge_hub::BridgeHub::new("127.0.0.1:0").handle(), None);
    let id = c.save(vec![conn("vscode", "python", script.to_str().unwrap())]).unwrap().remove(0).id;
    c.start(&id).unwrap();
    until(&c, "printed while running", |n| n.state == "working" && n.output.contains("one")).await;
    std::fs::write(&script, "print('two, ended')\n").unwrap();
    let now = until(&c, "ran the new version", |n| n.state == "live").await;
    assert!(now.output.contains("two") && !now.output.contains("one") && now.count == 2, "{now:?}");
    std::fs::write(&script, "while True: pass\n").unwrap();
    until(&c, "busy again", |n| n.state == "working").await;
    c.stop(&id);
    for _ in 0..50 {
        if !c.busy() { break; }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(!c.busy() && c.views()[0].now.state == "off");
}

/// Stand-ins for Blender and FreeCAD: they keep parts as the add-ons do
/// (own ones, and copies by the key of their connection) and note each request.
#[derive(Default)]
struct App {
    own: Vec<String>,
    copies: std::collections::BTreeMap<String, Vec<String>>,
    asked: Vec<(String, String)>,
    /// The document its parts are in.
    file: PathBuf,
}

async fn stand_ins() -> (HubHandle, HashMap<&'static str, Arc<Mutex<App>>>) {
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt};
    // The hub picks its port: one picked here could be taken by another test before it starts.
    let hub = bridge_hub::BridgeHub::new("127.0.0.1:0");
    let handle = hub.handle();
    tokio::spawn(hub.run());
    soon("the hub runs", || handle.status().running).await;
    let addr = handle.status().addr;
    let mut apps = HashMap::new();
    for (tool, unit) in MODELS {
        let app = Arc::new(Mutex::new(App { own: vec![format!("{tool} 0")], ..App::default() }));
        apps.insert(*tool, app.clone());
        let stream = tokio::net::TcpStream::connect(&addr).await.unwrap();
        let (r, mut w) = stream.into_split();
        let mut lines = tokio::io::BufReader::new(r).lines();
        w.write_all(format!("{{\"tool\":\"{tool}\",\"tool_version\":\"1\",\"bridge_version\":\"1\",\"session_token\":null,\"listen\":true}}\n").as_bytes()).await.unwrap();
        lines.next_line().await.unwrap();
        tokio::spawn(async move {
            while let Ok(Some(line)) = lines.next_line().await {
                let got: Value = serde_json::from_str(&line).unwrap();
                let (command, ask) = (got["command"].as_str().unwrap().to_string(), &got["payload"]);
                let key = ask["key"].as_str().unwrap().to_string();
                let result = {
                    let mut app = lock(&app);
                    app.asked.push((command.clone(), key.clone()));
                    match command.as_str() {
                        "model_out" => {
                            let sig = json!(app.own.join(","));
                            let parts: Vec<Value> = app.own.iter().map(|n| json!({ "name": n })).collect();
                            if sig == ask["sig"] { json!({ "names": null, "sig": sig, "same": true }) } else { json!({ "names": null, "sig": sig, "unit": unit, "per_unit": 1, "objects": parts }) }
                        }
                        "model_in" => {
                            let names = ask["objects"].as_array().unwrap().iter().map(|o| o["name"].as_str().unwrap().to_string()).collect::<Vec<_>>();
                            if names.is_empty() { app.copies.remove(&key); } else { app.copies.insert(key, names); }
                            json!({})
                        }
                        "model_step" => {
                            let (sig, file) = (json!(app.own.join(",")), &app.file);
                            match ask["path"].as_str() {
                                Some(_) if sig == ask["sig"] => json!({ "names": null, "sig": sig, "file": file, "same": true }),
                                None => json!({ "names": null, "sig": ask["sig"], "file": file, "wait": true }),
                                Some(path) => {
                                    assert_eq!(ask["new"], json!(!Path::new(path).exists()));
                                    std::fs::write(path, app.own.join(",")).unwrap();
                                    json!({ "names": null, "sig": sig, "file": file })
                                }
                            }
                        }
                        "model_size_out" => json!({ "part": "Plate", "unit": "m", "per_unit": 0.5, "vertices": "", "triangles": "" }),
                        // Blender's half metres in FreeCAD's millimetres.
                        "model_size_find" => json!({ "fits": [{ "name": format!("{} {}", ask["part"].as_str().unwrap(), ask["scale"]), "was": 60.0, "value": 70.0, "unit": "mm" }] }),
                        "code_run" | "code_state" => json!({ "loaded": true, "running": true, "controls": [], "out": ask["source"] }),
                        _ => json!({}),
                    }
                };
                w.write_all(format!("{}\n", json!({ "id": got["id"], "ok": true, "result": result, "error": null })).as_bytes()).await.unwrap();
            }
        });
    }
    soon("the stand-ins link", || MODELS.iter().all(|(t, _)| handle.live(t).is_some())).await;
    (handle, apps)
}

async fn soon(what: &str, f: impl Fn() -> bool) {
    let begun = Instant::now();
    while !f() {
        assert!(begun.elapsed() < Duration::from_secs(10), "never {what}");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn parts_go_both_ways_without_coming_back() {
    let (hub, apps) = stand_ins().await;
    let (blender, freecad) = (&apps["blender"], &apps["freecad"]);
    let c = Connections::new(hub, None);
    let all = |from, to| Connection { all: true, ..conn(from, to, "") };
    let both = c.save(vec![all("blender", "freecad"), all("freecad", "blender")]).unwrap();
    for l in &both {
        c.start(&l.id).unwrap();
    }
    // Both change at the same time.
    for n in 1..=5 {
        for (tool, app) in &apps {
            lock(app).own.push(format!("{tool} {n}"));
        }
        tokio::time::sleep(Duration::from_millis(30)).await;
    }
    let copies = |app: &Mutex<App>, id: &str| lock(app).copies.get(id).cloned().unwrap_or_default();
    soon("both got all", || copies(freecad, &both[0].id).len() == 6 && copies(blender, &both[1].id).len() == 6).await;
    assert!(copies(freecad, &both[0].id).iter().all(|n| n.starts_with("blender")) && copies(blender, &both[1].id).iter().all(|n| n.starts_with("freecad")));
    assert!(lock(freecad).copies.len() == 1 && lock(blender).copies.len() == 1);
    // Then it is quiet: what came in sends nothing back.
    let sent = |app: &Mutex<App>| lock(app).asked.iter().filter(|a| a.0 == "model_in").count();
    let before = (sent(blender), sent(freecad));
    tokio::time::sleep(Duration::from_millis(400)).await;
    assert_eq!((sent(blender), sent(freecad)), before);
    // One way again, while parts still change: only the copies of the other way go.
    lock(freecad).own.push("freecad 6".into());
    c.save(vec![both[0].clone()]).unwrap();
    soon("the copies went", || lock(blender).copies.is_empty()).await;
    assert!(c.views().len() == 1 && c.views()[0].now.state == "live");
    lock(blender).own.push("blender 6".into());
    soon("the other way went on", || copies(freecad, &both[0].id).len() == 7).await;
    // The app the parts come from is only read.
    let from = lock(blender).asked.len();
    lock(blender).own.push("blender 7".into());
    soon("one more", || copies(freecad, &both[0].id).len() == 8).await;
    assert!(lock(blender).copies.is_empty() && lock(blender).asked[from..].iter().all(|a| a.0 == "model_out"));
    c.stop_all();
}

#[tokio::test(flavor = "multi_thread")]
async fn exact_shapes_go_into_a_file_of_their_own() {
    let d = dir("exact");
    let (hub, apps) = stand_ins().await;
    let freecad = &apps["freecad"];
    lock(freecad).file = d.join("arm.FCStd");
    std::fs::write(d.join("arm.step"), "the user's").unwrap();
    let text = |n: &str| std::fs::read_to_string(d.join(n)).unwrap_or_default();
    let c = Connections::new(hub, None);
    let all = |to| Connection { all: true, ..conn("freecad", to, "") };
    // Two apps at once: a file each.
    let ids: Vec<String> = c.save(vec![all("solidworks"), all("fusion360")]).unwrap().into_iter().map(|l| l.id).collect();
    ids.iter().for_each(|id| c.start(id).unwrap());
    soon("both files", || text("arm-1.step") == "freecad 0" && text("arm-2.step") == "freecad 0").await;
    soon("live", || c.views().iter().all(|v| v.now.state == "live")).await;
    c.stop(&ids[1]);
    let of = |id: &str| c.views().into_iter().find(|v| v.connection.id == id).unwrap().connection.made.unwrap().path;
    let (mine, other) = (of(&ids[0]), of(&ids[1]));
    let name = mine.file_name().unwrap().to_string_lossy().to_string();
    let begun = Instant::now();
    lock(freecad).own.push("freecad 1".into());
    soon("the change", || text(&name) == "freecad 0,freecad 1").await;
    assert!(begun.elapsed() < Duration::from_millis(300), "{:?}", begun.elapsed());
    // Changed by the user: it is theirs now, and the next one goes beside it.
    soon("noted", || c.get(&ids[0]).unwrap().made.unwrap().untouched().is_some()).await;
    std::fs::write(&mine, "the user worked on this").unwrap();
    // Not before the parts change: something that touches each file would get a new one all the time.
    tokio::time::sleep(Duration::from_millis(400)).await;
    assert_eq!(std::fs::read_dir(&d).unwrap().count(), 3);
    lock(freecad).own.push("freecad 2".into());
    soon("another file", || text("arm-3.step") == "freecad 0,freecad 1,freecad 2").await;
    // Another document: never into the file of the first one.
    lock(freecad).file = d.join("gear.FCStd");
    soon("its own file", || text("gear.step") == "freecad 0,freecad 1,freecad 2").await;
    c.stop_all();
    assert!(text("arm.step") == "the user's" && text(&name) == "the user worked on this" && std::fs::read_to_string(other).unwrap() == "freecad 0");
}

/// What the add-on says about its document decides where a file goes.
#[tokio::test(flavor = "multi_thread")]
async fn a_strange_document_gets_no_exact_file() {
    let d = dir("strange");
    std::fs::write(d.join("arm.step"), "the user's").unwrap();
    let (hub, apps) = stand_ins().await;
    let c = Connections::new(hub, None);
    let id = c.save(vec![Connection { all: true, ..conn("freecad", "solidworks", "") }]).unwrap().remove(0).id;
    for file in [PathBuf::new(), "arm.FCStd".into(), "../arm.FCStd".into(), d.join(".."), d.join("gone/arm.FCStd")] {
        lock(&apps["freecad"]).file = file.clone();
        c.start(&id).unwrap();
        soon("refused", || c.views()[0].now.state == "error").await;
        assert!(c.views()[0].now.message.contains("where its document is") && c.get(&id).unwrap().made.is_none(), "{}: {:?}", file.display(), c.views()[0].now);
        c.stop(&id);
    }
    assert_eq!(std::fs::read_dir(&d).unwrap().count(), 1);
    assert!(!Path::new("arm.step").exists() && !Path::new("../arm.step").exists());
}

#[tokio::test(flavor = "multi_thread")]
async fn one_line_carries_several_files() {
    let d = dir("several");
    let file = |n: &str| {
        let f = d.join(n);
        std::fs::write(&f, format!("saved {n}")).unwrap();
        f.to_str().unwrap().to_string()
    };
    let (arm, leg, wheel) = (file("arm_code.py"), file("leg_code.py"), file("wheel.obj"));
    let (hub, apps) = stand_ins().await;
    let blender = &apps["blender"];
    let c = Connections::new(hub, None);
    let to = |f: &str| conn("vscode", "blender", f);
    let mut parts = conn("blender", "freecad", "");
    parts.all = true;
    let made = c.save(vec![to(&arm), to(&leg), to(&wheel), parts]).unwrap();
    for l in &made {
        c.start(&l.id).unwrap();
    }
    let now = |id: &str| c.views().into_iter().find(|v| v.connection.id == id).unwrap().now;
    soon("all ran", || made.iter().all(|l| now(&l.id).state == "live" && now(&l.id).count > 0)).await;
    // Each has a key of its own, and saving one file sends only that one.
    let runs = |id: &str| lock(blender).asked.iter().filter(|a| (a.0 == "code_run" || a.0 == "file_in") && a.1 == id).count();
    std::fs::write(&arm, "saved again").unwrap();
    soon("the arm ran again", || runs(&made[0].id) == 2).await;
    tokio::time::sleep(Duration::from_millis(600)).await;
    assert_eq!((runs(&made[0].id), runs(&made[1].id), runs(&made[2].id)), (2, 1, 1));
    // One goes; the others keep running, and only its own code is ended.
    let left = c.save(vec![made[0].clone(), made[2].clone(), made[3].clone()]).unwrap();
    soon("the leg stopped", || lock(blender).asked.iter().any(|a| a.0 == "code_stop")).await;
    assert!(left.iter().all(|l| now(&l.id).state == "live"));
    assert!(lock(blender).asked.iter().all(|a| a.0 != "code_stop" || a.1 == made[1].id));
    // A copy of a link with another file is a new link; the first keeps running.
    let mut copy = left[0].clone();
    copy.file = leg.clone();
    let more = c.save(vec![left[0].clone(), copy, left[1].clone(), left[2].clone()]).unwrap();
    assert!(more[1].id != more[0].id && now(&more[0].id).state == "live" && now(&more[1].id).state == "off");
    // The same twice is refused wherever the new one stands, and one file both ways.
    for links in [vec![to(&arm), more[0].clone()], vec![more[0].clone(), to(&arm)]] {
        assert!(c.save(links).unwrap_err().to_string().contains("arm_code.py would go to Blender twice"));
    }
    let back = |f: &str| c.save(vec![conn("blender", "freecad", &wheel), conn("freecad", "blender", f)]);
    assert!(back(&wheel).unwrap_err().to_string().contains("wheel.obj can't go both ways"));
    assert!(back(&file("other.obj")).is_ok());
    assert!(c.save((0..13).map(|n| to(&file(&format!("many{n}.py")))).collect()).unwrap_err().to_string().contains("12 links"));
    c.stop_all();
}

/// The same script in an app and in plain Python, and how fast a save gets there.
#[tokio::test(flavor = "multi_thread")]
async fn a_script_for_an_app_also_runs_in_python() {
    if links::find_program(&["python3"]).is_none() {
        return;
    }
    let d = std::env::var("TARICHA_SPEED_DIR").map(PathBuf::from).unwrap_or_else(|_| dir("plain"));
    let script = d.join("taricha_speed_test.py");
    let text = |n: usize| format!("import bpy\nbox = bpy.data.objects.new('a', None)\nbox.location = (1, 2, 3)\nbox.location.x += 1\nprint('version', {n})\ndef update(t):\n    control('Speed', 2.0, 0, 6)\n");
    std::fs::write(&script, text(0)).unwrap();
    let c = Connections::new(bridge_hub::BridgeHub::new("127.0.0.1:0").handle(), None);
    let id = c.save(vec![conn("vscode", "python", script.to_str().unwrap())]).unwrap().remove(0).id;
    assert!(c.views()[0].plan.as_ref().unwrap().text.contains("written for Blender"));
    c.start(&id).unwrap();
    until(&c, "ran", |n| n.state == "live" && n.output.contains("version 0")).await;
    let mut times = Vec::new();
    for n in 1..=20 {
        tokio::time::sleep(Duration::from_millis(370)).await;
        std::fs::write(&script, text(n)).unwrap();
        let begun = Instant::now();
        let mut noticed = 0;
        let now = || lock(&c.running)[&id].now.clone();
        while !now().output.trim_end().ends_with(&format!("version {n}")) {
            assert!(begun.elapsed() < Duration::from_secs(10), "{:?}", now());
            if noticed == 0 && now().count as usize > n {
                noticed = begun.elapsed().as_millis();
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        times.push((noticed, begun.elapsed().as_millis()));
    }
    println!("save to (noticed, output), ms: {times:?}");
    c.stop(&id);
    let _ = std::fs::remove_file(&script);
}

/// Moving a slider must not throw what moves into another pose.
#[test]
fn t_times_a_slider_goes_on_from_where_it_is() {
    let Some(python) = links::find_program(&["python3"]) else { return };
    // Written out: a Windows build can't reach the folder of the Linux that made it.
    let shared = dir("slider");
    std::fs::write(shared.join("taricha_code.py"), include_str!("../../../../bridges/shared/taricha_code.py")).unwrap();
    let test = r#"
import math, sys
sys.path.insert(0, sys.argv[1])
import taricha_code
now = [0.0]
taricha_code.clock = lambda: now[0]
got = []
code = taricha_code.Code(taricha_code.Host())
source = """
def update(t, dt):
    speed = control("Speed", 2.0, 0, 6)
    turns = control("Turns", 3, 0, 9)
    got.append((t * speed, 2 * math.pi * speed * t / 2, -(turns * 0.5) * t, t * 2, [t * n for n in (1, 2)], isinstance(speed, float), range(turns), t + speed))
"""
ask = {"key": "k", "source": "import math\nfrom __main__ import got\n" + source, "path": "/x/a.py", "windows_path": "a.py"}
state = code.run(ask)
assert state["error"] is None, state
def go(seconds):
    for _ in range(round(seconds * 60)):
        now[0] += 1 / 60
        code.tick()
        for p in code.programs.values(): p.asked = taricha_code.time.monotonic()
    assert code.state(ask)["error"] is None, code.state(ask)
    return got[-1]
near = lambda a, b: abs(a - b) < 1e-6
a = go(100)
assert near(a[0], 200) and near(a[1], math.pi * 200) and near(a[2], -150) and near(a[3], 200) and near(a[4][1], 200) and a[5] and len(a[6]) == 3 and near(a[7], 102), a
code.set(dict(ask, name="Speed", value=6)); code.set(dict(ask, name="Turns", value=9))
b = go(1 / 60)
assert near(b[0], 200.1) and near(b[1], math.pi * 200.1) and near(b[2], -150.075), b
# Typed: a speed up to 10, anything else up to its end, or to the fifth number.
typed = lambda name, value: next(c["value"] for c in code.set(dict(ask, name=name, value=value))["controls"] if c["name"] == name)
assert (typed("Speed", 8.5), typed("Speed", 99), typed("Speed", -1), typed("Turns", 99)) == (8.5, 10, 0, 9)
ask["source"] = ask["source"].replace("0, 9)", "0, 9, 20)")
code.run(ask)
assert (typed("Turns", 15), typed("Turns", 99)) == (15, 20)
typed("Speed", 8)
code.run(ask)
assert next(c["value"] for c in code.state(ask)["controls"] if c["name"] == "Speed") == 8
"#;
    let out = std::process::Command::new(python).args(["-B", "-c", test]).arg(&shared).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
}

#[tokio::test]
async fn only_the_users_changes_count() {
    let d = dir("saved-by-user");
    let (main, helper) = (d.join("a.py"), d.join("config.py"));
    std::fs::write(&main, "import config").unwrap();
    std::fs::write(&helper, "1").unwrap();
    let mut saved = Saved::new(&main);
    assert!(saved.look(false).await == Look::Saved);
    // The program rewrites the file beside it, while running and at the end.
    std::fs::write(&helper, "22").unwrap();
    assert!(saved.look(true).await == Look::Same);
    saved.after_run(false).await;
    assert!(saved.look(false).await == Look::Same);
    // The user changes it.
    std::fs::write(&helper, "333").unwrap();
    assert!(saved.look(false).await == Look::Changing && saved.look(false).await == Look::Saved);
    // A script that has nothing to do with this one, unless the one beside it needs it.
    let lone = d.join("another_robot.py");
    std::fs::write(&lone, "1").unwrap();
    assert!(saved.look(false).await == Look::Same && saved.look(false).await == Look::Same);
    std::fs::write(&helper, "import another_robot").unwrap();
    assert!(saved.look(false).await == Look::Changing && saved.look(false).await == Look::Saved);
    std::fs::write(&lone, "22").unwrap();
    assert!(saved.look(false).await == Look::Changing && saved.look(false).await == Look::Saved);
    // Saved while the script ran in an app: once more, and not again when it writes that itself.
    std::fs::write(&helper, "4444").unwrap();
    saved.after_run(true).await;
    assert!(saved.look(false).await == Look::Changing && saved.look(false).await == Look::Saved);
    std::fs::write(&helper, "55555").unwrap();
    saved.after_run(true).await;
    assert!(saved.look(false).await == Look::Same);
    std::fs::write(&main, "22").unwrap();
    assert!(saved.look(true).await == Look::Changing && saved.look(true).await == Look::Saved);
}

#[test]
fn a_file_the_user_changed_is_not_replaced() {
    let f = dir("made").join("arm.stl");
    assert!(Made::of(&f).is_none());
    std::fs::write(&f, "made").unwrap();
    let made = Made::of(&f).unwrap();
    assert_eq!(made.untouched(), Some(f.clone()));
    std::fs::write(&f, "by the user").unwrap();
    assert_eq!(made.untouched(), None);
}

/// Every app a connection can go to, with every file it takes, up to twelve
/// at once and all saved at the same moment. Stand-ins play the apps:
/// TARICHA_STUBS is a folder that is first on PATH, for the programs.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread")]
#[ignore]
async fn every_app_in_connections_of_twelve() {
    use std::os::unix::fs::PermissionsExt;
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt};
    let stubs = PathBuf::from(std::env::var("TARICHA_STUBS").unwrap());
    let d = std::env::var("TARICHA_SPEED_DIR").map(PathBuf::from).unwrap_or_else(|_| dir("every")).join("every");
    let _ = std::fs::remove_dir_all(&d);
    // A program that prints the file it got, and writes the one it should make.
    let program = "#!/bin/bash\nout=\nfor a in \"$@\"; do\n  if [ \"$out\" = next ]; then out=\"$a\"; continue; fi\n  case \"$a\" in -o|--output) out=next;; esac\n  for f in \"$a\" \"$a.inp\" \"$a/system/controlDict\" \"$a/project.godot\"; do [ -f \"$f\" ] && in=\"$f\"; done\ndone\necho \"ran $(cat \"$in\")\"\n[ -n \"$out\" ] && cp \"$in\" \"$out\"\nexit 0\n";
    for p in files::programs() {
        std::fs::write(stubs.join(p), program).unwrap();
        std::fs::set_permissions(stubs.join(p), std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let hub = bridge_hub::BridgeHub::new("127.0.0.1:8799");
    let handle = hub.handle();
    handle.set_key("0123456789abcdef0123456789abcdef".into());
    tokio::spawn(hub.run());
    tokio::time::sleep(Duration::from_millis(200)).await;
    for app in RUNS_CODE {
        let (r, mut w) = tokio::net::TcpStream::connect("127.0.0.1:8799").await.unwrap().into_split();
        let mut lines = tokio::io::BufReader::new(r).lines();
        w.write_all(format!("{{\"tool\":\"{app}\",\"tool_version\":\"1\",\"bridge_version\":\"1\",\"session_token\":null,\"listen\":true}}\n").as_bytes()).await.unwrap();
        // It shows that it has the key, or it gets no work.
        let hello: Value = serde_json::from_str(&lines.next_line().await.unwrap().unwrap()).unwrap();
        let proof = bridge_hub::proof_of("0123456789abcdef0123456789abcdef", &format!("addon:{app}:{}", hello["result"]["challenge"].as_str().unwrap()));
        w.write_all(format!("{}\n", json!({ "id": "proof", "ok": true, "result": { "proof": proof }, "error": null })).as_bytes()).await.unwrap();
        tokio::spawn(async move {
            while let Ok(Some(line)) = lines.next_line().await {
                let got: Value = serde_json::from_str(&line).unwrap();
                let result = match got["command"].as_str() {
                    Some("code_run") => json!({ "out": got["payload"]["source"], "running": true, "controls": [] }),
                    Some("code_state") => json!({ "loaded": true, "running": true, "controls": [] }),
                    _ => json!({}),
                };
                w.write_all(format!("{}\n", json!({ "id": got["id"], "ok": true, "result": result, "error": null })).as_bytes()).await.unwrap();
            }
        });
    }
    let mut all: Vec<(&str, String)> = Vec::new();
    for app in targets() {
        let ends = files::runs_of(app).flatten().map(|e| e.to_string()).chain(reads(app).iter().map(|e| format!(".{e}"))).chain(RUNS_CODE.contains(&app).then(|| ".py".to_string()));
        all.extend(ends.filter(|e| !e.starts_with('\\')).map(|e| (app, e)));
    }
    // One program makes the file for the next app.
    all.extend([("blender", ".scad"), ("freecad", ".slvs"), ("freecad", ".kicad_pcb"), ("blender", ".kicad_pcb"), ("prusaslicer", ".scad")].map(|(a, e)| (a, e.to_string())));
    all.sort();
    all.dedup();
    let mut apps: Vec<&str> = all.iter().map(|(a, _)| *a).collect();
    apps.dedup();
    println!("{} apps, {} ways: {apps:?}", apps.len(), all.len());
    assert_eq!(apps.len(), targets().len());
    let c = Connections::new(handle, Some(d.join("connections.json")));
    let mut times: Vec<(u128, String)> = Vec::new();
    for (g, part) in all.chunks(MAX_GROUP).enumerate() {
        let links: Vec<Connection> = part.iter().enumerate().map(|(i, (app, end))| {
            let own = d.join(format!("{g}-{i}-{app}"));
            let f = match end.trim_start_matches('/') {
                "controldict" => own.join("system/controlDict"),
                "cargo.toml" => own.join("Cargo.toml"),
                rest => own.join(if end.starts_with('/') { rest.to_string() } else { format!("a{rest}") }),
            };
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            std::fs::write(&f, "saved 0 .").unwrap();
            Connection { unit: "mm".into(), ..conn("vscode", app, f.to_str().unwrap()) }
        }).collect();
        let saved = c.save(links).unwrap();
        assert!(saved.iter().all(|s| s.group == saved[0].group));
        for s in &saved {
            c.start(&s.id).unwrap_or_else(|e| panic!("{} {}: {e:#}", s.to, s.file));
        }
        let mut counts = vec![0; saved.len()];
        for n in 0..=5 {
            if n > 0 {
                tokio::time::sleep(Duration::from_millis(700)).await;
                for s in &saved {
                    std::fs::write(&s.file, format!("saved {n} .")).unwrap();
                }
            }
            let begun = Instant::now();
            let mut left: Vec<usize> = (0..saved.len()).collect();
            while !left.is_empty() {
                left.retain(|&i| {
                    let now = lock(&c.running)[&saved[i].id].now.clone();
                    assert!(now.state != "error", "{} {}: {now:?}", saved[i].to, saved[i].file);
                    let printed = now.output.contains(&format!("saved {n} ."));
                    // A reader prints nothing: it says when it shows the file.
                    let done = now.state == "live" && now.count > counts[i] && (printed || now.message.contains("shows the latest"));
                    if done {
                        counts[i] = now.count;
                        if n > 0 {
                            times.push((begun.elapsed().as_millis(), format!("{}{}", saved[i].to, part[i].1)));
                        }
                    }
                    !done
                });
                assert!(begun.elapsed() < Duration::from_secs(20), "no answer: {:?}", left.iter().map(|&i| (&saved[i].to, &saved[i].file, lock(&c.running)[&saved[i].id].now.clone())).collect::<Vec<_>>());
                tokio::time::sleep(Duration::from_millis(4)).await;
            }
        }
        c.stop_all();
    }
    times.sort();
    let at = |p: usize| &times[(times.len() - 1) * p / 100];
    println!("{} saves, ms: middle {:?}, 95% {:?}, slowest {:?}, over 300: {}", times.len(), at(50), at(95), at(100), times.iter().filter(|t| t.0 > 300).count());
    let _ = std::fs::remove_dir_all(&d);
}

/// The add-on as it is installed, and the hub: each knows the other by the
/// key, and with another key nothing is read or run.
#[tokio::test(flavor = "multi_thread")]
async fn add_on_and_hub_know_each_other() {
    let Some(python) = crate::links::find_program(&["python3", "python"]) else { return };
    let key = "0123456789abcdef0123456789abcdef";
    let d = std::env::temp_dir().join(format!("taricha-know-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    std::fs::write(d.join("taricha_live.py"), include_str!("../../../../bridges/shared/taricha_live.py")).unwrap();
    std::fs::write(d.join("taricha_code.py"), include_str!("../../../../bridges/shared/taricha_code.py")).unwrap();
    std::fs::write(d.join("app.py"), "import sys, time, taricha_live\ntaricha_live.HUB = ('127.0.0.1', int(sys.argv[1]))\nl = taricha_live.LiveLink('krita', 'Krita', '5', {'get_state': lambda: 'open file'})\nl.start()\nend = time.time() + 8\nwhile time.time() < end:\n    l.pump()\n    time.sleep(0.01)\n").unwrap();
    for (beside, known) in [(key, true), ("ffffffffffffffffffffffffffffffff", false)] {
        std::fs::write(d.join("link.key"), beside).unwrap();
        let hub = bridge_hub::BridgeHub::new("127.0.0.1:0");
        let handle = hub.handle();
        handle.set_key(key.into());
        tokio::spawn(hub.run());
        while !handle.status().running {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        let port = handle.status().addr.rsplit(':').next().unwrap().to_string();
        let mut app = std::process::Command::new(&python).arg("-B").arg(d.join("app.py")).arg(port).spawn().unwrap();
        let begin = Instant::now();
        while handle.live("krita").is_none() && !handle.keyless("krita") && begin.elapsed() < Duration::from_secs(20) {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        let state = handle.call("krita", "get_state", json!({}), Duration::from_secs(5)).await;
        let code = handle.call("krita", "code_run", json!({ "key": "k", "path": "/a.py", "windows_path": "C:\\a.py", "source": "print(1)" }), Duration::from_secs(5)).await;
        let _ = app.kill();
        let _ = app.wait();
        if known {
            assert_eq!(state.unwrap(), "open file");
            assert!(code.unwrap()["error"].is_null());
        } else {
            for no in [state, code] {
                assert!(no.unwrap_err().to_string().contains("has no command"));
            }
            assert!(Connections::new(handle, None).waiting("krita").contains("older add-on"));
        }
    }
    std::fs::remove_dir_all(&d).unwrap();
}

/// With a real app (TARICHA_TEST_APP: freecad, krita, kicad or qgis) whose add-on links to TARICHA_TEST_PORT.
#[tokio::test(flavor = "multi_thread")]
#[ignore]
async fn real_app_runs_code_and_takes_formulas() {
    let port = std::env::var("TARICHA_TEST_PORT").unwrap();
    let d = PathBuf::from(std::env::var("TARICHA_TEST_DIR").unwrap());
    let app = std::env::var("TARICHA_TEST_APP").unwrap();
    let hub = bridge_hub::BridgeHub::new(&format!("127.0.0.1:{port}"));
    let handle = hub.handle();
    handle.set_key("0123456789abcdef0123456789abcdef".into());
    tokio::spawn(hub.run());
    let begin = Instant::now();
    while handle.live(&app).is_none() {
        assert!(begin.elapsed() < Duration::from_secs(150), "{app} never linked");
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    println!("linked after {:?}", begin.elapsed());
    println!("state {}", handle.call(&app, "get_state", json!({}), Duration::from_secs(20)).await.unwrap());
    let c = Connections::new(handle.clone(), None);
    let script = d.join(format!("work_{app}.py"));
    std::fs::write(&script, match app.as_str() {
        "freecad" => include_str!("../../../../bridges/shared/examples/robot_arm_freecad.py"),
        "krita" => "from krita import Krita\nk = Krita.instance()\nd = k.activeDocument()\nif d is None:\n    d = k.createDocument(200, 100, 'test', 'RGBA', 'U8', '', 300.0)\n    k.activeWindow().addView(d)\nn = d.createNode('from Taricha', 'paintlayer')\nd.rootNode().addChildNode(n, None)\nprint('ready')\n",
        "qgis" => "from qgis.core import QgsFeature, QgsGeometry, QgsPointXY, QgsProject, QgsVectorLayer\nlayer = QgsVectorLayer('Point?crs=EPSG:4326', 'From Taricha', 'memory')\nf = QgsFeature()\nf.setGeometry(QgsGeometry.fromPointXY(QgsPointXY(control('East', 20, 0, 30), 45.0)))\nlayer.dataProvider().addFeatures([f])\nQgsProject.instance().addMapLayer(layer)\nprint('ready')\n",
        _ => "import pcbnew\nb = pcbnew.GetBoard()\ns = pcbnew.PCB_SHAPE(b)\ns.SetShape(pcbnew.SHAPE_T_SEGMENT)\ns.SetStart(pcbnew.VECTOR2I(0, 0))\ns.SetEnd(pcbnew.VECTOR2I(pcbnew.FromMM(control('Length', 20, 1, 50)), 0))\nb.Add(s)\nprint('ready')\n",
    }).unwrap();
    let id = c.save(vec![conn("vscode", &app, script.to_str().unwrap())]).unwrap().remove(0).id;
    c.start(&id).unwrap();
    until(&c, "ran the code", |n| n.state == "live").await;
    println!("controls {}", c.views()[0].now.controls);
    let good = std::fs::read_to_string(&script).unwrap();
    std::fs::write(&script, format!("{good}\ndef (\n")).unwrap();
    until(&c, "showed the typo", |n| n.state == "error").await;
    std::fs::write(&script, format!("{good}\nprint('changed while running')\n")).unwrap();
    let saved = Instant::now();
    until(&c, "ran the fix", |n| n.state == "live" && n.output.contains("changed while running")).await;
    println!("from save to running: {:?}", saved.elapsed());
    if app == "freecad" {
        let sheet = "arm = 500 mm\nangle = 60 deg\nreach = arm * cos(angle) in mm\nmass = 2 L * oak.density in kg\n";
        crate::formulas::send(&handle, &app, sheet, 0.0).await.unwrap();
        let read = crate::formulas::read(&handle, &app, sheet, 0.0).await.unwrap();
        assert!(read.text.is_none() && read.tested.iter().all(|r| r.same), "{read:?}");
        std::fs::write(&script, "import FreeCAD, FreeCADGui\nd = FreeCAD.ActiveDocument\ns = [o for o in d.Objects if o.TypeId == 'Spreadsheet::Sheet'][0]\ns.set(s.getCellFromAlias('arm'), '=750 mm')\nd.recompute()\nb = d.addObject('Part::Box', 'Block')\nb.Length, b.Width, b.Height = 40, 30, 10\nd.recompute()\nFreeCADGui.Selection.clearSelection()\nFreeCADGui.Selection.addSelection(b)\nprint('changed the arm')\n").unwrap();
        until(&c, "changed the number", |n| n.output.contains("changed the arm")).await;
        let read = crate::formulas::read(&handle, &app, sheet, 0.0).await.unwrap();
        assert!(read.text.as_deref().is_some_and(|t| t.starts_with("arm = 750 mm\n")) && read.tested.iter().all(|r| r.same), "{read:?}");
        let part = crate::formulas::measure(&handle, &app).await.unwrap();
        assert!(part["text"].as_str().unwrap().contains("part_volume = 12000 mm^3"), "{part}");
        assert_eq!(crate::formulas::dress(&handle, &app, "gold").await.unwrap(), 1);
        // The files Taricha writes, read by the open app.
        for file in ["block.step", "block.stl"] {
            let from = d.join(file);
            assert!(from.is_file(), "put {file} in TARICHA_TEST_DIR");
            c.stop(&id);
            let other = c.save(vec![conn("openscad", &app, from.to_str().unwrap())]).unwrap().remove(0).id;
            c.start(&other).unwrap();
            let view = |c: &Connections| c.views().into_iter().find(|v| v.connection.id == other).unwrap().now;
            for _ in 0..200 {
                if ["live", "error"].contains(&view(&c).state) { break; }
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
            println!("{file}: {:?}", view(&c));
            assert_eq!(view(&c).state, "live");
            c.delete(&other).unwrap();
        }
    }
    if app == "qgis" {
        // Run twice, and still one layer.
        println!("layers {}", handle.call(&app, "get_layers", json!({}), Duration::from_secs(20)).await.unwrap());
        let sheet = "arm = 500 mm\nangle = 60 deg\nreach = arm * cos(angle) in mm\n";
        crate::formulas::send(&handle, &app, sheet, 0.0).await.unwrap();
        let read = crate::formulas::read(&handle, &app, sheet, 0.0).await.unwrap();
        assert!(read.text.is_none() && read.tested.iter().all(|r| r.same), "{read:?}");
        std::fs::write(&script, "from qgis.core import QgsExpression, QgsExpressionContext, QgsExpressionContextUtils, QgsProject\np = QgsProject.instance()\nc = QgsExpressionContext([QgsExpressionContextUtils.projectScope(p)])\nprint('expression', QgsExpression('@reach * 4').evaluate(c))\nQgsExpressionContextUtils.setProjectVariable(p, 'arm', 0.75)\nprint('changed the arm')\n").unwrap();
        let now = until(&c, "changed the number", |n| n.output.contains("changed the arm")).await;
        assert!(now.output.contains("expression 1.0"), "{now:?}");
        let read = crate::formulas::read(&handle, &app, sheet, 0.0).await.unwrap();
        assert!(read.text.as_deref().is_some_and(|t| t.starts_with("arm = 750 mm\n")), "{read:?}");
        // A map file, read again after each save.
        let point = |x: u32| format!("{{\"type\":\"Feature\",\"properties\":{{}},\"geometry\":{{\"type\":\"Point\",\"coordinates\":[{x},45]}}}}");
        let map = d.join("map.geojson");
        let save = |points: &[u32]| std::fs::write(&map, format!("{{\"type\":\"FeatureCollection\",\"features\":[{}]}}", points.iter().map(|x| point(*x)).collect::<Vec<_>>().join(","))).unwrap();
        save(&[1]);
        let other = c.save(vec![conn("vscode", &app, map.to_str().unwrap())]).unwrap().remove(0).id;
        c.start(&other).unwrap();
        let view = |c: &Connections| c.views().into_iter().find(|v| v.connection.id == other).unwrap().now;
        for round in 1..=2 {
            for _ in 0..150 {
                if view(&c).count >= round || view(&c).state == "error" { break; }
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
            println!("map: {:?}", view(&c));
            assert!(view(&c).state == "live" && view(&c).count >= round);
            if round == 1 { save(&[1, 2, 3]); }
        }
        std::fs::write(&script, "from qgis.core import QgsProject\nfor l in QgsProject.instance().mapLayers().values():\n    print(l.name(), l.featureCount(), len(list(l.getFeatures())))\nprint('counted')\n").unwrap();
        let id = c.views().into_iter().find(|v| v.connection.id != other).unwrap().connection.id;
        for _ in 0..100 {
            if c.views().into_iter().find(|v| v.connection.id == id).unwrap().now.output.contains("counted") { break; }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        let said = c.views().into_iter().find(|v| v.connection.id == id).unwrap().now.output;
        assert!(said.contains("map 3 3"), "{said}");
    }
    let view = handle.call(&app, "get_view", json!({}), Duration::from_secs(20)).await.unwrap();
    println!("picture of {} letters", view["image"].as_str().unwrap_or_default().len());
}

/// With a real Blender whose add-on links to TARICHA_TEST_PORT; TARICHA_TEST_DIR is
/// a folder both sides can reach. A stand-in plays FreeCAD.
#[tokio::test(flavor = "multi_thread")]
#[ignore]
async fn real_blender_runs_code_and_sends_parts() {
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt};
    let port = std::env::var("TARICHA_TEST_PORT").unwrap();
    let d = PathBuf::from(std::env::var("TARICHA_TEST_DIR").unwrap());
    let hub = bridge_hub::BridgeHub::new(&format!("127.0.0.1:{port}"));
    let handle = hub.handle();
    handle.set_key("0123456789abcdef0123456789abcdef".into());
    tokio::spawn(hub.run());
    let c = Connections::new(handle.clone(), None);
    let script = example("blender", &d).unwrap();
    let id = c.save(vec![conn("vscode", "blender", script.to_str().unwrap())]).unwrap().remove(0).id;
    c.start(&id).unwrap();
    until(&c, "waited for Blender", |n| n.state == "waiting").await;
    let now = until(&c, "ran in Blender", |n| n.state == "live").await;
    assert_eq!(now.controls.as_array().unwrap().len(), 4, "{now:?}");
    // A typo keeps the old version running, a fix goes in.
    let good = std::fs::read_to_string(&script).unwrap();
    std::fs::write(&script, format!("{good}\ndef (\n")).unwrap();
    let now = until(&c, "showed the typo", |n| n.state == "error").await;
    assert!(now.message.contains("still running"), "{now:?}");
    std::fs::write(&script, format!("{good}\nprint('changed while running')\n")).unwrap();
    let saved = Instant::now();
    until(&c, "ran the fix", |n| n.state == "live" && n.output.contains("changed while running")).await;
    println!("from save to running: {:?}", saved.elapsed());
    // The same for a file the script imports, and for a model.
    let beside = d.join("arm_sizes.py");
    std::fs::write(&beside, "SIZE = 'small'\n").unwrap();
    std::fs::write(&script, format!("import arm_sizes\n{good}\nprint('it is ' + arm_sizes.SIZE)\n")).unwrap();
    until(&c, "imported it", |n| n.output.contains("it is small")).await;
    std::fs::write(&beside, "SIZE = 'very big'\n").unwrap();
    let saved = Instant::now();
    until(&c, "read what it imports again", |n| n.output.contains("it is very big")).await;
    println!("from save of an imported file to running: {:?}", saved.elapsed());
    std::fs::write(&script, &good).unwrap();
    let stl = d.join("part.stl");
    let corner = |n: usize| format!("solid a\nfacet normal 0 0 1\nouter loop\nvertex 0 0 0\nvertex {n} 0 0\nvertex 0 1 0\nendloop\nendfacet\nendsolid a\n");
    std::fs::write(&stl, corner(1)).unwrap();
    let file = c.save(vec![conn("file", "blender", stl.to_str().unwrap())]).unwrap().remove(0).id;
    c.start(&file).unwrap();
    let count = |n: u64| { let (c, file) = (&c, &file); async move {
        while c.views().iter().any(|v| v.connection.id == *file && v.now.count < n) { tokio::time::sleep(Duration::from_millis(5)).await; }
    } };
    tokio::time::timeout(Duration::from_secs(20), count(1)).await.unwrap();
    for n in 2..7 {
        tokio::time::sleep(Duration::from_millis(500)).await;
        std::fs::write(&stl, corner(n * 10)).unwrap();
        let saved = Instant::now();
        tokio::time::timeout(Duration::from_secs(20), count(n as u64)).await.unwrap();
        println!("from save of an STL to seeing it: {:?}", saved.elapsed());
    }
    c.delete(&file).unwrap();
    until(&c, "ran the arm again", |n| n.state == "live" && n.moving).await;
    c.control(&id, "Speed", json!(3)).await.unwrap();
    assert_eq!(c.views()[0].now.controls[2]["value"], json!(3.0));
    // Typed, past the slider's end (4).
    c.control(&id, "Speed", json!(10)).await.unwrap();
    assert_eq!(c.views()[0].now.controls[2]["value"], json!(10.0));

    let made = c.motion(&id, 1.0).await.unwrap();
    let table = std::fs::read_to_string(&made[1]).unwrap();
    assert!(made[0].exists() && table.lines().count() == 32 && table.starts_with("time (s),"), "{table}");

    // Formulas go in, Blender works them out, and a number changed there comes back.
    let sheet = "arm = 500 mm\nangle = 60 deg\nreach = arm * cos(angle) in mm\nswing = angle * sin(t * 2)\n";
    crate::formulas::send(&handle, "blender", sheet, 0.0).await.unwrap();
    let read = crate::formulas::read(&handle, "blender", sheet, 0.0).await.unwrap();
    assert!(read.text.is_none() && read.tested.iter().all(|r| r.same), "{read:?}");
    std::fs::write(&script, "import bpy\no = bpy.data.objects['Formulas']\no['arm'] = 0.75\no.update_tag()\nbpy.ops.object.select_all(action='DESELECT')\nbpy.ops.mesh.primitive_cube_add(size=2)\nprint('changed the arm')\n").unwrap();
    until(&c, "changed the number", |n| n.output.contains("changed the arm")).await;
    let read = crate::formulas::read(&handle, "blender", sheet, 0.0).await.unwrap();
    assert!(read.text.as_deref().is_some_and(|t| t.starts_with("arm = 750 mm\n")) && read.tested.iter().all(|r| r.same), "{read:?}");
    let part = crate::formulas::measure(&handle, "blender").await.unwrap();
    assert!(part["text"].as_str().unwrap().contains("part_volume = 8000000000 mm^3"), "{part}");
    assert_eq!(crate::formulas::dress(&handle, "blender", "steel").await.unwrap(), 1);
    std::fs::write(&script, good).unwrap();
    until(&c, "ran the arm again", |n| n.state == "live" && n.moving).await;
    c.delete(&id).unwrap();

    // Blender's parts (metres) reach the stand-in in millimetres.
    let stream = tokio::net::TcpStream::connect(format!("127.0.0.1:{port}")).await.unwrap();
    let (r, mut w) = stream.into_split();
    let mut lines = tokio::io::BufReader::new(r).lines();
    w.write_all(b"{\"tool\":\"freecad\",\"tool_version\":\"1\",\"bridge_version\":\"1\",\"session_token\":null,\"listen\":true}\n").await.unwrap();
    let hello: Value = serde_json::from_str(&lines.next_line().await.unwrap().unwrap()).unwrap();
    let proof = bridge_hub::proof_of("0123456789abcdef0123456789abcdef", &format!("addon:freecad:{}", hello["result"]["challenge"].as_str().unwrap()));
    w.write_all(format!("{}\n", json!({ "id": "proof", "ok": true, "result": { "proof": proof }, "error": null })).as_bytes()).await.unwrap();
    let mut all = conn("blender", "freecad", "");
    all.all = true;
    let id = c.save(vec![all]).unwrap().remove(0).id;
    c.start(&id).unwrap();
    let line = tokio::time::timeout(Duration::from_secs(20), lines.next_line()).await.unwrap().unwrap().unwrap();
    let got: Value = serde_json::from_str(&line).unwrap();
    assert_eq!((got["command"].as_str(), got["payload"]["scale"].as_f64()), (Some("model_in"), Some(1000.0)));
    assert!(got["payload"]["objects"].as_array().unwrap().iter().any(|o| o["name"] == "Upper arm"));
    w.write_all(format!("{{\"id\":{},\"ok\":true,\"result\":{{}},\"error\":null}}\n", got["id"]).as_bytes()).await.unwrap();
    until(&c, "followed the parts", |n| n.state == "live" && n.message.contains("from Blender")).await;
    // From a saved script through Blender to the next app.
    let cube = |x: usize| format!("import bpy\nbpy.ops.mesh.primitive_cube_add(location=({x}, 0, 0))\nbpy.context.object.name = 'Cube {x} here'\n");
    std::fs::write(&script, cube(0)).unwrap();
    let first = c.save(vec![conn("vscode", "blender", script.to_str().unwrap())]).unwrap().remove(0).id;
    c.start(&first).unwrap();
    for n in 0..6 {
        let saved = Instant::now();
        if n > 0 {
            std::fs::write(&script, cube(n)).unwrap();
        }
        loop {
            let line = tokio::time::timeout(Duration::from_secs(20), lines.next_line()).await.unwrap().unwrap().unwrap();
            let got: Value = serde_json::from_str(&line).unwrap();
            w.write_all(format!("{{\"id\":{},\"ok\":true,\"result\":{{}},\"error\":null}}\n", got["id"]).as_bytes()).await.unwrap();
            if line.contains(&format!("Cube {n} here")) {
                break;
            }
        }
        if n > 0 {
            println!("from a saved script through Blender to the next app: {:?}", saved.elapsed());
        }
        tokio::time::sleep(Duration::from_millis(600)).await;
    }
    c.stop_all();
}

/// With OpenSCAD on this computer and a real Blender whose add-on links to
/// TARICHA_TEST_PORT: each save of a .scad file shows in Blender, at its size.
#[tokio::test(flavor = "multi_thread")]
#[ignore]
async fn real_openscad_shows_in_blender() {
    let hub = bridge_hub::BridgeHub::new(&format!("127.0.0.1:{}", std::env::var("TARICHA_TEST_PORT").unwrap()));
    let handle = hub.handle();
    handle.set_key("0123456789abcdef0123456789abcdef".into());
    tokio::spawn(hub.run());
    let d = PathBuf::from(std::env::var("TARICHA_TEST_DIR").unwrap());
    let file = d.join("box_with_lid.scad");
    let text = include_str!("../../../../templates/box_with_lid.scad");
    std::fs::write(&file, text).unwrap();
    println!("OpenSCAD: {:?}", files::locate("openscad", &["openscad"]));
    let c = Connections::new(handle.clone(), None);
    let id = c.save(vec![conn("openscad", "blender", file.to_str().unwrap())]).unwrap().remove(0).id;
    c.start(&id).unwrap();
    until(&c, "waited for Blender", |n| n.state == "waiting").await;
    let begin = Instant::now();
    while handle.live("blender").is_none() {
        assert!(begin.elapsed() < Duration::from_secs(90), "Blender never linked");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    until(&c, "showed the box", |n| n.state == "live" && n.count > 0).await;
    let see = || async { handle.call("blender", "model_see", json!({}), Duration::from_secs(20)).await.unwrap().to_string() };
    println!("first: {}", see().await);
    for width in [80, 120, 45, 200, 60] {
        tokio::time::sleep(Duration::from_millis(1500)).await;
        let before = c.views()[0].now.count;
        std::fs::write(&file, text.replace("width = 60;", &format!("width = {width};"))).unwrap();
        let saved = Instant::now();
        until(&c, "showed the new size", |n| n.state == "live" && n.count > before).await;
        println!("width {width}: {:?} {}", saved.elapsed(), see().await);
    }
    // A typo: what was there stays, and the message says what is wrong.
    std::fs::write(&file, text.replace("width = 60;", "width = ;")).unwrap();
    let now = until(&c, "said that there is a typo", |n| n.state == "error").await;
    println!("typo: {} | {}\nstill there: {}", now.message, now.output, see().await);
    std::fs::write(&file, text.replace("width = 60;", "width = 90;")).unwrap();
    until(&c, "went on after the typo", |n| n.state == "live").await;
    println!("after the typo: {}", see().await);
    c.stop_all();
}

/// With a real FreeCAD and a real Blender whose add-ons link to TARICHA_TEST_PORT:
/// a dimension of a FreeCAD part is changed in Blender, FreeCAD builds the part
/// again, and Blender gets the new shape. TARICHA_TEST_DIR is a folder for the scripts.
#[tokio::test(flavor = "multi_thread")]
#[ignore]
async fn a_dimension_changed_in_real_blender_rebuilds_the_part_in_real_freecad() {
    let hub = bridge_hub::BridgeHub::new(&format!("127.0.0.1:{}", std::env::var("TARICHA_TEST_PORT").unwrap()));
    let handle = hub.handle();
    handle.set_key("0123456789abcdef0123456789abcdef".into());
    tokio::spawn(hub.run());
    let begin = Instant::now();
    for app in ["freecad", "blender"] {
        while handle.live(app).is_none() {
            assert!(begin.elapsed() < Duration::from_secs(150), "{app} never linked");
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
    }
    let d = PathBuf::from(std::env::var("TARICHA_TEST_DIR").unwrap());
    let c = Connections::new(handle.clone(), None);
    let state = |id: &str| c.views().into_iter().find(|v| v.connection.id == id).unwrap().now;
    let live = |id: String| { let state = &state; async move {
        for _ in 0..600 {
            if state(&id).state == "live" { return; }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        panic!("not live: {:?}", state(&id));
    } };
    // A plate with a hole, 60 x 40 x 25 mm, whose width is a named number.
    let part = d.join("part.py");
    std::fs::write(&part, "import FreeCAD\nd = FreeCAD.ActiveDocument or FreeCAD.newDocument('Test')\nv = d.addObject('App::VarSet', 'Sizes')\nv.addProperty('App::PropertyLength', 'plate_width')\nv.plate_width = 60\nb = d.addObject('Part::Box', 'Block')\nb.Width, b.Height = 40, 25\nb.setExpression('Length', 'Sizes.plate_width')\nh = d.addObject('Part::Cylinder', 'Drill')\nh.Radius, h.Height = 5, 25\nh.setExpression('Placement.Base.x', 'Sizes.plate_width / 2')\nh.Placement.Base.y = 20\np = d.addObject('Part::Cut', 'Plate')\np.Base, p.Tool = b, h\nb.Visibility = h.Visibility = False\nd.recompute()\n").unwrap();
    let id = c.save(vec![conn("vscode", "freecad", part.to_str().unwrap())]).unwrap().remove(0).id;
    c.start(&id).unwrap();
    live(id).await;
    let mut parts = conn("freecad", "blender", "");
    parts.all = true;
    let id = c.save(vec![parts]).unwrap().remove(0).id;
    c.start(&id).unwrap();
    live(id).await;
    let width = || async {
        let seen = handle.call("blender", "model_see", json!({}), Duration::from_secs(20)).await.unwrap();
        let of = |name: &str| seen["parts"].as_array().unwrap().iter().find(|p| p["name"] == name).unwrap_or_else(|| panic!("no {name}: {seen}"))["size"][0].as_f64().unwrap();
        of("Plate")
    };
    assert!((width().await - 0.06).abs() < 1e-5);

    let own = crate::formulas::own_of(&handle, "freecad").await.unwrap();
    println!("made in FreeCAD:\n{}", own.text);
    assert!(own.text.contains("plate_width = 60 mm"), "{}", own.text);
    crate::formulas::send(&handle, "blender", &own.text, 0.0).await.unwrap();
    let change = d.join("change.py");
    std::fs::write(&change, "x = 1\n").unwrap();
    let id = c.save(vec![conn("vscode", "blender", change.to_str().unwrap())]).unwrap().remove(0).id;
    c.start(&id).unwrap();
    live(id).await;
    let mut sheet = own.text;
    for (metres, line) in [(0.07, "plate_width = 70 mm"), (0.12, "plate_width = 120 mm"), (0.045, "plate_width = 45 mm")] {
        std::fs::write(&change, format!("import bpy\no = bpy.data.objects['Formulas']\no['plate_width'] = {metres}\no.update_tag()\n")).unwrap();
        let begin = Instant::now();
        sheet = loop {
            assert!(begin.elapsed() < Duration::from_secs(20), "Blender's number never came");
            if let Some(new) = crate::formulas::read(&handle, "blender", &sheet, 0.0).await.unwrap().text { break new; }
            tokio::time::sleep(Duration::from_millis(20)).await;
        };
        assert!(sheet.contains(line), "{sheet}");
        let read = Instant::now();
        crate::formulas::give_back(&handle, "freecad", &sheet, &["plate_width".into()]).await.unwrap();
        while (width().await - metres).abs() > 1e-5 {
            assert!(read.elapsed() < Duration::from_secs(20), "Blender still shows {}", width().await);
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        println!("{line}: the new shape is in Blender after {:?}", read.elapsed());
    }
    c.stop_all();
}

/// The same port, key and folder as above, FreeCAD only: its parts as an exact
/// STEP file for SolidWorks, which stays right while they change.
#[tokio::test(flavor = "multi_thread")]
#[ignore]
async fn real_freecad_writes_exact_shapes() {
    let hub = bridge_hub::BridgeHub::new(&format!("127.0.0.1:{}", std::env::var("TARICHA_TEST_PORT").unwrap()));
    let handle = hub.handle();
    handle.set_key("0123456789abcdef0123456789abcdef".into());
    tokio::spawn(hub.run());
    let begin = Instant::now();
    while handle.live("freecad").is_none() {
        assert!(begin.elapsed() < Duration::from_secs(150), "FreeCAD never linked");
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    let d = PathBuf::from(std::env::var("TARICHA_TEST_DIR").unwrap());
    let c = Connections::new(handle.clone(), None);
    let state = |id: &str| c.views().into_iter().find(|v| v.connection.id == id).unwrap().now;
    // A plate with a round hole, in a group that stands 100 mm to the side, and a pin.
    let script = d.join("part.py");
    let base = "import FreeCAD, os\nd = FreeCAD.ActiveDocument or FreeCAD.newDocument('Test')\nb = d.addObject('Part::Box', 'Block')\nb.Length, b.Width, b.Height = WIDTH, 40, 8\nh = d.addObject('Part::Cylinder', 'Drill')\nh.Radius, h.Height = 5, 8\nh.Placement.Base = FreeCAD.Vector(20, 20, 0)\np = d.addObject('Part::Cut', 'Plate')\np.Base, p.Tool = b, h\nb.Visibility = h.Visibility = False\nn = d.addObject('Part::Cylinder', 'Pin')\nGROUP\nd.recompute()\nif not d.FileName: d.saveAs(os.path.join(os.path.dirname(__file__), 'plate.FCStd'))\n";
    let write = |width: u32, group: &str| std::fs::write(&script, base.replace("WIDTH", &width.to_string()).replace("GROUP", group)).unwrap();
    write(60, "");
    let id = c.save(vec![conn("vscode", "freecad", script.to_str().unwrap())]).unwrap().remove(0).id;
    c.start(&id).unwrap();
    for _ in 0..600 {
        if state(&id).state == "live" { break; }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(state(&id).state == "live", "{:?}", state(&id));
    let code = id;
    let id = c.save(vec![Connection { all: true, ..conn("freecad", "solidworks", "") }]).unwrap().remove(0).id;
    c.start(&id).unwrap();
    let step = d.join("plate.step");
    let text = || std::fs::read_to_string(&step).unwrap_or_default();
    let has = |what: &str| text().contains(what);
    for (width, group) in [(60, ""), (75, ""), (110, ""), (90, "g = d.addObject('App::Part', 'Group')\ng.Placement.Base.x = 100\ng.addObject(p)")] {
        let (begin, runs) = (Instant::now(), state(&code).count);
        write(width, group);
        while state(&code).count == runs && width != 60 {
            tokio::time::sleep(Duration::from_millis(2)).await;
        }
        let ran = begin.elapsed();
        let corner = if group.is_empty() { width } else { width + 100 };
        while !has(&format!("({corner}.,40.,8.)")) {
            assert!(begin.elapsed() < Duration::from_secs(8), "{width}: {:?} {:?}", state(&code), state(&id));
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        println!("{width} mm: the exact shape is in the file {:?} after the script was saved, {:?} after it ran", begin.elapsed(), begin.elapsed() - ran);
        assert!(has("CYLINDRICAL_SURFACE") && !has("TRIANGULATED") && text().trim_end().ends_with("END-ISO-10303-21;"));
        assert_eq!(has("'Plate'"), group.is_empty(), "a name of a part");
    }
    assert!(std::fs::read_dir(&d).unwrap().flatten().filter(|f| f.path().extension().is_some_and(|e| e == "step")).count() == 1);
    // How long the add-on itself takes FreeCAD's time: an ask without news.
    let begin = Instant::now();
    for _ in 0..50 {
        handle.call("freecad", "model_step", json!({ "key": "t", "all": true }), CALL_LIMIT).await.unwrap();
    }
    println!("one look takes {:?}", begin.elapsed() / 50);
    c.stop_all();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_size_changes_only_after_a_yes() {
    let (hub, apps) = stand_ins().await;
    let c = Connections::new(hub, None);
    let all = |from, to| Connection { all: true, ..conn(from, to, "") };
    let both = c.save(vec![all("freecad", "blender"), all("blender", "freecad")]).unwrap();
    let id = &both[0].id;
    assert!(c.size_find(id).await.unwrap_err().to_string().contains("is off"));
    for l in &both {
        c.start(&l.id).unwrap();
    }
    assert!(c.size_find(&both[1].id).await.unwrap_err().to_string().contains("only a part from FreeCAD"));
    let asked = |tool: &str, what: &str| lock(&apps[tool]).asked.iter().filter(|a| a.0 == what).count();
    let found = c.size_find(id).await.unwrap();
    assert_eq!((found.part.as_str(), found.fits[0].name.as_str(), found.fits[0].value), ("Plate", "Plate 500.0", 70.0));
    assert_eq!((asked("freecad", "model_size_find"), asked("freecad", "model_size_set"), asked("blender", "model_size_done")), (1, 0, 0));
    assert!(c.size_set(id, "Plate", &Size { value: f64::NAN, ..found.fits[0].clone() }).await.is_err());
    c.size_set(id, "Plate", &found.fits[0]).await.unwrap();
    assert_eq!((asked("freecad", "model_size_set"), asked("blender", "model_size_done")), (1, 1));
    c.stop_all();
    assert!(c.size_set(id, "Plate", &found.fits[0]).await.is_err());
    assert_eq!(asked("freecad", "model_size_set"), 1);
}

/// With a real FreeCAD and a real Blender, as in the test above: the shape of a
/// copy is changed in Blender, Taricha finds the size, and FreeCAD takes it only
/// after a yes. Looking leaves nothing behind in FreeCAD. Prints the times.
#[tokio::test(flavor = "multi_thread")]
#[ignore]
async fn a_shape_changed_in_real_blender_becomes_a_size_in_real_freecad() {
    let hub = bridge_hub::BridgeHub::new(&format!("127.0.0.1:{}", std::env::var("TARICHA_TEST_PORT").unwrap()));
    let handle = hub.handle();
    handle.set_key("0123456789abcdef0123456789abcdef".into());
    tokio::spawn(hub.run());
    let begin = Instant::now();
    for app in ["freecad", "blender"] {
        while handle.live(app).is_none() {
            assert!(begin.elapsed() < Duration::from_secs(150), "{app} never linked");
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
    }
    let d = PathBuf::from(std::env::var("TARICHA_TEST_DIR").unwrap());
    let c = Connections::new(handle.clone(), None);
    let state = |id: &str| c.views().into_iter().find(|v| v.connection.id == id).unwrap().now;
    // Saves the script and waits until the app ran it.
    let run = |id: String, path: PathBuf, code: String| { let (c, state) = (&c, &state); async move {
        let before = state(&id).count;
        std::fs::write(&path, code).unwrap();
        if state(&id).state == "off" { c.start(&id).unwrap(); }
        for _ in 0..600 {
            let now = state(&id);
            assert_ne!(now.state, "error", "{now:?}");
            if now.count > before && now.state == "live" { return now.output; }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        panic!("didn't run: {:?}", state(&id));
    } };
    let (part, look, change) = (d.join("part.py"), d.join("look.py"), d.join("change.py"));
    for f in [&part, &look, &change] { std::fs::write(f, "x = 1\n").unwrap(); }
    let save = |to: &str, f: &Path| c.save(vec![conn("vscode", to, f.to_str().unwrap())]).unwrap().remove(0).id;
    let (part_id, look_id, change_id) = (save("freecad", &part), save("freecad", &look), save("blender", &change));
    // A plate with a hole in its middle; its height is the sum of two numbers.
    run(part_id, part, "import FreeCAD\nd = FreeCAD.ActiveDocument or FreeCAD.newDocument('Test')\nv = d.addObject('App::VarSet', 'Sizes')\nfor n, x in (('plate_width', 60), ('hole_radius', 5), ('foot', 10), ('rise', 15)):\n    v.addProperty('App::PropertyLength', n)\n    setattr(v, n, x)\nb = d.addObject('Part::Box', 'Block')\nb.Width = 40\nb.setExpression('Length', 'Sizes.plate_width')\nb.setExpression('Height', 'Sizes.foot + Sizes.rise')\nh = d.addObject('Part::Cylinder', 'Drill')\nh.setExpression('Radius', 'Sizes.hole_radius')\nh.Height = 200\nh.setExpression('Placement.Base.x', 'Sizes.plate_width / 2')\nh.Placement.Base.y = 20\np = d.addObject('Part::Cut', 'Plate')\np.Base, p.Tool = b, h\nb.Visibility = h.Visibility = False\nd.recompute()\n".into()).await;
    let mut parts = conn("freecad", "blender", "");
    parts.all = true;
    let id = c.save(vec![parts]).unwrap().remove(0).id;
    c.start(&id).unwrap();
    let sizes = || async {
        let seen = handle.call("blender", "model_see", json!({}), Duration::from_secs(20)).await.unwrap();
        seen["parts"].as_array().unwrap().iter().find(|p| p["name"] == "Plate").map(|p| p["size"].as_array().unwrap().iter().map(|n| n.as_f64().unwrap()).collect::<Vec<_>>())
    };
    let is = |want: [f64; 3]| { let sizes = &sizes; async move {
        let begun = Instant::now();
        while !sizes().await.is_some_and(|s| s.iter().zip(want).all(|(a, b)| (a - b).abs() < 1e-5)) {
            assert!(begun.elapsed() < Duration::from_secs(20), "Blender shows {:?}, not {want:?}", sizes().await);
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        begun.elapsed()
    } };
    is([0.06, 0.04, 0.025]).await;
    // What looking must not change. The script itself changes nothing either.
    let trace = |n: u32| { let (run, look_id, look) = (&run, look_id.clone(), look.clone()); async move {
        run(look_id, look, format!("import FreeCAD, FreeCADGui\nd = FreeCAD.ActiveDocument\nprint({n} and [d.Name, d.UndoNames, d.RedoNames, d.isTouched(), FreeCADGui.ActiveDocument.Modified, [str(getattr(d.Sizes, p)) for p in d.Sizes.PropertiesList], d.Plate.Shape.hashCode(), sorted(FreeCAD.listDocuments()), [o.Name for o in FreeCADGui.Selection.getSelection()]])\n")).await
    } };
    run(look_id.clone(), look.clone(), "import FreeCADGui\nFreeCADGui.ActiveDocument.Modified = False\n".into()).await;
    let begin = "import bpy, math\no = next(o for o in bpy.data.objects if o.name == 'Plate' and o.get('taricha_from'))\n";
    let edit_mode = "bpy.context.view_layer.objects.active = o\nbpy.ops.object.mode_set(mode='EDIT')\nimport bmesh\nm = bmesh.from_edit_mesh(o.data)\nfor v in m.verts:\n    x, y, z = v.co\n";
    type Edit<'a> = (&'a str, String, &'a [(&'a str, f64)], [f64; 3]);
    let edits: [Edit; 6] = [
        ("wider in Edit Mode", format!("{edit_mode}    v.co.x += 0.01 if x > 0.059 else 0.005 if 0.001 < x else 0\nbmesh.update_edit_mesh(o.data)\n"), &[("plate_width", 70.0)], [0.07, 0.04, 0.025]),
        ("a wider hole", "for v in o.data.vertices:\n    x, y, z = v.co\n    if math.hypot(x - 0.035, y - 0.02) < 0.006:\n        v.co = (0.035 + (x - 0.035) * 1.6, 0.02 + (y - 0.02) * 1.6, z)\n".into(), &[("hole_radius", 8.0)], [0.07, 0.04, 0.025]),
        ("scaled in height, moved and turned", "o.scale.z = 1.2\no.location = (0.1, 0, 0)\no.rotation_euler.z = 1\n".into(), &[("foot", 15.0), ("rise", 20.0)], [0.07, 0.04, 0.03]),
        ("scaled in depth, which has no name", "o.scale.y = 1.5\n".into(), &[], [0.0; 3]),
        ("a corner pulled", "o.scale.y = 1\no.data.vertices[0].co.x -= 0.01\n".into(), &[], [0.0; 3]),
        ("narrower", "o.data.vertices[0].co.x += 0.01\nfor v in o.data.vertices:\n    x = v.co.x\n    v.co.x -= 0.02 if x > 0.069 else 0.01 if 0.001 < x else 0\n".into(), &[("plate_width", 50.0)], [0.05, 0.04, 0.03]),
    ];
    for (n, (what, code, want, then)) in (1u32..).zip(edits) {
        run(change_id.clone(), change.clone(), format!("{begin}{code}")).await;
        let before = trace(2 * n).await;
        let begun = Instant::now();
        let found = c.size_find(&id).await.unwrap_or_else(|e| panic!("{what}: {e}"));
        let took = begun.elapsed();
        assert_eq!(found.fits.iter().map(|f| (f.name.as_str(), f.value)).collect::<Vec<_>>(), want, "{what}");
        assert_eq!(trace(2 * n + 1).await, before, "{what}: looking left something behind");
        let Some(first) = found.fits.first() else {
            println!("{what}: nothing fits, after {took:?}");
            continue;
        };
        // The user reads the question. Meanwhile the parts are asked for as often as before.
        tokio::time::sleep(Duration::from_secs(1)).await;
        let (begun, sent) = (Instant::now(), state(&id).count);
        c.size_set(&id, &found.part, first).await.unwrap();
        while state(&id).count == sent {
            assert!(begun.elapsed() < Duration::from_secs(20), "{what}: the exact shape never came");
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        is(then).await;
        println!("{what}: {:?} after {took:?}, and the exact shape {:?} after the yes", found.fits, begun.elapsed());
        run(look_id.clone(), look.clone(), format!("import FreeCADGui\nx = {n}\nFreeCADGui.ActiveDocument.Modified = False\n")).await;
    }
    c.stop_all();
}

/// Start and Stop in quick succession, 50 times. Each Start puts one row in
/// `running` and each Stop has to take it out again, so neither the map nor
/// the count of programs may grow with the clicks. A file that is gone in the
/// middle must not change that.
#[tokio::test]
async fn fifty_starts_and_stops_leave_nothing_behind() {
    if links::find_program(&["python3"]).is_none() {
        return;
    }
    let d = dir("churn");
    let script = d.join("a.py");
    std::fs::write(&script, "x = 1\n").unwrap();
    let c = Connections::new(bridge_hub::BridgeHub::new("127.0.0.1:0").handle(), None);
    let id = c.save(vec![conn("vscode", "python", script.to_str().unwrap())]).unwrap().remove(0).id;
    for round in 0..50 {
        c.start(&id).unwrap();
        assert_eq!(lock(&c.running).len(), 1, "round {round}: Start didn't leave exactly one row");
        c.stop(&id);
        assert!(lock(&c.running).is_empty(), "round {round}: Stop left a row behind");
    }
    // The file is gone: Start says so and leaves nothing behind either.
    std::fs::remove_file(&script).unwrap();
    let why = c.start(&id).unwrap_err().to_string();
    assert!(why.ends_with("isn't there"), "{why}");
    assert!(lock(&c.running).is_empty(), "a Start that was refused left a row behind");
    // The file comes back: a connection that is started again still works.
    std::fs::write(&script, "x = 2\n").unwrap();
    c.start(&id).unwrap();
    c.stop_all();
    assert!(lock(&c.running).is_empty(), "Stop all left a row behind");
    // Programs of the stopped rounds end by themselves; nothing may stay.
    for _ in 0..100 {
        if !c.busy() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert!(!c.busy(), "a program of a stopped connection is still running");
}
