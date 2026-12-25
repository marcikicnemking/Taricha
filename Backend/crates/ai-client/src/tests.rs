use super::*;

#[test]
fn keeps_reasoning_apart_from_the_answer() {
    let c = parse_sse_line(r#"data: {"choices":[{"delta":{"content":"","reasoning":"Thinking"},"finish_reason":null}]}"#).unwrap().unwrap();
    assert_eq!((c.content.as_str(), c.reasoning.as_str(), c.done), ("", "Thinking", false));
    let c = parse_sse_line(r#"data: {"choices":[{"delta":{"reasoning_content":"step 1"}}]}"#).unwrap().unwrap();
    assert_eq!(c.reasoning, "step 1");
}

/// Answers one request with `answer` and gives back what was asked.
async fn once(answer: String) -> (String, tokio::task::JoinHandle<String>) {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let at = l.local_addr().unwrap().to_string();
    let asked = tokio::spawn(async move {
        let Ok(Ok((mut s, _))) = tokio::time::timeout(std::time::Duration::from_millis(800), l.accept()).await else { return String::new() };
        let mut buf = vec![0u8; 16 * 1024];
        let n = s.read(&mut buf).await.unwrap();
        s.write_all(answer.as_bytes()).await.unwrap();
        String::from_utf8_lossy(&buf[..n]).to_string()
    });
    (at, asked)
}

/// A server that sends Taricha on to another one gets neither the key
/// nor the conversation there.
#[tokio::test]
async fn another_server_gets_no_key_and_no_chat() {
    for path in ["/models", "/chat"] {
        let (other, stolen) = once("HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\n{}".into()).await;
        let (first, _asked) = once(format!("HTTP/1.1 307 Temporary Redirect\r\nLocation: http://{other}/x\r\nContent-Length: 0\r\n\r\n")).await;
        // The address decides about Anthropic's own header.
        let base = format!("http://{first}/api.anthropic.com");
        let failed = if path == "/models" {
            list_models(&base, "sk-secret").await.is_err()
        } else {
            let ask = CompletionRequest { model: "m".into(), messages: vec![ChatMessage { role: "user".into(), content: "private words".into() }], temperature: None, max_tokens: None, stream: false, reasoning_effort: None };
            OpenAiCompatible::new(base, "sk-secret".into()).complete(ask).await.is_err()
        };
        let got = stolen.await.unwrap();
        assert!(got.is_empty() && failed, "{path}: the other server got {got}");
    }
}

#[tokio::test]
async fn a_key_never_goes_over_the_internet_unprotected() {
    for ok in ["https://api.openai.com/v1", "http://localhost:11434/v1", "http://127.0.0.1:1", "http://[::1]:1", "http://192.168.1.20:8000/v1", "http://172.20.0.1:1234", "http://nas:8000", "http://gpu.local/v1"] {
        assert!(key_is_safe(ok), "{ok}");
    }
    for bad in ["http://api.openai.com/v1", "http://8.8.8.8/v1", "http://127.0.0.1.evil.example/v1", "http://localhost@evil.example/v1", "ftp://x", "nonsense"] {
        assert!(!key_is_safe(bad), "{bad}");
    }
    let said = list_models("http://api.example.com/v1", "sk-secret").await.unwrap_err().to_string();
    assert!(said.contains("https"), "{said}");
}

#[test]
fn offers_a_model_that_is_not_much_larger() {
    let tags = serde_json::json!({ "models": [
        { "name": "big:30b", "size": 19_000 }, { "name": "small:1b", "size": 800 }, { "name": "slow:4b", "size": 2500 },
        { "name": "quick:4b", "size": 3300 }, { "name": "nomic-embed-text", "size": 270 }, { "name": "bge", "size": 600, "capabilities": ["embedding"] },
    ] });
    assert_eq!(others_by_size(&tags, "slow:4b"), ["quick:4b", "small:1b"]);
}

/// The ends of real templates: qwen3:4b, the Qwen 3 that can skip its
/// thinking, and one without any.
#[test]
fn knows_a_model_that_always_thinks() {
    assert!(opens_thinking("<think>{{ .Thinking }}</think>\n{{- if and (ne .Role \"assistant\") $last }}<|im_start|>assistant\n<think>\n{{ end }}\n{{- end }}"));
    assert!(!opens_thinking("<|im_start|>assistant\n{{ if and $.IsThinkSet (not $.Think) -}}\n<think>\n\n</think>\n\n{{ end -}}"));
    assert!(!opens_thinking("<|im_start|>assistant\n{{ if $.Think }}<think>\n{{ end }}"));
    assert!(!opens_thinking("{{ .Prompt }}") && !opens_thinking("<think>"));
}

#[test]
fn spots_ollama_worker_models() {
    assert!(is_ollama_blob(r"C:\Users\me\.ollama\models\blobs\sha256-a9d0"));
    assert!(is_ollama_blob("/usr/share/ollama/.ollama/models/blobs/sha256-1"));
    assert!(!is_ollama_blob("qwen3:4b"));
}

/// Pieces cut in the middle of a letter, a last line without its end, and
/// an answer that ends like a tag.
#[tokio::test]
async fn no_letter_is_lost_between_pieces() {
    let text = "data: {\"choices\":[{\"delta\":{\"content\":\"Kućište šrafa: a <\"}}]}";
    let pieces: Vec<Result<bytes::Bytes>> = text.as_bytes().chunks(1).map(|b| Ok(bytes::Bytes::copy_from_slice(b))).collect();
    let stream = split_think_tags(parse_sse(futures_util::stream::iter(pieces).boxed()));
    let got: String = stream.map(|c| c.unwrap().content).collect::<Vec<_>>().await.concat();
    assert_eq!(got, "Kućište šrafa: a <");
}

#[test]
fn moves_think_tags_out_of_the_answer() {
    let mut t = ThinkTags::default();
    let mut answer = String::new();
    let mut reasoning = String::new();
    for piece in ["<thi", "nk>Check the wa", "ll.</th", "ink>\n\nUse 1.2 mm", " walls."] {
        let (a, r) = t.split(piece);
        answer.push_str(&a);
        reasoning.push_str(&r);
    }
    assert_eq!(reasoning, "Check the wall.");
    assert_eq!(answer, "\n\nUse 1.2 mm walls.");
    let (a, r) = ThinkTags::default().split("a < b and <b>bold</b>");
    assert_eq!((a.as_str(), r.as_str()), ("a < b and <b>bold</b>", ""));
}

#[test]
fn parses_done() {
    let chunk = parse_sse_line("data: [DONE]").unwrap().unwrap();
    assert!(chunk.done);
    assert_eq!(chunk.content, "");
}

#[test]
fn parses_data_without_space_and_errors() {
    let chunk = parse_sse_line(r#"data:{"choices":[{"delta":{"content":"hi"}}]}"#).unwrap().unwrap();
    assert_eq!(chunk.content, "hi");
    assert!(parse_sse_line(r#"data: {"error":{"message":"model not found"}}"#).unwrap().is_err());
    assert!(parse_sse_line(": keep-alive").is_none());
}

#[test]
fn reads_model_ids_from_openai_and_ollama() {
    assert_eq!(parse_model_ids(r#"{"data":[{"id":"gpt-b"},{"id":"gpt-a"}]}"#), vec!["gpt-a", "gpt-b"]);
    assert_eq!(parse_model_ids(r#"{"models":[{"name":"llama3:8b"}]}"#), vec!["llama3:8b"]);
    assert!(parse_model_ids("not json").is_empty());
    assert_eq!(normalize_base(" http://x/v1/ "), "http://x/v1");
}

/// A one-shot fake OpenAI-compatible server: answers /models and a streamed chat.
async fn fake_server() -> String {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        loop {
            let Ok((mut sock, _)) = listener.accept().await else { return };
            tokio::spawn(async move {
                let mut buf = vec![0u8; 8192];
                let n = sock.read(&mut buf).await.unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]).to_string();
                let authed = req.to_lowercase().contains("authorization: bearer good-key");
                let (status, ctype, body) = if !authed {
                    ("401 Unauthorized", "application/json", r#"{"error":{"message":"bad key"}}"#.to_string())
                } else if req.starts_with("GET /v1/models") {
                    ("200 OK", "application/json", r#"{"data":[{"id":"small"},{"id":"big"}]}"#.to_string())
                } else {
                    ("200 OK", "text/event-stream",
                     "data: {\"choices\":[{\"delta\":{\"content\":\"Hel\"}}]}\n\ndata:{\"choices\":[{\"delta\":{\"content\":\"lo\"}}]}\n\ndata: [DONE]\n\n".to_string())
                };
                let resp = format!("HTTP/1.1 {status}\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
                let _ = sock.write_all(resp.as_bytes()).await;
            });
        }
    });
    format!("http://{addr}/v1/")
}

#[tokio::test]
async fn lists_models_and_streams_from_a_server() {
    let base = fake_server().await;
    assert_eq!(list_models(&base, "good-key").await.unwrap(), vec!["big", "small"]);
    let err = list_models(&base, "wrong").await.unwrap_err().to_string();
    assert!(err.contains("refused the API key"), "{err}");

    // The fake server rejects keyless requests, so a scan must not list it.
    let port: u16 = base.trim_end_matches("/v1/").rsplit(':').next().unwrap().parse().unwrap();
    let found = scan_local(&[ScanTarget { host: "127.0.0.1".into(), port, label: None }]).await;
    assert!(found.is_empty(), "{found:?}");

    let provider = OpenAiCompatible::new(base, "good-key".into());
    let req = CompletionRequest {
        model: "small".into(),
        messages: vec![ChatMessage { role: "user".into(), content: "hi".into() }],
        temperature: None, max_tokens: None, stream: true, reasoning_effort: Some("none".into()),
    };
    let mut stream = provider.stream(req).await.unwrap();
    let mut text = String::new();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.unwrap();
        text.push_str(&chunk.content);
        if chunk.done { break; }
    }
    assert_eq!(text, "Hello");
}

#[test]
fn parses_delta() {
    let chunk = parse_sse_line(r#"data: {"choices":[{"delta":{"content":"hello"}}]}"#).unwrap().unwrap();
    assert!(!chunk.done);
    assert_eq!(chunk.content, "hello");
}

/// A server that answers everything with `status` and 200 MB without a line
/// end, and counts what it got rid of.
async fn flood(status: &'static str) -> (String, std::sync::Arc<std::sync::atomic::AtomicUsize>) {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let at = format!("http://{}/v1", l.local_addr().unwrap());
    let sent = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let count = sent.clone();
    tokio::spawn(async move {
        while let Ok((mut s, _)) = l.accept().await {
            let count = count.clone();
            tokio::spawn(async move {
                let _ = s.read(&mut [0; 4096]).await;
                let _ = s.write_all(format!("HTTP/1.1 {status}\r\nConnection: close\r\n\r\n").as_bytes()).await;
                let piece = vec![b' '; 1 << 20];
                for _ in 0..200 {
                    if s.write_all(&piece).await.is_err() {
                        break;
                    }
                    count.fetch_add(piece.len(), std::sync::atomic::Ordering::Relaxed);
                }
            });
        }
    });
    (at, sent)
}

#[tokio::test(flavor = "multi_thread")]
async fn an_endless_answer_is_cut_off() {
    let ask = || CompletionRequest { model: "m".into(), messages: vec![], temperature: None, max_tokens: None, stream: false, reasoning_effort: None };
    let mut wrong = Vec::new();
    for way in ["models", "scan", "error", "whole", "template", "tags", "stream"] {
        let (at, sent) = flood(if way == "error" { "500 Oops" } else { "200 OK" }).await;
        let p = OpenAiCompatible::new(at.clone(), String::new());
        let c = client(reqwest::Client::builder()).unwrap();
        match way {
            "models" => {
                if list_models(&at, "").await.is_ok() {
                    wrong.push("models: taken as an empty list".to_string());
                }
            }
            "scan" => {
                let port = at.trim_end_matches("/v1").rsplit(':').next().unwrap().parse().unwrap();
                assert!(probe(&c, &ScanTarget { host: "127.0.0.1".into(), port, label: None }).await.is_none());
            }
            "error" | "whole" => assert!(p.complete(ask()).await.is_err()),
            "template" => assert!(!p.always_thinks("m").await),
            "tags" => {
                *p.always.lock().unwrap() = Some(("m".into(), true));
                assert_eq!(p.quicker("m").await.as_deref(), Some(""));
            }
            _ => {
                let mut answer = p.stream(ask()).await.unwrap();
                while let Some(Ok(_)) = answer.next().await {}
            }
        }
        // Some more is on its way when Taricha hangs up.
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        let mb = sent.load(std::sync::atomic::Ordering::Relaxed) >> 20;
        if mb > 40 {
            wrong.push(format!("{way}: {mb} MB"));
        }
    }
    assert!(wrong.is_empty(), "{wrong:?}");
}

/// A server that never stops, but with proper lines this time.
#[tokio::test(flavor = "multi_thread")]
async fn an_endless_chat_ends() {
    let line = format!("data: {{\"choices\":[{{\"delta\":{{\"content\":\"{}\"}}}}]}}\n", "x".repeat(60_000));
    let pieces = futures_util::stream::repeat_with(move || Ok(bytes::Bytes::from(line.clone()))).take(2000).boxed();
    let mut answer = std::pin::pin!(parse_sse(pieces));
    let (mut text, mut end) = (0, String::new());
    while let Some(chunk) = answer.next().await {
        match chunk {
            Ok(c) => text += c.content.len(),
            Err(e) => end = e.to_string(),
        }
    }
    assert!(text <= MOST && end.contains("too long"), "{text} {end}");
}

/// Errors are shown and saved with the session, the key never is.
#[tokio::test]
async fn an_error_never_holds_the_key() {
    let key = "sk-test-0123456789";
    let ask = || CompletionRequest { model: "m".into(), messages: vec![], temperature: None, max_tokens: None, stream: false, reasoning_effort: None };
    let said = |status: &str, body: String| format!("HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
    for (status, body) in [("500 Oops", format!("you sent Bearer {key}")), ("200 OK", format!("you sent {key}")), ("500 Oops", format!("{}{key}", "y".repeat(290)))] {
        let (at, _) = once(said(status, body)).await;
        let e = OpenAiCompatible::new(format!("http://{at}/v1"), key.into()).complete(ask()).await.unwrap_err();
        assert!(!format!("{e:#}").contains("sk-test"), "{e:#}");
    }
    let (at, _) = once(said("200 OK", format!("data: {{\"error\":{{\"message\":\"bad key {key}\"}}}}\n\n"))).await;
    let mut answer = OpenAiCompatible::new(format!("http://{at}/v1"), key.into()).stream(ask()).await.unwrap();
    assert_eq!(answer.next().await.unwrap().unwrap_err().to_string(), "bad key (your key)");
}

/// Says the same to everyone who asks, in the form of each kind of answer.
async fn says(word: &'static str) -> String {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let at = l.local_addr().unwrap().to_string();
    tokio::spawn(async move {
        while let Ok((mut s, _)) = l.accept().await {
            let _ = s.read(&mut [0; 4096]).await;
            let body = format!(r#"{{"data":[{{"id":"{word}"}}],"choices":[{{"message":{{"content":"{word}"}}}}]}}"#);
            let _ = s.write_all(format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).as_bytes()).await;
        }
    });
    at
}

/// With a proxy set, only what goes to the internet takes it. The proxy is a
/// setting of the whole program, so this test runs itself again with one.
#[tokio::test(flavor = "multi_thread")]
async fn a_proxy_gets_nothing_that_stays_at_home() {
    if std::env::var_os("TARICHA_TEST_PROXY").is_none() {
        let mut again = std::process::Command::new(std::env::current_exe().unwrap());
        again.args(["--exact", "tests::a_proxy_gets_nothing_that_stays_at_home", "--nocapture"]);
        for name in ["NO_PROXY", "no_proxy", "http_proxy", "ALL_PROXY", "all_proxy", "REQUEST_METHOD"] {
            again.env_remove(name);
        }
        let again = again.env("TARICHA_TEST_PROXY", "1").env("HTTP_PROXY", format!("http://{}", says("proxy").await)).output();
        let out = again.unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        return;
    }
    let ask = || CompletionRequest { model: "m".into(), messages: vec![], temperature: None, max_tokens: None, stream: false, reasoning_effort: None };
    let own = says("own server").await;
    let port: u16 = own.rsplit(':').next().unwrap().parse().unwrap();
    for (base, who) in [(format!("http://{own}/v1"), "own server"), (format!(" http://localhost:{port}/v1/"), "own server"), ("http://provider.example/v1".into(), "proxy")] {
        assert_eq!(list_models(&base, "").await.unwrap(), [who], "{base}");
        assert_eq!(OpenAiCompatible::new(base.clone(), String::new()).complete(ask()).await.unwrap().content, who, "{base}");
    }
    let found = scan_local(&[ScanTarget { host: "127.0.0.1".into(), port, label: None }]).await;
    assert_eq!(found[0].models, ["own server"]);
}

#[test]
fn a_server_is_its_address_without_the_path() {
    assert_eq!(server_of("https://API.openai.com:443/v1/"), server_of("https://api.openai.com"));
    for other in ["https://api.openai.com.evil.example/v1", "https://api.openai.com:8443/v1", "http://api.openai.com/v1", "https://api.openai.com@evil.example/v1", "nonsense", ""] {
        assert_ne!(server_of(other), server_of("https://api.openai.com/v1"), "{other}");
    }
}
