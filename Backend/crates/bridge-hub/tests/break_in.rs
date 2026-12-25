//! Another program on this computer tries to get in through the hub's port.
use bridge_hub::{proof_of, BridgeHub, HubHandle};
use serde_json::{json, Value};
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader, Lines};
use tokio::net::tcp::{OwnedReadHalf, OwnedWriteHalf};
use tokio::net::TcpStream;

const KEY: &str = "0123456789abcdef0123456789abcdef";
const SOON: Duration = Duration::from_secs(3);

async fn hub() -> (HubHandle, u16) {
    let hub = BridgeHub::new("127.0.0.1:0");
    let handle = hub.handle();
    handle.set_key(KEY.into());
    tokio::spawn(hub.run());
    while !handle.status().running {
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    let port = handle.status().addr.rsplit(':').next().unwrap().parse().unwrap();
    (handle, port)
}

async fn link(port: u16, version: &str, nonce: &str) -> (Lines<BufReader<OwnedReadHalf>>, OwnedWriteHalf, Value) {
    let (r, mut w) = TcpStream::connect(("127.0.0.1", port)).await.unwrap().into_split();
    let mut lines = BufReader::new(r).lines();
    let hello = json!({ "tool": "blender", "tool_version": version, "bridge_version": "1", "session_token": null, "listen": true, "nonce": nonce });
    w.write_all(format!("{hello}\n").as_bytes()).await.unwrap();
    let answer = serde_json::from_str(&lines.next_line().await.unwrap().unwrap()).unwrap();
    (lines, w, answer)
}

/// What Taricha's own add-on does: answer the hub's question, then requests.
async fn real_app(port: u16) {
    let (mut lines, mut w, hello) = link(port, "real", "00112233445566778899aabbccddeeff").await;
    let proof = proof_of(KEY, &format!("addon:blender:{}", hello["result"]["challenge"].as_str().unwrap()));
    w.write_all(format!("{}\n", json!({ "id": "proof", "ok": true, "result": { "proof": proof }, "error": null })).as_bytes()).await.unwrap();
    // The hub looks at the proof before it counts the app as open.
    tokio::time::sleep(Duration::from_millis(100)).await;
    tokio::spawn(async move {
        while let Ok(Some(line)) = lines.next_line().await {
            let got: Value = serde_json::from_str(&line).unwrap();
            w.write_all(format!("{}\n", json!({ "id": got["id"], "ok": true, "result": "real", "error": null })).as_bytes()).await.unwrap();
        }
    });
}

/// A program that says it is Blender gets none of the user's work, and the
/// real Blender takes the link over although it came later.
#[tokio::test]
async fn a_fake_app_gets_no_code() {
    let (handle, port) = hub().await;
    let (mut lines, _w, _) = link(port, "fake", "00112233445566778899aabbccddeeff").await;
    assert!(handle.live("blender").is_none(), "it counts as Blender");
    // Not even a question: Taricha would believe the answer.
    for command in ["code_run", "model_in", "file_open", "get_state", "get_view"] {
        let call = handle.call("blender", command, json!({ "source": "secret" }), Duration::from_millis(300));
        let (seen, answer) = tokio::join!(tokio::time::timeout(Duration::from_millis(300), lines.next_line()), call);
        assert!(seen.is_err(), "the fake app got {command}: {seen:?}");
        assert!(answer.is_err());
    }
    real_app(port).await;
    let answer = handle.call("blender", "code_run", json!({}), SOON).await;
    assert_eq!(answer.unwrap(), "real");
    assert_eq!(handle.live("blender").unwrap().tool_version, "real");
}

/// The hub signs an add-on's random number, never a text that would be the
/// answer to its own question: that could be sent back to it.
#[tokio::test]
async fn the_hub_signs_nothing_it_would_take_itself() {
    let (_handle, port) = hub().await;
    let (_l, _w, first) = link(port, "a", "00112233445566778899aabbccddeeff").await;
    assert_eq!(first["result"]["proof"], proof_of(KEY, "00112233445566778899aabbccddeeff"));
    for text in [format!("addon:blender:{}", first["result"]["challenge"].as_str().unwrap_or("x")), String::new(), "zz".repeat(16)] {
        let (_l, _w, answer) = link(port, "b", &text).await;
        assert!(answer["result"]["proof"].is_null(), "signed {text:?}");
    }
}

/// Programs that open connections and say nothing don't keep the add-ons out,
/// nor does one that sends without end.
#[tokio::test]
async fn a_flood_ends_and_the_app_gets_in() {
    let (handle, port) = hub().await;
    let mut silent = Vec::new();
    for _ in 0..300 {
        silent.push(TcpStream::connect(("127.0.0.1", port)).await.unwrap());
    }
    // More than any first line needs, without an end.
    let mut endless = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
    let _ = endless.write_all(&vec![b'a'; 200_000]).await;
    let mut one = [0u8; 1];
    let end = tokio::time::timeout(Duration::from_secs(12), async {
        for s in &mut silent {
            assert!(matches!(s.read(&mut one).await, Ok(0) | Err(_)));
        }
        assert!(matches!(endless.read(&mut one).await, Ok(0) | Err(_)));
    });
    assert!(end.await.is_ok(), "they are still connected");
    real_app(port).await;
    assert_eq!(handle.call("blender", "code_run", json!({}), SOON).await.unwrap(), "real");
}

/// Without the key a link ends, so nobody holds the places of the add-ons or
/// has the hub keep answers to nonsense.
#[tokio::test]
async fn a_program_without_the_key_is_put_out() {
    let (handle, port) = hub().await;
    let wrong = "{\"id\":\"proof\",\"ok\":true,\"result\":{\"proof\":\"00\"},\"error\":null}\n";
    for says in [String::new(), wrong.into(), "nonsense\n".repeat(1000)] {
        let (mut lines, mut w, _) = link(port, "fake", "00112233445566778899aabbccddeeff").await;
        let _ = w.write_all(says.as_bytes()).await;
        let end = tokio::time::timeout(Duration::from_secs(8), lines.next_line()).await;
        assert!(matches!(end, Ok(Ok(None) | Err(_))), "after {:.20?} it got {end:?}", says);
    }
    // Taricha then says that the app has an older add-on.
    let why = handle.call("blender", "code_run", json!({}), SOON).await.unwrap_err().to_string();
    assert!(why.contains("has no command") && handle.keyless("blender"), "{why}");
    real_app(port).await;
    assert_eq!(handle.call("blender", "get_state", json!({}), SOON).await.unwrap(), "real");
    assert!(!handle.keyless("blender"));
}

/// A web page can send to any port here, but not speak first in JSON.
#[tokio::test]
async fn a_web_page_gets_nothing() {
    let (handle, port) = hub().await;
    let mut s = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
    let body = json!({ "tool": "blender", "tool_version": "web", "bridge_version": "1", "session_token": null, "listen": true });
    s.write_all(format!("POST / HTTP/1.1\r\nHost: 127.0.0.1\r\nOrigin: https://evil.example\r\n\r\n{body}\n").as_bytes()).await.unwrap();
    let mut got = Vec::new();
    let _ = tokio::time::timeout(SOON, s.read_to_end(&mut got)).await.expect("the hub keeps talking to a web page");
    assert!(got.is_empty() && handle.live("blender").is_none());
}

/// Add-ons that come and go hundreds of times, half of them never showing the
/// key: the hub may keep no socket, no task and no half-open tool for any of
/// them, and a request that was still waiting when its link dropped has to come
/// back as an error at once instead of waiting out its whole time.
#[tokio::test]
async fn links_that_come_and_go_leave_nothing_waiting() {
    let (handle, port) = hub().await;
    for n in 0..300 {
        let (lines, mut w, hello) = link(port, "churn", "00112233445566778899aabbccddeeff").await;
        if n % 2 == 0 {
            let challenge = hello["result"]["challenge"].as_str().unwrap();
            let proof = proof_of(KEY, &format!("addon:blender:{challenge}"));
            let answer = json!({ "id": "proof", "ok": true, "result": { "proof": proof }, "error": null });
            w.write_all(format!("{answer}\n").as_bytes()).await.unwrap();
        }
        drop(lines);
        drop(w);
    }
    // One more that proves itself, so a request can be waiting on it.
    let (lines, mut w, hello) = link(port, "quiet", "00112233445566778899aabbccddeeff").await;
    let challenge = hello["result"]["challenge"].as_str().unwrap();
    let proof = proof_of(KEY, &format!("addon:blender:{challenge}"));
    let answer = json!({ "id": "proof", "ok": true, "result": { "proof": proof }, "error": null });
    w.write_all(format!("{answer}\n").as_bytes()).await.unwrap();
    for _ in 0..100 {
        if handle.live("blender").is_some() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(handle.live("blender").is_some(), "the add-on that showed the key isn't live");
    // It never answers, so the request is still open when the socket goes.
    let waiting = tokio::spawn({
        let handle = handle.clone();
        async move { handle.call("blender", "code_run", json!({}), Duration::from_secs(30)).await }
    });
    tokio::time::sleep(Duration::from_millis(300)).await;
    drop(lines);
    drop(w);
    let ended = tokio::time::timeout(Duration::from_secs(5), waiting).await;
    assert!(ended.is_ok(), "the request still waits although its link is gone");
    assert!(ended.unwrap().unwrap().is_err(), "a request of a link that is gone was answered");
    for _ in 0..100 {
        if handle.live("blender").is_none() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(handle.live("blender").is_none(), "a tool stayed live after its link dropped");
    // After all of that the hub still takes a real add-on.
    real_app(port).await;
    assert_eq!(handle.call("blender", "code_run", json!({}), SOON).await.unwrap(), "real");
}
