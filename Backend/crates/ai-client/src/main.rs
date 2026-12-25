//! Smoke check: find a local model server and stream one short reply from it.
//! Usage: ai-client [model]   (default: the first model the scan finds)

use ai_client::{scan_local, AiProvider, ChatMessage, CompletionRequest, OpenAiCompatible, ScanTarget, KNOWN_PORTS};
use futures_util::StreamExt;

#[tokio::main]
async fn main() {
    let targets: Vec<ScanTarget> = KNOWN_PORTS.iter().map(|(port, _)| ScanTarget { host: "127.0.0.1".into(), port: *port, label: None }).collect();
    let servers = scan_local(&targets).await;
    for s in &servers {
        println!("found {} at {}: {:?}", s.name, s.base_url, s.models);
    }
    let Some(server) = servers.iter().find(|s| !s.models.is_empty()) else {
        eprintln!("no local model server with models found");
        std::process::exit(1);
    };
    let model = std::env::args().nth(1).unwrap_or_else(|| server.models[0].clone());
    println!("asking {model} on {}...", server.name);

    let provider = OpenAiCompatible::new(server.base_url.clone(), String::new());
    let req = CompletionRequest {
        model,
        messages: vec![ChatMessage { role: "user".into(), content: "Reply with exactly: studio test ok".into() }],
        temperature: Some(0.0),
        max_tokens: Some(4096),
        stream: true,
        reasoning_effort: Some("none".into()),
    };
    let mut stream = match provider.stream(req).await {
        Ok(s) => s,
        Err(e) => {
            eprintln!("provider error: {e}");
            std::process::exit(1);
        }
    };
    let (mut answer, mut thinking) = (String::new(), 0usize);
    while let Some(chunk) = stream.next().await {
        match chunk {
            Ok(c) => {
                thinking += c.reasoning.len();
                answer.push_str(&c.content);
                if c.done {
                    break;
                }
            }
            Err(e) => {
                eprintln!("stream error: {e}");
                std::process::exit(1);
            }
        }
    }
    println!("thinking: {thinking} chars; answer: {answer:?}");
}
