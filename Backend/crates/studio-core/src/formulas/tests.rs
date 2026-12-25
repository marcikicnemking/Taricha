use super::*;

#[test]
fn every_app_gets_something() {
    let uses = uses();
    assert_eq!(uses.len(), crate::KNOWN_TOOLS.len());
    for u in &uses {
        let (lang, ending, _) = formula::target(u.id);
        let text = formula::write("a = 2 m\nb = a * cos(60 deg)\n", 0.0, lang).unwrap();
        assert!(text.contains('b') && !ending.is_empty(), "{}", u.id);
        // Something to test in has a run that takes the file.
        if let Some(run) = u.test {
            assert!(files::runs_for(Path::new(&format!("/x/formulas.{ending}"))).any(|(id, _)| files::run_tool(id) == run), "{}", u.id);
        }
    }
    for (t, _) in LIVE {
        assert!(uses.iter().any(|u| u.id == *t && u.live));
    }
}

#[test]
fn every_pack_works_out() {
    let all = packs::all(Path::new("no/such/dir")).unwrap();
    let result = |id: &str, name: &str| {
        let pack = all.iter().find(|p| p.id == id).unwrap();
        formula::work(&packs::lines(pack, &HashMap::new()), 1.0).into_iter().find(|r| r.name == name).unwrap().value
    };
    for pack in &all {
        let text = packs::lines(pack, &HashMap::new());
        let rows = formula::work(&text, 1.0);
        assert!(rows.len() > 3 && rows.iter().all(|r| r.error.is_none()), "{}: {rows:?}", pack.id);
        assert!(!pack.about.is_empty() && !pack.guide.is_empty(), "{}", pack.id);
        // Every app can take it too.
        for u in uses() {
            formula::write(&text, 0.0, formula::target(u.id).0).unwrap_or_else(|e| panic!("{} for {}: {e}", pack.id, u.id));
        }
    }
    // Worked out by hand.
    for (id, name, value) in [
        ("structural", "beam_moment", 22.5), ("structural", "beam_stress", 33.75), ("structural", "beam_weight", 942.0),
        ("electrical", "load_current", 1000.0 / 230.0), ("electrical", "voltage_drop", 1000.0 / 230.0 * 0.2752),
        ("energy", "energy_a_day", 6.4), ("fashion-textile", "fabric_length", 16.0 / 1.2), ("video", "gigabytes", 0.9),
        ("sound", "megabytes", 51.84), ("print", "pixels_wide", 2552.0), ("software", "downtime_a_month", 43.2),
        ("mechanical", "shaft_power", 15.707963), ("game-design", "game_gravity", 25.0), ("ui-ux", "column_width", 38.0),
    ] {
        let got = result(id, name);
        assert!((got - value).abs() < value * 1e-6, "{id} {name}: {got}, not {value}");
    }
}

/// With the programs of this computer: `cargo test -p studio-core -- --ignored real_programs`.
#[test]
#[ignore]
fn real_programs_calculate_and_convert() {
    let sheet = "arm = 500 mm\nangle = 60 deg\nreach = arm * cos(angle) in mm\nweight = 2 L * steel.density\n";
    let stop = AtomicBool::new(false);
    let got = test("python", sheet, 0.0, &stop).unwrap();
    assert!(got.len() == 4 && got.iter().all(|r| r.same), "{got:?}");

    // Signs, powers, both logarithms, and angles that come out of a formula.
    let hard = "a = 400 mm\nb = -a ^ 2 / 3 in mm^2\nc = atan2(a, 2 * a) in deg\nd = log(20) + log10(20) + exp(-1.5)\ne1 = max(sqrt(a * a), 0.1 m) in mm\nf1 = abs(sin(-30 deg)) + tan(c)\nif_ = floor(2.7) - ceil(2.2)\n";
    for (tool, programs) in [("openscad", &["openscad"][..]), ("octave", &["octave-cli", "octave"]), ("scilab", &["scilab-cli", "scilab"]), ("openmodelica", &["omc"]), ("opensees", &["OpenSees"]), ("lammps", &["lmp"])] {
        if files::locate(tool, programs).is_none() {
            println!("{tool}: not on this computer");
            continue;
        }
        for (sheet, lines) in [(sheet, 4), (hard, 7)] {
            let got = test(tool, sheet, 0.0, &stop).unwrap();
            assert!(got.len() == lines && got.iter().all(|r| r.same), "{tool}: {got:?}");
        }
        println!("{tool}: agrees");
    }

    // A folder both this system and Windows see, or the temporary one.
    let d = std::env::var("TARICHA_TEST_DIR").map(PathBuf::from).unwrap_or_else(|_| std::env::temp_dir()).join("convert");
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    let stl = d.join("part.stl");
    std::fs::write(&stl, "solid a\nfacet normal 0 0 1\nouter loop\nvertex 0 0 0\nvertex 50 0 0\nvertex 0 20 10\nendloop\nendfacet\nendsolid a\n").unwrap();
    let (id, _) = files::runs_for(&stl).find(|(id, ext)| files::run_tool(*id) == "blender" && *ext == Some("glb")).unwrap();
    let r = files::run(id, &stl, &stop).unwrap();
    assert!(r.ok && d.join("part.glb").exists(), "{r:?}");
}

#[test]
fn replaces_only_its_own_file() {
    let d = std::env::temp_dir().join(format!("taricha-formulas-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    let at = d.to_str().unwrap();
    let a = write("octave", "a = 1", 0.0, at).unwrap();
    assert_eq!((write("octave", "a = 2", 0.0, at).unwrap(), std::fs::read_to_string(&a).unwrap().contains("a = 2.0;")), (a.clone(), true));
    std::fs::write(&a, "mine now, and longer than before, by the user").unwrap();
    assert_ne!(write("octave", "a = 3", 0.0, at).unwrap(), a);
    assert!(std::fs::read_to_string(&a).unwrap().starts_with("mine"));
}

const KEY: &str = "0123456789abcdef0123456789abcdef";

/// An add-on that keeps the numbers it gets, as QGIS does.
async fn stand_in(address: &str, tool: &str) -> std::sync::Arc<Mutex<serde_json::Map<String, Value>>> {
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt};
    let (r, mut w) = tokio::net::TcpStream::connect(address).await.unwrap().into_split();
    let mut lines = tokio::io::BufReader::new(r).lines();
    w.write_all(format!("{}\n", json!({ "tool": tool, "tool_version": "1", "bridge_version": "1", "session_token": null, "listen": true })).as_bytes()).await.unwrap();
    lines.next_line().await.unwrap();
    let kept = std::sync::Arc::new(Mutex::new(serde_json::Map::new()));
    let numbers = kept.clone();
    tokio::spawn(async move {
        while let Ok(Some(line)) = lines.next_line().await {
            let got: Value = serde_json::from_str(&line).unwrap();
            let result = if got["command"] == "model_formulas_in" {
                *numbers.lock().unwrap() = got["payload"]["rows"].as_array().unwrap().iter().map(|r| (r["alias"].as_str().unwrap().to_string(), r["value"].clone())).collect();
                json!({})
            } else {
                json!({ "values": *numbers.lock().unwrap() })
            };
            w.write_all(format!("{}\n", json!({ "id": got["id"], "ok": true, "result": result, "error": null })).as_bytes()).await.unwrap();
        }
    });
    kept
}

/// What the Formulas tab does with two apps on one sheet, both ways.
#[tokio::test(flavor = "multi_thread")]
async fn two_apps_follow_one_sheet() {
    let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let address = format!("127.0.0.1:{port}");
    let hub = bridge_hub::BridgeHub::new(&address);
    let handle = hub.handle();
    tokio::spawn(hub.run());
    while !handle.status().running {
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    let apps = [("blender", stand_in(&address, "blender").await), ("freecad", stand_in(&address, "freecad").await)];
    let mut sheet = "arm = 500 mm\nreach = arm * 2 in mm\n".to_string();
    for (app, _) in &apps {
        send(&handle, app, &sheet, 0.0).await.unwrap();
    }
    for (from, to, metres, line) in [(0, 1, 0.75, "arm = 750 mm\n"), (1, 0, 0.2, "arm = 200 mm\n")] {
        apps[from].1.lock().unwrap().insert("arm".into(), json!(metres));
        sheet = read(&handle, apps[from].0, &sheet, 0.0).await.unwrap().text.unwrap();
        assert!(sheet.starts_with(line), "{sheet}");
        send(&handle, apps[to].0, &sheet, 0.0).await.unwrap();
        let there = read(&handle, apps[to].0, &sheet, 0.0).await.unwrap();
        // Nothing to send back: the two don't go on changing each other.
        assert!(there.text.is_none() && there.tested.iter().all(|r| r.same), "{there:?}");
        assert_eq!(apps[to].1.lock().unwrap()["reach"].as_f64(), Some(metres * 2.0));
    }
}

/// Run a script inside the linked Blender and give what it printed.
async fn inside(hub: &HubHandle, script: &str) -> String {
    let key = uuid::Uuid::new_v4().to_string();
    let source = format!("import bpy\no = next((o for o in bpy.data.objects if o.get('taricha_formulas')), None)\n{script}\n");
    let got = hub.call("blender", "code_run", json!({ "key": key, "path": "/taricha-test/a.py", "windows_path": "C:\\taricha-test\\a.py", "source": source }), CALL_LIMIT).await.unwrap();
    assert!(got["error"].is_null(), "{got}");
    got["out"].as_str().unwrap_or_default().trim().to_string()
}

/// With a real Blender whose add-on links to TARICHA_TEST_PORT.
#[tokio::test(flavor = "multi_thread")]
#[ignore]
async fn real_blender_takes_formulas_both_ways() {
    let hub = bridge_hub::BridgeHub::new(&format!("127.0.0.1:{}", std::env::var("TARICHA_TEST_PORT").unwrap()));
    let handle = hub.handle();
    handle.set_key(KEY.into());
    tokio::spawn(hub.run());
    let begin = std::time::Instant::now();
    while handle.live("blender").is_none() {
        assert!(begin.elapsed() < Duration::from_secs(60), "Blender never linked");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let hub = &handle;
    let look = |what: &'static str, sheet: String| async move {
        let r = read(hub, "blender", &sheet, 0.0).await.unwrap();
        println!("{what}: t = {}, {}", r.t, r.tested.iter().map(|v| format!("{} = {:?}", v.name, v.there.unwrap_or(f64::NAN))).collect::<Vec<_>>().join(", "));
        assert!(r.tested.len() == 5 && r.tested.iter().all(|v| v.same), "{what}: {r:?}");
        r
    };
    let sheet = "arm = 500 mm\nangle = 60 deg\nreach = arm * cos(angle) in mm\nmass = 2 L * oak.density in kg\nswing = angle * sin(t * 2)\n".to_string();
    send(hub, "blender", &sheet, 0.0).await.unwrap();
    assert!(look("sent", sheet.clone()).await.text.is_none());

    // As a script does, which doesn't make Blender work it out again.
    inside(hub, "o['arm'] = 0.75\no['angle'] = 0.5235987755982988").await;
    let sheet = look("changed in Blender", sheet).await.text.unwrap();
    assert!(sheet.starts_with("arm = 750 mm\nangle = 30 deg\nreach = arm * cos(angle) in mm\n"), "{sheet}");

    // The user's own: a number, a driver that uses it, the time and the place of a part.
    inside(hub, "s = bpy.context.scene\ns['width'] = 2.0\nc = bpy.data.objects.new('Shelf', None)\ns.collection.objects.link(c)\np = bpy.data.objects.new('Post', None)\ns.collection.objects.link(p)\np.location.z = 0.25\ndef put(path, at, text, **names):\n    d = (c.driver_add(path, at) if at >= 0 else c.driver_add(path)).driver\n    for n, (kind, i, p) in names.items():\n        v = d.variables.new()\n        v.name = n\n        v.targets[0].id_type = kind\n        v.targets[0].id, v.targets[0].data_path = i, p\n    d.expression = text\nc['half'] = 0.0\nput('[\"half\"]', -1, 'w / 2 + z', w=('SCENE', s, '[\"width\"]'), z=('OBJECT', p, 'location[2]'))\nput('location', 0, 'h * 3 + frame', h=('OBJECT', c, '[\"half\"]'))\nput('location', 1, 'h if h > 1 else 0', h=('OBJECT', c, '[\"half\"]'))\nc.update_tag()").await;
    let own = own_of(hub, "blender").await.unwrap();
    println!("own: {own:?}");
    for line in ["width = 2\n", "half = width / 2 + Post_location_z\n", "Post_location_z = 0.25\n", "Shelf_location_x = half * 3 + (t * 24.0 / 1 s)\n", "Shelf_location_y = 1.25\n"] {
        assert!(own.text.contains(line), "{line} in {}", own.text);
    }
    assert!(own.plain == 1 && !own.text.contains("arm"));
    inside(hub, "s = bpy.context.scene\ns['width'] = 3.0").await;
    assert!(own_of(hub, "blender").await.unwrap().text.contains("half = width / 2 + Post_location_z\n"));
    give_back(hub, "blender", "width = 5\nhalf = 7\n", &["width".into(), "half".into()]).await.unwrap();
    let begin = std::time::Instant::now();
    let own = own_of(hub, "blender").await.unwrap();
    println!("read in {:?}", begin.elapsed());
    assert!(own.text.contains("width = 5\n") && own.text.contains("half = width / 2 + Post_location_z\n"), "{own:?}");

    // Taricha's turn: a number, and another formula.
    let sheet = sheet.replace("arm = 750 mm", "arm = 20 cm").replace("arm * cos(angle)", "arm * 3");
    send(hub, "blender", &sheet, 0.0).await.unwrap();
    let r = look("changed in Taricha", sheet.clone()).await;
    assert!(r.text.is_none() && r.tested.iter().any(|v| v.name == "reach" && (v.there.unwrap() - 0.6).abs() < 1e-6));

    // How long a change takes, there and back again.
    let (begin, mut longest) = (std::time::Instant::now(), Duration::ZERO);
    for n in 0..20 {
        let one = std::time::Instant::now();
        send(hub, "blender", &sheet.replace("20 cm", &format!("{} cm", 21 + n)), 0.0).await.unwrap();
        read(hub, "blender", &sheet, 0.0).await.unwrap();
        longest = longest.max(one.elapsed());
    }
    println!("sent and read back in {:?} on average, {longest:?} at most", begin.elapsed() / 20);
    send(hub, "blender", &sheet, 0.0).await.unwrap();

    inside(hub, "bpy.context.scene.frame_set(48)").await;
    let r = look("frame 48", sheet.clone()).await;
    assert!(r.text.is_none() && r.t == 2.0);

    // Out of the way, not gone.
    inside(hub, "o.hide_set(True)\no['arm'] = 0.3\no.update_tag()").await;
    let sheet = look("hidden with the eye", sheet).await.text.unwrap();
    assert!(sheet.starts_with("arm = 30 cm\n"), "{sheet}");

    // Deleted with X, and taken out of the scene.
    for delete in ["o.hide_set(False)\nbpy.ops.object.select_all(action='DESELECT')\no.select_set(True)\nbpy.ops.object.delete()", "for c in list(o.users_collection):\n    c.objects.unlink(o)"] {
        inside(hub, delete).await;
        let gone = read(hub, "blender", &sheet, 0.0).await.unwrap_err().to_string();
        assert!(gone.contains("aren't in Blender any more"), "{gone}");
        send(hub, "blender", &sheet, 0.0).await.unwrap();
        look("sent again", sheet.clone()).await;
        assert_eq!(inside(hub, "print(o.name in bpy.context.scene.objects)").await, "True");
    }

    // Parts. Reading them changes nothing in Blender.
    let state = "for o in sorted(bpy.data.objects, key=lambda o: o.name):\n    print(o.name, sorted(o.keys()), [round(n, 6) for r in o.matrix_world for n in r], o.select_get(), o.mode, len(o.data.vertices) if o.type == 'MESH' else '')\nprint(len(bpy.data.meshes), len(bpy.data.collections), bpy.context.scene.frame_current, bpy.context.view_layer.objects.active)";
    let out = |all: bool, names: Value| async move { hub.call("blender", "model_out", json!({ "key": "out", "all": all, "names": names }), CALL_LIMIT).await };
    let sent = |v: &Value| v["objects"].as_array().unwrap().iter().map(|o| o["name"].as_str().unwrap().to_string()).collect::<Vec<_>>();
    let before = inside(hub, state).await;
    assert!(sent(&out(true, Value::Null).await.unwrap()).contains(&"Cube".to_string()));
    assert_eq!(before, inside(hub, state).await);

    // One that came from the other app isn't sent back, Blender's own still are.
    let pack = |bytes: Vec<u8>| base64::Engine::encode(&base64::engine::general_purpose::STANDARD, bytes);
    let corners: Vec<u8> = [0f32, 0., 0., 1000., 0., 0., 0., 1000., 0.].iter().flat_map(|n| n.to_le_bytes()).collect();
    let corner_ids: Vec<u8> = [0i32, 1, 2].iter().flat_map(|n| n.to_le_bytes()).collect();
    let part = json!({ "key": "in", "from": "FreeCAD", "scale": 0.001, "objects": [{ "name": "Bracket", "vertices": pack(corners), "triangles": pack(corner_ids) }] });
    for _ in 0..2 {
        hub.call("blender", "model_in", part.clone(), CALL_LIMIT).await.unwrap();
    }
    assert_eq!(inside(hub, "print([(o.name, round(o.data.vertices[1].co.x, 6)) for o in bpy.data.objects if 'taricha_from' in o])").await, "[('Bracket', 1.0)]");
    let names = sent(&out(true, Value::Null).await.unwrap());
    println!("all parts sent: {names:?}");
    assert!(names.contains(&"Cube".to_string()) && !names.contains(&"Bracket".to_string()));
    inside(hub, "bpy.ops.object.select_all(action='SELECT')").await;
    let names = sent(&out(false, Value::Null).await.unwrap());
    println!("selected parts sent: {names:?}");
    assert_eq!(names, ["Cube"]);
    assert!(out(false, json!(["Bracket"])).await.is_err());
}
