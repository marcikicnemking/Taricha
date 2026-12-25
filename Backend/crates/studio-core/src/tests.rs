use super::*;

/// Connect refuses a live tool until its add-on links; once linked,
/// its picture is asked for through the hub.
#[tokio::test]
async fn live_tool_goes_through_the_hub() {
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt};
    let hub = bridge_hub::BridgeHub::new("127.0.0.1:0");
    let core = std::sync::Arc::new(Core::with_hub(hub.handle()));
    let key = "0123456789abcdef0123456789abcdef";
    hub.handle().set_key(key.into());
    let c2 = core.clone();
    hub.handle().on_event(move |e| {
        let c = c2.clone();
        tokio::spawn(async move { c.on_hub_event(&e).await; });
    });
    tokio::spawn(hub.run());
    for _ in 0..250 {
        if core.hub_status().running { break; }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    assert!(core.hub_status().running, "hub did not start: {:?}", core.hub_status().error);
    let port: u16 = core.hub_status().addr.rsplit(':').next().unwrap().parse().unwrap();

    // Not open yet: connecting is allowed, and says what to do next.
    core.connect_tool("blender".into()).await.unwrap();
    let tools = core.get_tools().await;
    let blender = tools.iter().find(|t| t.id == "blender").unwrap();
    assert!(blender.connected && !blender.live);
    assert_eq!(blender.detail.as_deref(), Some("Click Open to start Blender"));
    core.disconnect_tool("blender".into()).await.unwrap();
    assert!(core.connect_tool("solidworks".into()).await.is_ok());

    // A fake Blender add-on.
    let stream = tokio::net::TcpStream::connect(("127.0.0.1", port)).await.unwrap();
    let (r, mut w) = tokio::io::split(stream);
    let mut lines = tokio::io::BufReader::new(r).lines();
    w.write_all(b"{\"tool\":\"blender\",\"tool_version\":\"5.3\",\"bridge_version\":\"1\",\"session_token\":null,\"listen\":true}\n").await.unwrap();
    let hello: serde_json::Value = serde_json::from_str(&lines.next_line().await.unwrap().unwrap()).unwrap();
    let proof = bridge_hub::proof_of(key, &format!("addon:blender:{}", hello["result"]["challenge"].as_str().unwrap()));
    w.write_all(format!("{}\n", serde_json::json!({ "id": "proof", "ok": true, "result": { "proof": proof }, "error": null })).as_bytes()).await.unwrap();
    let file = std::env::temp_dir().join(format!("taricha-open-{}.blend", std::process::id()));
    std::fs::write(&file, "").unwrap();
    let open = std::sync::Arc::new(std::sync::Mutex::new(file.display().to_string()));
    let o2 = open.clone();
    tokio::spawn(async move {
        while let Ok(Some(line)) = lines.next_line().await {
            let req: serde_json::Value = serde_json::from_str(&line).unwrap();
            let resp = serde_json::json!({ "id": req["id"], "ok": true, "result": { "command": req["command"], "file": *o2.lock().unwrap() }, "error": null });
            w.write_all((resp.to_string() + "\n").as_bytes()).await.unwrap();
        }
    });
    for _ in 0..250 {
        if core.get_tools().await.iter().any(|t| t.id == "blender" && t.live && t.version.is_some()) { break; }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }

    let tools = core.get_tools().await;
    let blender = tools.iter().find(|t| t.id == "blender").unwrap();
    assert!(blender.live && !blender.connected, "only the user's click connects a tool");
    assert_eq!(blender.version.as_deref(), Some("5.3"));
    core.connect_tool("blender".into()).await.unwrap();
    // Pictures only once the user took it out of Outside.
    assert!(core.view_tool("blender".into()).await.is_err());
    assert!(core.shot_tool("blender".into(), 1, true, false).await.is_err());
    core.set_display_mode("blender".into(), DisplayMode::Inside).await.unwrap();
    assert_eq!(core.view_tool("blender".into()).await.unwrap()["command"], "get_view");
    // The file open there; one on another computer isn't even looked at.
    let own = file.display().to_string();
    assert_eq!(core.open_file_of("blender".into()).await, Some(own.clone()));
    *open.lock().unwrap() = format!("/{own}"); // "//server/..." for Windows, the same file here
    assert_eq!(core.open_file_of("blender".into()).await, None);
    std::fs::remove_file(file).unwrap();
}

#[tokio::test]
async fn settings_keep_key_with_or_without_keychain() {
    // Works whether or not the OS keychain is available (CI and WSL have none).
    let core = Core::new();
    let provider = format!("taricha-test-{}", std::process::id());
    let settings = |key: &str| Settings {
        provider: provider.clone(),
        model: "llama3".into(),
        base_url: Some("http://localhost:11434/v1/".into()),
        api_key: key.into(),
    };

    let store = core.set_settings(settings("sk-test-123")).await.unwrap();
    assert_ne!(store, KeyStore::None);
    assert_eq!(core.key_status(&provider).await, store);
    // The key isn't kept in Settings, and the address is normalised.
    let (_, saved) = core.chosen.lock().await.clone().unwrap();
    assert!(saved.api_key.is_empty());
    assert_eq!(saved.base_url.as_deref(), Some("http://localhost:11434/v1"));

    // An empty key reuses the saved one.
    assert_eq!(core.set_settings(settings("")).await.unwrap(), store);
    assert_eq!(core.stored_key(&provider).await, Some(("sk-test-123".into(), store)));

    core.forget_key(&provider).await.unwrap();
    assert_eq!(core.key_status(&provider).await, KeyStore::None);
    assert!(core.chosen.lock().await.is_none());
}

#[test]
fn reads_default_gateway_from_route_table() {
    let table = "Iface\tDestination\tGateway \tFlags\n\
                 eth0\t0010A8C0\t00000000\t0001\n\
                 eth0\t00000000\t01101AAC\t0003\n";
    assert_eq!(default_gateway(table).as_deref(), Some("172.26.16.1"));
    assert_eq!(default_gateway("Iface\tDestination\tGateway\n"), None);
}

#[tokio::test]
async fn settings_need_address_and_model() {
    let core = Core::new();
    let mut s = Settings { provider: "custom".into(), model: "m".into(), base_url: Some("  ".into()), api_key: String::new() };
    assert!(core.set_settings(s.clone()).await.is_err());
    s.base_url = Some("http://localhost:1234/v1".into());
    s.model = " ".into();
    assert!(core.set_settings(s.clone()).await.is_err());
    s.model = "qwen".into();
    assert_eq!(core.set_settings(s).await.unwrap(), KeyStore::None);
}

/// A minimal one-page PDF that draws `text` in Helvetica, with a correct xref table.
fn tiny_pdf(text: &str) -> Vec<u8> {
    let stream = format!("BT /F1 12 Tf 72 720 Td ({text}) Tj ET");
    let objects = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_string(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >>".to_string(),
        format!("<< /Length {} >>\nstream\n{stream}\nendstream", stream.len()),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_string(),
    ];
    let mut out = b"%PDF-1.4\n".to_vec();
    let mut offsets = Vec::new();
    for (i, body) in objects.iter().enumerate() {
        offsets.push(out.len());
        out.extend(format!("{} 0 obj\n{body}\nendobj\n", i + 1).as_bytes());
    }
    let xref = out.len();
    out.extend(format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).as_bytes());
    for o in offsets {
        out.extend(format!("{o:010} 00000 n \n").as_bytes());
    }
    out.extend(format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n", objects.len() + 1).as_bytes());
    out
}

#[test]
fn pdf_text_reads_a_real_pdf() {
    use base64::Engine;
    let b64 = base64::engine::general_purpose::STANDARD.encode(tiny_pdf("Bracket wall 2 mm"));
    assert_eq!(pdf_text(&b64).unwrap(), "Bracket wall 2 mm");
}

#[test]
fn pdf_text_rejects_bad_input_cleanly() {
    use base64::Engine;
    assert!(pdf_text("not base64!!").unwrap_err().to_string().contains("base64"));
    let junk = base64::engine::general_purpose::STANDARD.encode(b"%PDF-1.4 this is not really a pdf");
    assert!(pdf_text(&junk).is_err());
}

#[test]
fn writes_of_one_file_at_once_leave_a_whole_one() {
    let path = std::env::temp_dir().join(format!("taricha-write-{}.json", std::process::id()));
    let texts: Vec<Vec<u8>> = (0..40u32).map(|i| vec![b'a' + (i % 26) as u8; 1000 + i as usize * 5000]).collect();
    for r in par_map(texts.clone(), |t| write_private(&path, &t)) {
        r.unwrap();
    }
    assert!(texts.contains(&std::fs::read(&path).unwrap()));
    std::fs::remove_file(&path).unwrap();
}

#[test]
fn list_dir_puts_folders_first_and_skips_hidden() {
    let dir = std::env::temp_dir().join(format!("taricha-list-dir-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("models")).unwrap();
    std::fs::write(dir.join("a.step"), b"12345").unwrap();
    std::fs::write(dir.join(".secret"), b"x").unwrap();

    let entries = list_dir(dir.to_str().unwrap()).unwrap();
    let names: Vec<_> = entries.iter().map(|e| e.name.as_str()).collect();
    assert_eq!(names, ["models", "a.step"]);
    assert!(entries[0].is_dir);
    assert_eq!(entries[1].size, 5);

    assert!(list_dir(dir.join("missing").to_str().unwrap()).is_err());
    std::fs::remove_dir_all(&dir).unwrap();
}

#[tokio::test]
async fn every_bridge_adapter_is_registered() {
    let core = Core::new();
    let tools = core.get_tools().await;
    assert_eq!(tools.len(), 74);
    assert!(tools.iter().any(|t| t.id == "figma") && tools.iter().any(|t| t.id == "figma-file"));
}
