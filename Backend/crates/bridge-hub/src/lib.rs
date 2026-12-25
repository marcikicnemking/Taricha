//! bridge-hub: local IPC server and message format for tool adapters.
//!
//! Adapters connect over TCP on 127.0.0.1 and send JSON lines. The first line
//! of a connection must be a Handshake with the hub's schema version and
//! `"listen": true`. The connection then stays open while the tool runs: the
//! Taricha sends requests (BridgeMessage lines) and gets BridgeResponse lines
//! back. An adapter asks nothing itself. The link ends when the socket closes
//! (the tool quit or turned the add-on off).
//!
//! Any program here can connect and say it is Blender. The key Taricha puts
//! beside its add-ons tells them apart, in both directions: the hub answers the
//! add-on's `nonce`, and the add-on the hub's `challenge`. Until it has, it
//! gets questions only, no code, parts or files.

use anyhow::{anyhow, bail, Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::net::SocketAddr;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpListener;
use tokio::sync::{mpsc, oneshot};
use tracing::{info, warn};
use uuid::Uuid;

/// Schema version the hub speaks; handshakes with any other version are rejected.
const SCHEMA_VERSION: &str = "1";
/// Longest line the hub accepts (a large mesh can be a few MB of JSON).
const MAX_LINE_BYTES: usize = 32 * 1024 * 1024;
/// The first lines, the handshake and the proof, and how long the hub waits
/// for each.
const MAX_HELLO_BYTES: usize = 16 * 1024;
const HELLO_SECS: u64 = 5;
/// Connections at once. Add-ons try again every few seconds.
const MAX_CONNECTIONS: usize = 64;
/// Names kept of apps whose add-on had no key.
const MAX_KEYLESS: usize = 100;

/// A request Taricha sends to an adapter.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BridgeMessage {
    pub tool: String,
    pub command: String,
    pub payload: serde_json::Value,
    pub id: String,
}

/// Response to a BridgeMessage.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BridgeResponse {
    pub id: String,
    pub ok: bool,
    pub result: Option<serde_json::Value>,
    pub error: Option<String>,
}

/// Handshake sent by the adapter as the first line of a connection.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Handshake {
    pub tool: String,
    pub tool_version: String,
    pub bridge_version: String,
    /// The adapter takes requests. Without it there is nothing to do here.
    #[serde(default)]
    pub listen: bool,
    /// A random text of the add-on's. The answer proves with it that this hub
    /// is Taricha (`HubHandle::set_key`).
    #[serde(default)]
    pub nonce: Option<String>,
}

/// A tool whose adapter holds a live link.
#[derive(Debug, Clone, Serialize)]
pub struct LiveTool {
    pub tool: String,
    pub tool_version: String,
    /// Seconds since the Unix epoch when the link opened.
    pub since: u64,
    /// This link and no other: a second window can link in the same second.
    pub conn: u64,
}

/// What the hub reports to the app.
#[derive(Debug, Clone)]
pub enum HubEvent {
    /// The hub is listening.
    Started(String),
    /// The hub could not start (most often: the port is taken).
    Failed(String),
    Linked(LiveTool),
    Unlinked(String),
}

/// Whether the hub is listening, and why not.
#[derive(Debug, Clone, Serialize, Default)]
pub struct HubStatus {
    pub addr: String,
    pub running: bool,
    pub error: Option<String>,
    pub live: Vec<LiveTool>,
}

type EventFn = Arc<dyn Fn(HubEvent) + Send + Sync>;
type Pending = Arc<Mutex<HashMap<String, oneshot::Sender<BridgeResponse>>>>;

struct Link {
    info: LiveTool,
    conn: u64,
    out: mpsc::UnboundedSender<String>,
    pending: Pending,
}

/// Shared between the running hub and the handles the app keeps.
#[derive(Default)]
struct Shared {
    /// Oldest first. The first is the one in use: an app that is opened twice
    /// keeps its link, and the next takes over when it closes. With a key set,
    /// only links that showed it are here.
    links: Mutex<HashMap<String, Vec<Link>>>,
    status: Mutex<HubStatus>,
    on_event: RwLock<Option<EventFn>>,
    next_conn: AtomicU64,
    /// Shared with the add-ons Taricha installed; never sent.
    key: Mutex<Option<String>>,
    /// Apps whose last link ended because it didn't show the key.
    keyless: Mutex<HashSet<String>>,
}

impl Shared {
    fn emit(&self, event: HubEvent) {
        let f = self.on_event.read().unwrap().clone();
        if let Some(f) = f {
            f(event);
        }
    }
}

/// The hub and the address it listens on.
pub struct BridgeHub {
    listen_addr: String,
    shared: Arc<Shared>,
}

/// A cheap handle the app keeps to ask live tools for things.
#[derive(Clone)]
pub struct HubHandle {
    shared: Arc<Shared>,
}

impl BridgeHub {
    pub fn new(listen_addr: &str) -> Self {
        let shared = Arc::new(Shared::default());
        shared.status.lock().unwrap().addr = listen_addr.to_string();
        Self {
            listen_addr: listen_addr.to_string(),
            shared,
        }
    }

    pub fn handle(&self) -> HubHandle {
        HubHandle { shared: self.shared.clone() }
    }

    /// Start the TCP listener and serve connections until the process ends.
    /// Only loopback addresses are accepted, so nothing off this computer can connect.
    pub async fn run(self) -> Result<()> {
        let bound = async {
            let addr: SocketAddr = self.listen_addr.parse().context("bad listen address")?;
            if !addr.ip().is_loopback() {
                bail!("the bridge hub only listens on this computer (127.0.0.1), not {}", addr.ip());
            }
            TcpListener::bind(addr)
                .await
                .with_context(|| format!("port {} is in use (another Taricha or hub may be running)", addr.port()))
        }
        .await;
        let listener = match bound {
            Ok(l) => l,
            Err(e) => {
                let msg = format!("{e:#}");
                {
                    let mut st = self.shared.status.lock().unwrap();
                    st.running = false;
                    st.error = Some(msg.clone());
                }
                self.shared.emit(HubEvent::Failed(msg));
                return Err(e);
            }
        };
        {
            let mut st = self.shared.status.lock().unwrap();
            st.running = true;
            st.error = None;
            // With port 0 the system picks one; report the real address.
            if let Ok(addr) = listener.local_addr() {
                st.addr = addr.to_string();
            }
        }
        info!(addr = %self.listen_addr, "bridge-hub listening");
        self.shared.emit(HubEvent::Started(self.listen_addr.clone()));

        let room = Arc::new(tokio::sync::Semaphore::new(MAX_CONNECTIONS));
        loop {
            let (stream, addr) = match listener.accept().await {
                Ok(new) => new,
                // Out of handles, or it hung up already: no reason to end the hub.
                Err(e) => {
                    warn!(error = %e, "bridge-hub couldn't take a connection");
                    tokio::time::sleep(Duration::from_millis(100)).await;
                    continue;
                }
            };
            if !addr.ip().is_loopback() {
                continue;
            }
            let Ok(place) = room.clone().try_acquire_owned() else { continue };
            let shared = self.shared.clone();
            tokio::spawn(async move {
                let _place = place;
                if let Err(e) = handle_connection(stream, addr, shared).await {
                    warn!(addr = ?addr, error = %e, "bridge-hub connection ended with an error");
                }
            });
        }
    }
}

impl HubHandle {
    /// The key Taricha put beside its add-ons. With it the hub can show an
    /// add-on that it is Taricha, and not a program that took the port.
    pub fn set_key(&self, key: String) {
        *self.shared.key.lock().unwrap() = Some(key);
    }

    /// Call `f` for every hub event (links opening and closing, messages).
    pub fn on_event<F: Fn(HubEvent) + Send + Sync + 'static>(&self, f: F) {
        *self.shared.on_event.write().unwrap() = Some(Arc::new(f));
    }

    pub fn status(&self) -> HubStatus {
        let mut st = self.shared.status.lock().unwrap().clone();
        st.live = self.live_tools();
        st
    }

    pub fn live_tools(&self) -> Vec<LiveTool> {
        let mut v: Vec<LiveTool> = self.shared.links.lock().unwrap().values().filter_map(|l| l.first()).map(|l| l.info.clone()).collect();
        v.sort_by(|a, b| a.tool.cmp(&b.tool));
        v
    }

    pub fn live(&self, tool: &str) -> Option<LiveTool> {
        self.shared.links.lock().unwrap().get(tool).and_then(|l| l.first()).map(|l| l.info.clone())
    }

    /// The app tried to link without Taricha's key: most often an older add-on.
    pub fn keyless(&self, tool: &str) -> bool {
        self.live(tool).is_none() && self.shared.keyless.lock().unwrap().contains(tool)
    }

    /// Send `command` to a tool's live adapter and wait for its answer.
    pub async fn call(&self, tool: &str, command: &str, payload: serde_json::Value, timeout: Duration) -> Result<serde_json::Value> {
        // These words tell Taricha that the add-on is an older one.
        anyhow::ensure!(!self.keyless(tool), "{tool} has no command for this yet: it didn't show Taricha's key");
        let id = Uuid::new_v4().to_string();
        let (tx, rx) = oneshot::channel();
        let pending = {
            let links = self.shared.links.lock().unwrap();
            let link = links.get(tool).and_then(|l| l.first()).ok_or_else(|| anyhow!("{tool} is not connected to Taricha"))?;
            let line = serde_json::to_string(&BridgeMessage { tool: tool.into(), command: command.into(), payload, id: id.clone() })?;
            link.pending.lock().unwrap().insert(id.clone(), tx);
            if link.out.send(line).is_err() {
                link.pending.lock().unwrap().remove(&id);
                bail!("{tool} just disconnected");
            }
            link.pending.clone()
        };
        let res = match tokio::time::timeout(timeout, rx).await {
            Ok(Ok(res)) => res,
            Ok(Err(_)) => bail!("{tool} disconnected before answering"),
            Err(_) => {
                pending.lock().unwrap().remove(&id);
                bail!("{tool} did not answer within {} seconds", timeout.as_secs());
            }
        };
        if res.ok {
            Ok(res.result.unwrap_or(serde_json::Value::Null))
        } else {
            Err(anyhow!(res.error.unwrap_or_else(|| format!("{tool} could not run {command}"))))
        }
    }
}

/// Read one line of at most `most` bytes; None when the peer closed.
async fn read_line<R: tokio::io::AsyncBufRead + Unpin>(reader: &mut R, most: usize) -> Result<Option<String>> {
    let mut buf = Vec::new();
    loop {
        let available = reader.fill_buf().await?;
        if available.is_empty() {
            return Ok(if buf.is_empty() { None } else { Some(String::from_utf8_lossy(&buf).into_owned()) });
        }
        if let Some(pos) = available.iter().position(|&b| b == b'\n') {
            buf.extend_from_slice(&available[..pos]);
            reader.consume(pos + 1);
            return Ok(Some(String::from_utf8_lossy(&buf).into_owned()));
        }
        let n = available.len();
        buf.extend_from_slice(available);
        reader.consume(n);
        anyhow::ensure!(buf.len() <= most, "line longer than {} KB", most / 1024);
    }
}

fn now_secs() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// What an add-on sends as its nonce: a random number in hex. Nothing else is
/// signed, or a program could have the hub sign the answer to its own question.
fn is_nonce(s: &str) -> bool {
    s.len() == 32 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

/// HMAC-SHA256 of a text, in hex.
pub fn proof_of(key: &str, nonce: &str) -> String {
    use hmac::Mac;
    let mut mac = hmac::Hmac::<sha2::Sha256>::new_from_slice(key.as_bytes()).expect("any key length works");
    mac.update(nonce.as_bytes());
    mac.finalize().into_bytes().iter().map(|b| format!("{b:02x}")).collect()
}

/// Handle one TCP connection: handshake, then JSON lines in both directions.
async fn handle_connection(
    stream: tokio::net::TcpStream,
    addr: SocketAddr,
    shared: Arc<Shared>,
) -> Result<()> {
    // Without this the system may hold a short line back for up to 200 ms.
    stream.set_nodelay(true)?;
    let (read_half, mut write_half) = stream.into_split();
    let mut reader = BufReader::with_capacity(64 * 1024, read_half);

    // The first line must be a handshake.
    let line = tokio::time::timeout(Duration::from_secs(HELLO_SECS), read_line(&mut reader, MAX_HELLO_BYTES)).await??.context("peer closed before handshake")?;
    let handshake: Handshake = serde_json::from_str(&line).context("first line is not a handshake")?;
    anyhow::ensure!(handshake.listen, "{addr} takes no requests");

    let send_now = |resp: BridgeResponse| serde_json::to_string(&resp).map(|s| s + "\n");
    if handshake.bridge_version != SCHEMA_VERSION {
        let msg = format!("unsupported bridge version {}; expected {}", handshake.bridge_version, SCHEMA_VERSION);
        let _ = write_half.write_all(send_now(BridgeResponse { id: String::new(), ok: false, result: None, error: Some(msg) })?.as_bytes()).await;
        bail!("unsupported bridge version from {addr}");
    }

    let challenge = Uuid::new_v4().simple().to_string();
    let proof = handshake.nonce.as_deref().filter(|n| is_nonce(n)).and_then(|n| shared.key.lock().unwrap().as_deref().map(|k| proof_of(k, n)));
    let hello = BridgeResponse { id: String::new(), ok: true, result: Some(serde_json::json!({ "proof": proof, "challenge": challenge })), error: None };
    write_half.write_all(send_now(hello)?.as_bytes()).await?;
    let tool = handshake.tool.clone();

    // Any program can say it is Blender. Until it answers the challenge it is
    // nobody: it is asked nothing, and it can't keep its place. A hub on its
    // own has no key to ask for.
    let good = shared.key.lock().unwrap().as_deref().map(|k| proof_of(k, &format!("addon:{tool}:{challenge}")));
    if let Some(good) = good {
        let line = tokio::time::timeout(Duration::from_secs(HELLO_SECS), read_line(&mut reader, MAX_HELLO_BYTES)).await;
        let proof: Option<BridgeResponse> = line.ok().and_then(|l| l.ok().flatten()).and_then(|l| serde_json::from_str(&l).ok());
        let proven = proof.and_then(|p| p.result).is_some_and(|r| r["proof"].as_str() == Some(&good));
        let mut keyless = shared.keyless.lock().unwrap();
        if !proven {
            if keyless.len() < MAX_KEYLESS {
                keyless.insert(tool.clone());
            }
            bail!("{addr} didn't show Taricha's key");
        }
        keyless.remove(&tool);
    }
    info!(addr = ?addr, tool = %tool, "bridge-hub handshake done");

    // Every line out goes through one writer task, so requests never interleave.
    let (out_tx, mut out_rx) = mpsc::unbounded_channel::<String>();
    let writer = tokio::spawn(async move {
        while let Some(mut line) = out_rx.recv().await {
            line.push('\n');
            if write_half.write_all(line.as_bytes()).await.is_err() {
                break;
            }
        }
    });

    let pending: Pending = Arc::new(Mutex::new(HashMap::new()));
    let conn = shared.next_conn.fetch_add(1, Ordering::Relaxed);
    let info = LiveTool { tool: tool.clone(), tool_version: handshake.tool_version.clone(), since: now_secs(), conn };
    let link = Link { info: info.clone(), conn, out: out_tx.clone(), pending: pending.clone() };
    let first = {
        let mut links = shared.links.lock().unwrap();
        let list = links.entry(tool.clone()).or_default();
        list.push(link);
        list.len() == 1
    };
    if first {
        shared.emit(HubEvent::Linked(info));
    }

    let result: Result<()> = async {
        while let Some(line) = read_line(&mut reader, MAX_LINE_BYTES).await? {
            let line = line.trim();
            if line.is_empty() {
                continue;
            }
            let value: serde_json::Value = serde_json::from_str(line).context("it sent something that is no JSON")?;
            // An answer to a request Taricha sent on this link.
            if let Ok(resp) = serde_json::from_value::<BridgeResponse>(value) {
                if let Some(tx) = pending.lock().unwrap().remove(&resp.id) {
                    let _ = tx.send(resp);
                }
            }
        }
        Ok(())
    }
    .await;

    let (was_first, next) = {
        let mut links = shared.links.lock().unwrap();
        let list = links.entry(tool.clone()).or_default();
        let was_first = list.first().is_some_and(|l| l.conn == conn);
        list.retain(|l| l.conn != conn);
        let next = list.first().map(|l| l.info.clone());
        if list.is_empty() {
            links.remove(&tool);
        }
        (was_first, next)
    };
    if was_first {
        shared.emit(HubEvent::Unlinked(tool));
        if let Some(info) = next {
            shared.emit(HubEvent::Linked(info));
        }
    }
    // Requests still waiting get an error instead of hanging.
    pending.lock().unwrap().clear();
    drop(out_tx);
    let _ = writer.await;
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::AsyncBufReadExt;

    #[tokio::test]
    async fn refuses_a_non_loopback_address() {
        let hub = BridgeHub::new("0.0.0.0:0");
        let handle = hub.handle();
        assert!(hub.run().await.is_err());
        assert!(!handle.status().running);
        assert!(handle.status().error.unwrap().contains("only listens on this computer"));
    }

    /// The same app opened twice: the first keeps the link, and the second
    /// takes over when the first closes.
    #[tokio::test]
    async fn second_window_takes_over() {
        let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        let hub = BridgeHub::new(&format!("127.0.0.1:{port}"));
        let handle = hub.handle();
        tokio::spawn(hub.run());
        tokio::time::sleep(Duration::from_millis(100)).await;
        let mut open = Vec::new();
        for v in ["1", "2"] {
            let mut s = tokio::net::TcpStream::connect(("127.0.0.1", port)).await.unwrap();
            let hello = format!("{{\"tool\":\"blender\",\"tool_version\":\"{v}\",\"bridge_version\":\"1\",\"session_token\":null,\"listen\":true}}\n");
            s.write_all(hello.as_bytes()).await.unwrap();
            tokio::time::sleep(Duration::from_millis(100)).await;
            open.push(s);
        }
        assert_eq!(handle.live("blender").unwrap().tool_version, "1");
        assert_eq!(handle.live_tools().len(), 1);
        drop(open.remove(0));
        tokio::time::sleep(Duration::from_millis(100)).await;
        assert_eq!(handle.live("blender").unwrap().tool_version, "2");
        drop(open);
        tokio::time::sleep(Duration::from_millis(100)).await;
        assert!(handle.live("blender").is_none());
    }

    /// A fake adapter opens a live link; Taricha asks it something, it
    /// answers; closing the socket ends the link.
    #[tokio::test]
    async fn live_link_round_trip() {
        let port = {
            let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            l.local_addr().unwrap().port()
        };
        let hub = BridgeHub::new(&format!("127.0.0.1:{port}"));
        let handle = hub.handle();
        let events = Arc::new(Mutex::new(Vec::<String>::new()));
        let ev = events.clone();
        handle.on_event(move |e| {
            ev.lock().unwrap().push(match e {
                HubEvent::Linked(t) => format!("linked {}", t.tool),
                HubEvent::Unlinked(t) => format!("unlinked {t}"),
                HubEvent::Started(_) => "started".into(),
                HubEvent::Failed(_) => "failed".into(),
            })
        });
        tokio::spawn(hub.run());
        tokio::time::sleep(Duration::from_millis(100)).await;

        let stream = tokio::net::TcpStream::connect(("127.0.0.1", port)).await.unwrap();
        let (r, mut w) = tokio::io::split(stream);
        let mut lines = tokio::io::BufReader::new(r).lines();
        w.write_all(b"{\"tool\":\"blender\",\"tool_version\":\"5.3\",\"bridge_version\":\"1\",\"session_token\":null,\"listen\":true}\n").await.unwrap();
        let hello: BridgeResponse = serde_json::from_str(&lines.next_line().await.unwrap().unwrap()).unwrap();
        assert!(hello.ok);
        tokio::time::sleep(Duration::from_millis(50)).await;
        assert_eq!(handle.live("blender").unwrap().tool_version, "5.3");

        // The fake adapter answers one request.
        let adapter = tokio::spawn(async move {
            let req: BridgeMessage = serde_json::from_str(&lines.next_line().await.unwrap().unwrap()).unwrap();
            assert_eq!(req.command, "get_state");
            let resp = BridgeResponse { id: req.id, ok: true, result: Some(serde_json::json!({ "scene": "Scene" })), error: None };
            w.write_all((serde_json::to_string(&resp).unwrap() + "\n").as_bytes()).await.unwrap();
        });
        let state = handle.call("blender", "get_state", serde_json::json!({}), Duration::from_secs(5)).await.unwrap();
        assert_eq!(state["scene"], "Scene");
        adapter.await.unwrap();
        tokio::time::sleep(Duration::from_millis(100)).await;

        assert!(handle.live("blender").is_none());
        assert!(handle.call("blender", "get_state", serde_json::json!({}), Duration::from_secs(1)).await.is_err());
        let ev = events.lock().unwrap().clone();
        assert_eq!(ev, vec!["started", "linked blender", "unlinked blender"]);
    }
}
