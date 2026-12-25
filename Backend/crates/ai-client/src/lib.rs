//! AI provider adapters. One trait, multiple adapters.
//! First adapter: OpenAI-compatible (NVIDIA, Ollama, local servers, hosted providers).

use anyhow::{Context, Result};
use async_trait::async_trait;
use futures_util::stream::{Stream, StreamExt};
use serde::{Deserialize, Serialize};
use std::pin::Pin;

/// Re-exported so callers can build a client for `list_models` without their own reqwest.
pub use reqwest::Client as HttpClient;

/// A chunk of a streaming chat response.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatChunk {
    pub content: String,
    /// Reasoning text from "thinking" models (Qwen 3, DeepSeek R1, ...), sent
    /// before the answer. The UI shows that the model is thinking, not the text.
    #[serde(default)]
    pub reasoning: String,
    pub done: bool,
}

/// A single message in a chat.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatMessage {
    pub role: String,   // "system" | "user" | "assistant"
    /// A string, or OpenAI content parts for attachments:
    /// [{"type":"text","text":..}, {"type":"image_url","image_url":{"url":"data:image/png;base64,.."}}]
    pub content: serde_json::Value,
}

/// Completion request sent to a provider.
#[derive(Debug, Clone, Serialize)]
pub struct CompletionRequest {
    pub model: String,
    pub messages: Vec<ChatMessage>,
    pub temperature: Option<f32>,
    pub max_tokens: Option<u32>,
    pub stream: bool,
    /// "none" turns thinking off on servers that support it (Ollama, LM Studio).
    /// Left out of the request when None.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reasoning_effort: Option<String>,
}

/// Provider capability: chat completions, streaming optional.
#[async_trait]
pub trait AiProvider: Send + Sync {
    fn name(&self) -> &str;
    async fn complete(&self, req: CompletionRequest) -> Result<ChatChunk>;
    /// For a model that can't skip its thinking: one on the same server that
    /// can, or "" when there is none. None for every other model.
    async fn quicker(&self, _model: &str) -> Option<String> {
        None
    }
    async fn stream(&self, req: CompletionRequest) -> Result<Pin<Box<dyn Stream<Item = Result<ChatChunk>> + Send>>>;
}

/// OpenAI-compatible adapter: POST /chat/completions, SSE stream.
pub struct OpenAiCompatible {
    base_url: String,
    api_key: String,
    client: reqwest::Client,
    /// Whether the model asked for last always thinks.
    always: std::sync::Mutex<Option<(String, bool)>>,
}

impl OpenAiCompatible {
    pub fn new(base_url: String, api_key: String) -> Self {
        Self {
            client: client_to(&base_url, reqwest::Client::builder()).expect("the HTTP client starts"),
            base_url: normalize_base(&base_url),
            api_key,
            always: Default::default(),
        }
    }

    async fn post(&self, path: &str, json: &serde_json::Value) -> Result<reqwest::Response> {
        let mut req = self.client.post(format!("{}{}", self.base_url, path)).json(json);
        // Local servers need no key; don't send an empty "Bearer ".
        if !self.api_key.is_empty() {
            check_key_goes_safely(&self.base_url)?;
            req = req.bearer_auth(&self.api_key);
        }
        req.send()
            .await
            .with_context(|| format!("could not reach {}", self.base_url))
    }
}

/// Ollama's template of a model that can't skip its thinking (qwen3:4b) starts
/// every answer with an open <think>. Told not to think, such a model thinks
/// all the same, and Ollama then leaves that text in the answer.
fn opens_thinking(template: &str) -> bool {
    let Some((before, after)) = template.rsplit_once("<think>") else { return false };
    let since = before.to_lowercase().rfind("assistant").map_or("", |i| before.get(i..).unwrap_or(""));
    !after.contains("</think>") && !since.is_empty() && !since.contains("Think")
}

/// The model to offer instead: the largest that isn't much larger than this
/// one, or it would be slower again. `models` is what Ollama's /api/tags gives.
fn others_by_size(models: &serde_json::Value, model: &str) -> Vec<String> {
    let all: Vec<(&str, u64)> = models["models"].as_array().into_iter().flatten()
        .filter(|m| m["capabilities"].as_array().is_none_or(|c| c.iter().any(|x| x == "completion")))
        .filter_map(|m| Some((m["name"].as_str()?, m["size"].as_u64()?))).filter(|(n, _)| !n.contains("embed")).collect();
    let own = all.iter().find(|(n, _)| *n == model).map_or(u64::MAX, |(_, s)| s + s * 6 / 10);
    let mut fit: Vec<_> = all.into_iter().filter(|(n, s)| *n != model && *s <= own).collect();
    fit.sort_by_key(|(_, s)| std::cmp::Reverse(*s));
    fit.into_iter().map(|(n, _)| n.to_string()).collect()
}

impl OpenAiCompatible {
    /// Only Ollama has /api/show; from any other server the answer is no.
    async fn always_thinks(&self, model: &str) -> bool {
        if let Some((_, known)) = self.always.lock().unwrap().as_ref().filter(|(m, _)| m == model) {
            return *known;
        }
        let ask = self.client.post(format!("{}/api/show", self.base_url.trim_end_matches("/v1")))
            .json(&serde_json::json!({ "model": model })).timeout(std::time::Duration::from_secs(5));
        let Ok(got) = ask.send().await else { return false };
        let shown = read_json(got).await;
        let always = opens_thinking(shown["template"].as_str().unwrap_or_default());
        *self.always.lock().unwrap() = Some((model.to_string(), always));
        always
    }

    /// POST /chat/completions. A server that rejects `reasoning_effort` (HTTP 400)
    /// is asked once more without it, so the setting never blocks a reply.
    async fn send_chat(&self, mut req: CompletionRequest) -> Result<reqwest::Response> {
        if req.reasoning_effort.as_deref() == Some("none") && self.always_thinks(&req.model).await {
            req.reasoning_effort = None;
        }
        loop {
            let body = serde_json::to_value(&req).context("failed to serialize chat request")?;
            let resp = self.post("/chat/completions", &body).await?;
            let status = resp.status();
            if status.is_success() {
                return Ok(resp);
            }
            let text = read_text(resp).await.unwrap_or_else(|e| e.to_string());
            if status.as_u16() == 400 && req.reasoning_effort.is_some() {
                req.reasoning_effort = None;
                continue;
            }
            anyhow::ensure!(!status.is_redirection(), "{} sends Taricha to another address. Enter the right one in the AI settings", self.base_url);
            anyhow::bail!("provider returned {status}: {}", short(&hide(&self.api_key, &text)));
        }
    }
}

/// A server may send back what it got. Errors are shown and saved with the
/// session, so the key is taken out. A short one is no real key, but a word
/// typed to fill the box.
fn hide(key: &str, said: &str) -> String {
    if key.len() < 8 { said.to_string() } else { said.replace(key, "(your key)") }
}

/// Error bodies can be whole HTML pages; keep the message readable.
fn short(text: &str) -> String {
    let t = text.trim();
    if t.chars().count() > 300 { format!("{}…", t.chars().take(300).collect::<String>()) } else { t.to_string() }
}

/// The most Taricha reads of one answer; of a streamed one, the longest line and
/// the most text. The longest list of models is about 1 MB.
const MOST: usize = 4 << 20;

/// Read an answer whole. Never use `text()` or `json()` of an answer: they
/// have no limit, so a server could fill the memory.
pub async fn read_text(mut answer: reqwest::Response) -> Result<String> {
    let mut all = Vec::new();
    while let Some(piece) = answer.chunk().await? {
        anyhow::ensure!(all.len() + piece.len() <= MOST, "the answer is over {} MB, too long to read", MOST >> 20);
        all.extend_from_slice(&piece);
    }
    Ok(String::from_utf8_lossy(&all).into_owned())
}

/// The same for JSON. Null when it can't be read.
async fn read_json(answer: reqwest::Response) -> serde_json::Value {
    read_text(answer).await.ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

/// Every client is made here. It doesn't follow a server to another address:
/// the key and the conversation would go along. HTTP/1 only: less that a server
/// can reach.
pub fn client(builder: reqwest::ClientBuilder) -> Result<HttpClient> {
    builder.redirect(reqwest::redirect::Policy::none()).http1_only().build().context("could not start the HTTP client")
}

/// The client for the server at `base`. What goes to this computer or the home
/// network never takes the way over a proxy, which may be on the internet.
fn client_to(base: &str, builder: reqwest::ClientBuilder) -> Result<HttpClient> {
    let near = reqwest::Url::parse(base.trim()).is_ok_and(|url| is_near(&url));
    client(if near { builder.no_proxy() } else { builder })
}

/// On this computer or the home network.
fn is_near(url: &reqwest::Url) -> bool {
    let host = url.host_str().unwrap_or_default().trim_matches(['[', ']']);
    match host.parse::<std::net::IpAddr>() {
        Ok(std::net::IpAddr::V4(ip)) => ip.is_loopback() || ip.is_private() || ip.is_link_local(),
        Ok(std::net::IpAddr::V6(ip)) => ip.is_loopback() || (ip.segments()[0] & 0xfe00) == 0xfc00,
        // A name without a dot is only known at home.
        Err(_) => !host.is_empty() && (!host.contains('.') || host.ends_with(".local") || host.ends_with(".localhost")),
    }
}

/// A key goes out over https, or stays on this computer or the home network.
fn key_is_safe(base: &str) -> bool {
    let Ok(url) = reqwest::Url::parse(base) else { return false };
    url.scheme() == "https" || (url.scheme() == "http" && is_near(&url))
}

/// The server an address is on, without the path: a saved key is for that one only.
pub fn server_of(base: &str) -> String {
    reqwest::Url::parse(base.trim()).map(|url| url.origin().ascii_serialization()).unwrap_or_default()
}

pub fn check_key_goes_safely(base: &str) -> Result<()> {
    anyhow::ensure!(key_is_safe(base), "Your key would go over the internet unprotected. Use an address that begins with https://");
    Ok(())
}

/// Trim spaces and trailing slashes so "{base}/chat/completions" is well formed.
pub fn normalize_base(base: &str) -> String {
    base.trim().trim_end_matches('/').to_string()
}

/// A model server found on this computer, with the models it offers.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct LocalServer {
    pub name: String,
    pub base_url: String,
    pub models: Vec<String>,
}

/// Default ports of local model servers (port, name). They are always asked,
/// even when the list of listening ports can't be read, and name what's found.
pub const KNOWN_PORTS: &[(u16, &str)] = &[
    (11434, "Ollama"),
    (1234, "LM Studio"),
    (1337, "Jan"),
    (4891, "GPT4All"),
    (8080, "llama.cpp / LocalAI"),
    (8000, "vLLM"),
    (5001, "KoboldCpp"),
    (5000, "text-generation-webui"),
    (39281, "Cortex"),
];

/// One host:port to ask for models. `label` names the program listening
/// there when the caller knows it (from netstat, lsof or /proc).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ScanTarget {
    pub host: String,
    pub port: u16,
    pub label: Option<String>,
}

/// GET {base}/models and return the model ids (OpenAI format: {"data":[{"id":..}]}).
pub async fn list_models(base_url: &str, api_key: &str) -> Result<Vec<String>> {
    let base = normalize_base(base_url);
    let client = client_to(&base, reqwest::Client::builder().connect_timeout(std::time::Duration::from_secs(5)).timeout(std::time::Duration::from_secs(20)))?;
    let mut req = client.get(format!("{base}/models"));
    if !api_key.is_empty() {
        check_key_goes_safely(&base)?;
        req = req.bearer_auth(api_key);
        // Anthropic's model list takes its own header (chat accepts the bearer).
        if base.contains("api.anthropic.com") {
            req = req.header("x-api-key", api_key).header("anthropic-version", "2023-06-01");
        }
    }
    let resp = req.send().await.with_context(|| format!("could not reach {base}"))?;
    let status = resp.status();
    if status.as_u16() == 401 || status.as_u16() == 403 {
        anyhow::bail!("the server refused the API key ({status})");
    }
    if !status.is_success() {
        anyhow::bail!("{base}/models returned {status}");
    }
    Ok(parse_model_ids(&read_text(resp).await?))
}

/// Model ids from an OpenAI /models body or an Ollama /api/tags body.
pub fn parse_model_ids(body: &str) -> Vec<String> {
    let Ok(v) = serde_json::from_str::<serde_json::Value>(body) else { return Vec::new() };
    let (list, key) = if let Some(d) = v.get("data").and_then(|d| d.as_array()) {
        (d, "id")
    } else if let Some(m) = v.get("models").and_then(|m| m.as_array()) {
        (m, "name")
    } else {
        return Vec::new();
    };
    let mut ids: Vec<String> = list
        .iter()
        .filter_map(|m| m.get(key).and_then(|x| x.as_str()).map(str::to_string))
        .collect();
    ids.sort();
    ids.dedup();
    ids
}

/// Ask one port whether it serves models. Ollama's /api/tags comes first: it
/// lists every pulled model, loaded or not. Then the OpenAI /v1/models.
/// Anything else (web pages, databases, closed ports) gives None.
async fn probe(client: &reqwest::Client, t: &ScanTarget) -> Option<LocalServer> {
    let root = format!("http://{}:{}", t.host, t.port);
    let known = KNOWN_PORTS.iter().find(|(p, _)| *p == t.port).map(|(_, n)| n.to_string());
    let name = |fallback: Option<&str>| {
        known.clone()
            .or_else(|| fallback.map(str::to_string))
            .or_else(|| t.label.clone())
            .unwrap_or_else(|| format!("Server on port {}", t.port))
    };
    // Both questions at once, so a port that never answers costs one timeout, not two.
    let get = |path: &str| {
        let req = client.get(format!("{root}{path}"));
        async move {
            let resp = req.send().await.ok()?;
            if !resp.status().is_success() {
                return None;
            }
            let body = read_text(resp).await.ok()?;
            serde_json::from_str::<serde_json::Value>(&body).ok().map(|v| (v, body))
        }
    };
    let (tags, openai) = futures_util::join!(get("/api/tags"), get("/v1/models"));
    if let Some((v, body)) = tags {
        if v.get("models").is_some() {
            return Some(LocalServer { name: name(Some("Ollama")), base_url: format!("{root}/v1"), models: parse_model_ids(&body) });
        }
    }
    // Must look like a model list, not any JSON page.
    let (v, body) = openai?;
    v.get("data")?.as_array()?;
    let models = parse_model_ids(&body);
    if !models.is_empty() && models.iter().all(|m| is_ollama_blob(m)) {
        // Ollama's internal worker for a loaded model; Ollama itself is listed.
        return None;
    }
    Some(LocalServer { name: name(None), base_url: format!("{root}/v1"), models })
}

/// A model id that is a file inside Ollama's blob store.
fn is_ollama_blob(id: &str) -> bool {
    let id = id.replace('\\', "/");
    id.contains(".ollama/models/blobs/") || id.contains("/blobs/sha256-")
}

/// Ask every target at once, each with a short timeout, so a scan of a few
/// hundred ports still takes about two seconds. Results are sorted by name.
pub async fn scan_local(targets: &[ScanTarget]) -> Vec<LocalServer> {
    let Ok(client) = client(reqwest::Client::builder().no_proxy().connect_timeout(std::time::Duration::from_millis(500)).timeout(std::time::Duration::from_millis(1500))) else {
        return Vec::new();
    };
    let probes = targets.iter().map(|t| probe(&client, t));
    let mut found: Vec<LocalServer> = futures_util::future::join_all(probes).await.into_iter().flatten().collect();
    // The same server can answer on two hosts (WSL mirrored networking): keep one.
    found.sort_by(|a, b| a.name.cmp(&b.name).then(a.base_url.cmp(&b.base_url)));
    found.dedup_by(|a, b| a.name == b.name && a.models == b.models);
    found
}

#[async_trait]
impl AiProvider for OpenAiCompatible {
    fn name(&self) -> &str {
        "openai-compatible"
    }

    async fn complete(&self, req: CompletionRequest) -> Result<ChatChunk> {
        let resp = self.send_chat(req).await?;
        let text = read_text(resp).await
            .with_context(|| "failed to read provider response")?;
        let parsed: serde_json::Value = serde_json::from_str(&text)
            .with_context(|| format!("provider returned invalid JSON: {}", short(&hide(&self.api_key, &text))))?;
        let content = parsed
            .pointer("/choices/0/message/content")
            .and_then(|v| v.as_str())
            .unwrap_or("");
        let mut tags = ThinkTags::default();
        let (content, reasoning) = tags.split(content);
        let mut chunk = ChatChunk { content, reasoning, done: true };
        tags.flush(&mut chunk);
        Ok(chunk)
    }

    async fn quicker(&self, model: &str) -> Option<String> {
        if !self.always_thinks(model).await {
            return None;
        }
        let root = self.base_url.trim_end_matches("/v1");
        let ask = self.client.get(format!("{root}/api/tags")).timeout(std::time::Duration::from_secs(5)).send().await;
        let tags: serde_json::Value = match ask {
            Ok(got) => read_json(got).await,
            Err(_) => return Some(String::new()),
        };
        for other in others_by_size(&tags, model) {
            if !self.always_thinks(&other).await {
                return Some(other);
            }
        }
        Some(String::new())
    }

    async fn stream(&self, req: CompletionRequest) -> Result<Pin<Box<dyn Stream<Item = Result<ChatChunk>> + Send>>> {
        let mut req = req;
        req.stream = true;
        let resp = self.send_chat(req).await?;
        let stream = resp
            .bytes_stream()
            .map(|r| r.map_err(|e| anyhow::anyhow!("stream read error: {e}")))
            .boxed();
        let key = self.api_key.clone();
        Ok(Box::pin(split_think_tags(parse_sse(stream)).map(move |c| c.map_err(|e| anyhow::anyhow!(hide(&key, &e.to_string()))))))
    }
}

/// Some servers put a thinking model's reasoning in the answer between
/// <think> and </think>. Move that text to `reasoning`, so the answer only
/// holds the answer. Tags split across chunks are handled.
#[derive(Default)]
pub struct ThinkTags {
    inside: bool,
    held: String,
}

impl ThinkTags {
    /// Split one piece of answer text into (answer, reasoning).
    pub fn split(&mut self, text: &str) -> (String, String) {
        let mut input = std::mem::take(&mut self.held);
        input.push_str(text);
        let (mut answer, mut reasoning) = (String::new(), String::new());
        let mut rest = input.as_str();
        loop {
            let tag = if self.inside { "</think>" } else { "<think>" };
            if let Some(i) = rest.find(tag) {
                if self.inside { reasoning.push_str(&rest[..i]) } else { answer.push_str(&rest[..i]) }
                rest = &rest[i + tag.len()..];
                self.inside = !self.inside;
                continue;
            }
            // Hold back a trailing piece that could be the start of a tag.
            let keep = (1..tag.len()).rev().find(|n| rest.len() >= *n && rest.is_char_boundary(rest.len() - n) && tag.starts_with(&rest[rest.len() - n..])).unwrap_or(0);
            let (now, later) = rest.split_at(rest.len() - keep);
            if self.inside { reasoning.push_str(now) } else { answer.push_str(now) }
            self.held = later.to_string();
            break;
        }
        (answer, reasoning)
    }

    /// The answer is over: what was held back was no tag after all.
    fn flush(&mut self, chunk: &mut ChatChunk) {
        let held = std::mem::take(&mut self.held);
        if self.inside { chunk.reasoning.push_str(&held) } else { chunk.content.push_str(&held) }
    }
}

fn split_think_tags(
    stream: impl Stream<Item = Result<ChatChunk>> + Send + 'static,
) -> impl Stream<Item = Result<ChatChunk>> + Send {
    async_stream::stream! {
        let mut tags = ThinkTags::default();
        let mut stream = std::pin::pin!(stream);
        while let Some(item) = stream.next().await {
            yield item.map(|mut chunk| {
                if !chunk.content.is_empty() {
                    let (answer, reasoning) = tags.split(&chunk.content);
                    chunk.content = answer;
                    chunk.reasoning.push_str(&reasoning);
                }
                if chunk.done {
                    tags.flush(&mut chunk);
                }
                chunk
            });
        }
        // The server hung up without saying it was done.
        let mut rest = ChatChunk { content: String::new(), reasoning: String::new(), done: true };
        tags.flush(&mut rest);
        if !(rest.content.is_empty() && rest.reasoning.is_empty()) {
            yield Ok(rest);
        }
    }
}

/// Parse an SSE byte stream into ChatChunk messages.
fn parse_sse(
    mut stream: Pin<Box<dyn Stream<Item = Result<bytes::Bytes>> + Send>>,
) -> impl Stream<Item = Result<ChatChunk>> + Send {
    async_stream::stream! {
        // Bytes, not text: a letter such as č can be cut in two between pieces.
        let mut buf: Vec<u8> = Vec::new();
        let mut told = 0;
        while let Some(item) = stream.next().await {
            match item {
                Ok(bytes) => {
                    // What was there before holds no line end.
                    let mut from = buf.len();
                    buf.extend_from_slice(&bytes);
                    while let Some(line_end) = buf[from..].iter().position(|b| *b == b'\n') {
                        let line: Vec<u8> = buf.drain(..=from + line_end).collect();
                        from = 0;
                        if let Some(chunk) = parse_sse_line(String::from_utf8_lossy(&line).trim_end()) {
                            told += chunk.as_ref().map_or(0, |c| c.content.len() + c.reasoning.len());
                            if told > MOST {
                                yield Err(anyhow::anyhow!("the answer is too long"));
                                return;
                            }
                            yield chunk;
                        }
                    }
                    if buf.len() > MOST {
                        yield Err(anyhow::anyhow!("the server sent a line that never ends"));
                        return;
                    }
                }
                Err(e) => yield Err(e),
            }
        }
        // The last line may come without a line end.
        if let Some(chunk) = parse_sse_line(String::from_utf8_lossy(&buf).trim_end()) {
            yield chunk;
        }
    }
}

fn parse_sse_line(line: &str) -> Option<Result<ChatChunk>> {
    // "data: {...}" or "data:{...}"; anything else (comments, event:) is skipped.
    let data = line.strip_prefix("data:")?.trim_start();
    if data == "[DONE]" {
        return Some(Ok(ChatChunk { content: String::new(), reasoning: String::new(), done: true }));
    }
    let parsed: serde_json::Value = serde_json::from_str(data).ok()?;
    if let Some(err) = parsed.get("error") {
        let msg = err.get("message").and_then(|m| m.as_str()).map(str::to_string).unwrap_or_else(|| err.to_string());
        return Some(Err(anyhow::anyhow!(msg)));
    }
    let content = parsed
        .pointer("/choices/0/delta/content")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    // finish_reason is null on every chunk but the last.
    let done = parsed
        .pointer("/choices/0/finish_reason")
        .is_some_and(|v| !v.is_null());
    // Ollama and OpenRouter call it "reasoning"; DeepSeek and vLLM "reasoning_content".
    let reasoning = ["/choices/0/delta/reasoning", "/choices/0/delta/reasoning_content"]
        .iter()
        .find_map(|p| parsed.pointer(p).and_then(|v| v.as_str()))
        .unwrap_or("")
        .to_string();
    Some(Ok(ChatChunk { content, reasoning, done }))
}

#[cfg(test)]
mod tests;
