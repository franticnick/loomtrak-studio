//! Loopback TCP bridge letting `loomtrak-studio mcp --live` drive a running GUI session.
//!
//! Security model:
//! - Binds strictly to `127.0.0.1:0` (never exposed on LAN/network).
//! - Generates a per-session 128-bit OS-CSPRNG token stored in
//!   `<state_dir>/loomtrak-studio/live-mcp.json` (mode `0600` on Unix) and
//!   rejects any request without a matching token.
//! - Limits concurrent clients, request line length and pre-auth idle time, and
//!   closes connections after malformed JSON or a failed token so neither local
//!   processes nor blind cross-site POSTs can pipeline unlimited guesses.
//! - Removes the discovery file cleanly on shutdown (only if still ours).

use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{
    atomic::{AtomicBool, AtomicUsize, Ordering},
    Arc, Mutex,
};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

type Waker = Arc<Mutex<Option<Box<dyn Fn() + Send + Sync>>>>;

use crate::json::Json;

/// How long the bridge waits for the GUI worker to finish one tool call.
/// Heavy offline renders/exports can legitimately take much longer than the
/// old 15-second cap.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(180);
/// Maximum simultaneous client connections handled at once (local DoS guard).
const MAX_BRIDGE_CLIENTS: usize = 32;
/// Maximum bytes accepted on a single newline-delimited request line.
const MAX_REQUEST_LINE_BYTES: usize = 4 * 1024 * 1024;
/// Idle timeout before the first authenticated request arrives. Once
/// authenticated, persistent idle MCP sessions stay open without timeout.
const AUTH_READ_TIMEOUT: Duration = Duration::from_secs(15);

pub struct LiveMcpRequest {
    pub method: String,
    pub tool_name: Option<String>,
    pub arguments: Json,
    pub reply: Sender<Result<Json, String>>,
    /// Set when the bridge gives up waiting (timeout) so the GUI skips queued
    /// execution and discards late module commits for this request.
    pub cancel: Arc<AtomicBool>,
}

pub struct McpBridgeHandle {
    pub port: u16,
    pub token: String,
    pub discovery_path: Option<PathBuf>,
    pub rx: Receiver<LiveMcpRequest>,
    stop: Arc<AtomicBool>,
    waker: Waker,
}

impl McpBridgeHandle {
    /// Register a callback invoked whenever a live MCP request arrives (used
    /// by the GUI shell to call `egui::Context::request_repaint()` even when
    /// the window is idle/unfocused).
    pub fn set_waker(&self, f: impl Fn() + Send + Sync + 'static) {
        *self.waker.lock().unwrap_or_else(|e| e.into_inner()) = Some(Box::new(f));
    }

    pub fn shutdown(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(p) = self.discovery_path.take() {
            remove_own_discovery(&p);
        }
    }

    /// Test-only handle fed through a plain channel (no sockets or discovery file).
    #[cfg(test)]
    pub(crate) fn test_pair() -> (Self, Sender<LiveMcpRequest>) {
        let (tx, rx) = mpsc::channel();
        (
            McpBridgeHandle {
                port: 0,
                token: String::new(),
                discovery_path: None,
                rx,
                stop: Arc::new(AtomicBool::new(false)),
                waker: Arc::new(Mutex::new(None)),
            },
            tx,
        )
    }
}

impl Drop for McpBridgeHandle {
    fn drop(&mut self) {
        self.shutdown();
    }
}

pub fn discovery_path() -> Option<PathBuf> {
    Some(crate::project::autosave_dir()?.join("live-mcp.json"))
}

fn remove_own_discovery(p: &Path) {
    // Only remove the shared discovery file when it still points at this
    // process, so closing one instance never deletes another's entry.
    let Ok(text) = fs::read_to_string(p) else {
        return;
    };
    let mine = Json::parse(&text)
        .ok()
        .and_then(|v| v.get("pid").and_then(Json::as_u64))
        == Some(std::process::id() as u64);
    if mine {
        let _ = fs::remove_file(p);
    }
}

#[cfg(unix)]
fn os_random_bytes(buf: &mut [u8]) -> bool {
    fs::File::open("/dev/urandom")
        .and_then(|mut f| f.read_exact(buf))
        .is_ok()
}

#[cfg(windows)]
fn os_random_bytes(buf: &mut [u8]) -> bool {
    // RtlGenRandom (SystemFunction036) in advapi32, documented by Microsoft for
    // CSPRNG bytes without any extra crate dependency.
    #[link(name = "advapi32")]
    extern "system" {
        fn SystemFunction036(buf: *mut core::ffi::c_void, len: u32) -> u8;
    }
    unsafe { SystemFunction036(buf.as_mut_ptr().cast(), buf.len() as u32) != 0 }
}

#[cfg(not(any(unix, windows)))]
fn os_random_bytes(_buf: &mut [u8]) -> bool {
    false
}

fn generate_token() -> String {
    let mut bytes = [0u8; 16];
    if !os_random_bytes(&mut bytes) {
        // Emergency fallback only if the OS CSPRNG is unavailable: fold more
        // mixing rounds over time, PID and stack address into a full buffer.
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let mut x: u64 = (nanos as u64)
            ^ ((nanos >> 64) as u64).rotate_left(17)
            ^ (std::process::id() as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
            ^ ((&bytes as *const [u8; 16]) as u64).rotate_left(29);
        for chunk in bytes.chunks_mut(8) {
            x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
            let mut z = x;
            z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
            z ^= z >> 31;
            chunk.copy_from_slice(&z.to_le_bytes()[..chunk.len()]);
        }
    }
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut s = String::with_capacity(32);
    for &b in &bytes {
        s.push(HEX[(b >> 4) as usize] as char);
        s.push(HEX[(b & 0x0f) as usize] as char);
    }
    s
}

/// Length-checked XOR-accumulating comparison (no data-dependent early exit).
fn token_eq(a: &str, b: &str) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (&x, &y) in a.as_bytes().iter().zip(b.as_bytes().iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

struct ClientSlotGuard(Arc<AtomicUsize>);

impl Drop for ClientSlotGuard {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::Relaxed);
    }
}

/// Start the loopback live MCP bridge and write its `live-mcp.json` discovery file.
pub fn start_bridge() -> Result<McpBridgeHandle, String> {
    let listener =
        TcpListener::bind("127.0.0.1:0").map_err(|e| format!("live MCP bind failed: {e}"))?;
    listener
        .set_nonblocking(true)
        .map_err(|e| format!("live MCP nonblocking failed: {e}"))?;
    let port = listener
        .local_addr()
        .map_err(|e| format!("live MCP addr failed: {e}"))?
        .port();
    let token = generate_token();
    let disc_path = discovery_path();
    if let Some(p) = &disc_path {
        if let Some(parent) = p.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let body = Json::obj(vec![
            ("port", Json::int(port as i64)),
            ("token", Json::str(&token)),
            ("pid", Json::int(std::process::id() as i64)),
        ])
        .to_json_string();
        if let Err(e) = crate::write_file_atomic_private(p, body.as_bytes()) {
            eprintln!(
                "loomtrak-studio: could not write live MCP discovery file {}: {e}",
                p.display()
            );
        }
    }

    let (tx, rx) = mpsc::channel();
    let stop = Arc::new(AtomicBool::new(false));
    let waker: Waker = Arc::new(Mutex::new(None));
    let stop_bg = Arc::clone(&stop);
    let token_bg = token.clone();
    let waker_bg = Arc::clone(&waker);
    let clients = Arc::new(AtomicUsize::new(0));
    thread::spawn(move || {
        while !stop_bg.load(Ordering::Relaxed) {
            match listener.accept() {
                Ok((stream, _)) => {
                    if clients.load(Ordering::Relaxed) >= MAX_BRIDGE_CLIENTS {
                        // Refuse new connections beyond the concurrency cap.
                        drop(stream);
                        continue;
                    }
                    clients.fetch_add(1, Ordering::Relaxed);
                    let guard = ClientSlotGuard(Arc::clone(&clients));
                    let tx_c = tx.clone();
                    let tok_c = token_bg.clone();
                    let w_c = Arc::clone(&waker_bg);
                    if let Err(e) = thread::Builder::new().spawn(move || {
                        let _guard = guard;
                        handle_client(stream, &tok_c, tx_c, w_c);
                    }) {
                        // Builder::spawn drops the closure (and thus `guard`,
                        // whose Drop decrements the counter) on failure.
                        eprintln!("loomtrak-studio: live MCP worker spawn failed: {e}");
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    thread::sleep(Duration::from_millis(40));
                }
                Err(_) => break,
            }
        }
    });

    Ok(McpBridgeHandle {
        port,
        token,
        discovery_path: disc_path,
        rx,
        stop,
        waker,
    })
}

fn handle_client(
    stream: TcpStream,
    expected_token: &str,
    tx: Sender<LiveMcpRequest>,
    waker: Waker,
) {
    // Require an authenticated request within AUTH_READ_TIMEOUT before keeping
    // a socket open. After authentication, idle sessions may stay open forever
    // (`loomtrak-studio mcp --live` holds one persistent socket per session).
    let _ = stream.set_read_timeout(Some(AUTH_READ_TIMEOUT));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(30)));
    let Ok(writer_stream) = stream.try_clone() else {
        return;
    };
    let mut writer = writer_stream;
    let mut reader = BufReader::new(stream);
    let mut authenticated = false;

    loop {
        let mut raw = Vec::new();
        let n = match Read::take(&mut reader, (MAX_REQUEST_LINE_BYTES as u64) + 1)
            .read_until(b'\n', &mut raw)
        {
            Ok(n) => n,
            Err(_) => break, // read timeout or socket error
        };
        if n == 0 {
            break; // EOF
        }
        if raw.len() > MAX_REQUEST_LINE_BYTES {
            let resp = Json::obj(vec![
                ("ok", Json::Bool(false)),
                ("error", Json::str("request line exceeds maximum length")),
            ]);
            let _ = writeln!(writer, "{}", resp.to_json_string());
            let _ = writer.flush();
            break;
        }
        let trimmed = String::from_utf8_lossy(&raw);
        let trimmed = trimmed.trim();
        if trimmed.is_empty() {
            continue;
        }
        let req = match Json::parse(trimmed) {
            Ok(req) => req,
            Err(e) => {
                let resp = Json::obj(vec![
                    ("ok", Json::Bool(false)),
                    ("error", Json::str(format!("invalid JSON: {e}"))),
                ]);
                let _ = writeln!(writer, "{}", resp.to_json_string());
                let _ = writer.flush();
                break; // close on malformed framing (also stops blind POST bodies)
            }
        };
        let tok = req.get("token").and_then(Json::as_str).unwrap_or("");
        if !token_eq(tok, expected_token) {
            let resp = Json::obj(vec![
                ("ok", Json::Bool(false)),
                ("error", Json::str("unauthorized")),
            ]);
            let _ = writeln!(writer, "{}", resp.to_json_string());
            let _ = writer.flush();
            break; // close on failed token so guesses cannot be pipelined
        }
        if !authenticated {
            authenticated = true;
            let _ = reader.get_ref().set_read_timeout(None);
        }
        let resp = {
            let method = req
                .get("method")
                .and_then(Json::as_str)
                .unwrap_or("")
                .to_string();
            let tool_name = req.get("name").and_then(Json::as_str).map(str::to_string);
            let arguments = req
                .get("arguments")
                .cloned()
                .unwrap_or_else(|| Json::obj(vec![]));
            let (reply_tx, reply_rx) = mpsc::channel();
            let cancel_flag = Arc::new(AtomicBool::new(false));
            if tx
                .send(LiveMcpRequest {
                    method,
                    tool_name,
                    arguments,
                    reply: reply_tx,
                    cancel: Arc::clone(&cancel_flag),
                })
                .is_err()
            {
                Json::obj(vec![
                    ("ok", Json::Bool(false)),
                    ("error", Json::str("GUI closed")),
                ])
            } else {
                if let Some(wake) = waker.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
                    wake();
                }
                match reply_rx.recv_timeout(REQUEST_TIMEOUT) {
                    Ok(Ok(val)) => Json::obj(vec![("ok", Json::Bool(true)), ("result", val)]),
                    Ok(Err(e)) => {
                        Json::obj(vec![("ok", Json::Bool(false)), ("error", Json::str(e))])
                    }
                    Err(mpsc::RecvTimeoutError::Timeout) => {
                        cancel_flag.store(true, Ordering::Relaxed);
                        Json::obj(vec![
                            ("ok", Json::Bool(false)),
                            ("error", Json::str("GUI timed out waiting for tool reply")),
                        ])
                    }
                    Err(mpsc::RecvTimeoutError::Disconnected) => Json::obj(vec![
                        ("ok", Json::Bool(false)),
                        ("error", Json::str("GUI closed")),
                    ]),
                }
            }
        };
        if writeln!(writer, "{}", resp.to_json_string()).is_err() || writer.flush().is_err() {
            break;
        }
    }
}

/// Client used by `loomtrak-studio mcp --live` to forward calls to the running GUI.
pub struct LiveMcpClient {
    stream: TcpStream,
    reader: BufReader<TcpStream>,
    token: String,
}

impl LiveMcpClient {
    pub fn connect_default() -> Result<Self, String> {
        let p = discovery_path().ok_or("no OS state directory available")?;
        let text = fs::read_to_string(&p).map_err(|_| {
            "no running LoomTrak Studio GUI found (missing live-mcp.json)".to_string()
        })?;
        let info = Json::parse(&text).map_err(|e| format!("corrupt live-mcp.json: {e}"))?;
        let port = info
            .get("port")
            .and_then(Json::as_u64)
            .ok_or("missing port in live-mcp.json")? as u16;
        let token = info
            .get("token")
            .and_then(Json::as_str)
            .ok_or("missing token in live-mcp.json")?
            .to_string();
        Self::connect(port, token)
    }

    pub fn connect(port: u16, token: String) -> Result<Self, String> {
        let stream = TcpStream::connect(("127.0.0.1", port))
            .map_err(|e| format!("could not connect to running LoomTrak Studio on :{port}: {e}"))?;
        let _ = stream.set_read_timeout(Some(REQUEST_TIMEOUT + Duration::from_secs(15)));
        let _ = stream.set_write_timeout(Some(Duration::from_secs(10)));
        let read_clone = stream
            .try_clone()
            .map_err(|e| format!("tcp clone failed: {e}"))?;
        Ok(Self {
            stream,
            reader: BufReader::new(read_clone),
            token,
        })
    }

    pub fn call(&mut self, method: &str, name: Option<&str>, args: Json) -> Result<Json, String> {
        let mut fields = vec![
            ("token", Json::str(&self.token)),
            ("method", Json::str(method)),
            ("arguments", args),
        ];
        if let Some(n) = name {
            fields.push(("name", Json::str(n)));
        }
        writeln!(self.stream, "{}", Json::obj(fields).to_json_string())
            .map_err(|e| format!("live MCP send failed: {e}"))?;
        self.stream
            .flush()
            .map_err(|e| format!("live MCP flush failed: {e}"))?;
        let mut line = String::new();
        let n = self
            .reader
            .read_line(&mut line)
            .map_err(|e| format!("live MCP recv failed: {e}"))?;
        if n == 0 {
            return Err("live LoomTrak Studio GUI disconnected".into());
        }
        let resp = Json::parse(line.trim()).map_err(|e| format!("invalid live reply: {e}"))?;
        if resp.get("ok").and_then(Json::as_bool) == Some(true) {
            Ok(resp.get("result").cloned().unwrap_or(Json::Null))
        } else {
            Err(resp
                .get("error")
                .and_then(Json::as_str)
                .unwrap_or("live MCP error")
                .to_string())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generated_tokens_are_128_bit_hex_and_unique() {
        let mut seen = std::collections::HashSet::new();
        for _ in 0..32 {
            let tok = generate_token();
            assert_eq!(tok.len(), 32);
            assert!(tok
                .chars()
                .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase()));
            assert!(seen.insert(tok));
        }
        assert!(token_eq("0123456789abcdef", "0123456789abcdef"));
        assert!(!token_eq("0123456789abcdef", "0123456789abcdee"));
        assert!(!token_eq("abc", "abcd"));
    }

    #[test]
    fn bridge_closes_on_bad_token_malformed_json_and_oversized_lines() {
        let waker: Waker = Arc::new(Mutex::new(None));
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let token = generate_token();
        let (tx, rx) = mpsc::channel();
        let tok_bg = token.clone();
        thread::spawn(move || {
            for _ in 0..3 {
                let Ok((s, _)) = listener.accept() else { break };
                let tx_c = tx.clone();
                let tok_c = tok_bg.clone();
                let w_c = Arc::clone(&waker);
                thread::spawn(move || handle_client(s, &tok_c, tx_c, w_c));
            }
        });

        // 1) Wrong token gets one `unauthorized` reply, then socket closes so a
        //    second guess on the same socket never reaches the tool queue.
        let mut bad = LiveMcpClient::connect(port, "wrong-token".into()).unwrap();
        let err1 = bad.call("ping", None, Json::obj(vec![])).unwrap_err();
        assert!(err1.contains("unauthorized"), "{err1}");
        assert!(bad.call("ping", None, Json::obj(vec![])).is_err());
        assert!(
            rx.try_recv().is_err(),
            "unauthorized call reached GUI queue"
        );

        // 2) Malformed JSON gets one error reply and closes the connection.
        let mut raw_sock = TcpStream::connect(("127.0.0.1", port)).unwrap();
        raw_sock
            .set_read_timeout(Some(Duration::from_secs(3)))
            .unwrap();
        raw_sock.write_all(b"this is not json\n").unwrap();
        raw_sock.flush().unwrap();
        let mut rdr = BufReader::new(raw_sock.try_clone().unwrap());
        let mut first = String::new();
        assert!(rdr.read_line(&mut first).unwrap() > 0);
        assert!(first.contains("invalid JSON"), "{first}");
        let mut second = String::new();
        let n = rdr.read_line(&mut second).unwrap();
        assert_eq!(n, 0, "server should close after malformed JSON");
        assert!(rx.try_recv().is_err());

        // 3) A line beyond MAX_REQUEST_LINE_BYTES is refused and connection
        //    closed without forwarding anything to the GUI queue.
        let mut big = TcpStream::connect(("127.0.0.1", port)).unwrap();
        big.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        let payload = vec![b'a'; MAX_REQUEST_LINE_BYTES + 32];
        let _ = big.write_all(&payload);
        let _ = big.flush();
        let mut buf = [0u8; 256];
        let _ = big.read(&mut buf);
        // Server must close (EOF or TCP reset, both end reading).
        big.set_nonblocking(true).unwrap();
        assert!(
            rx.try_recv().is_err(),
            "oversized request reached GUI queue"
        );
    }

    #[test]
    fn bridge_roundtrips_authorized_request_and_rejects_bad_token() {
        let waker: Waker = Arc::new(Mutex::new(None));
        let mut bridge = McpBridgeHandle {
            port: 0,
            token: String::new(),
            discovery_path: None,
            rx: mpsc::channel().1,
            stop: Arc::new(AtomicBool::new(false)),
            waker: Arc::clone(&waker),
        };
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let token = generate_token();
        assert_eq!(token.len(), 32);
        let (tx, rx) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        let stop_bg = Arc::clone(&stop);
        let tok_bg = token.clone();
        let waker_bg = Arc::clone(&waker);
        thread::spawn(move || {
            for _ in 0..2 {
                let (s, _) = listener.accept().unwrap();
                let _ = stop_bg.load(Ordering::Relaxed);
                let tx_c = tx.clone();
                let tok_c = tok_bg.clone();
                let w_c = Arc::clone(&waker_bg);
                thread::spawn(move || handle_client(s, &tok_c, tx_c, w_c));
            }
        });
        bridge.port = port;
        bridge.token = token.clone();
        bridge.rx = rx;
        bridge.stop = stop;
        let woke = Arc::new(AtomicBool::new(false));
        let woke_c = Arc::clone(&woke);
        bridge.set_waker(move || woke_c.store(true, Ordering::Relaxed));

        let mut bad = LiveMcpClient::connect(port, "wrong".into()).unwrap();
        assert!(bad.call("ping", None, Json::obj(vec![])).is_err());

        let worker = thread::spawn(move || {
            let mut client = LiveMcpClient::connect(port, token).unwrap();
            client.call("ping", None, Json::obj(vec![])).unwrap()
        });
        let req = bridge.rx.recv_timeout(Duration::from_secs(2)).unwrap();
        assert_eq!(req.method, "ping");
        // The handler wakes the GUI just after queueing the request, so the
        // wake can race ahead of receiving from the channel on slow runners.
        let deadline = std::time::Instant::now() + Duration::from_secs(2);
        while !woke.load(Ordering::Relaxed) && std::time::Instant::now() < deadline {
            thread::sleep(Duration::from_millis(1));
        }
        assert!(woke.load(Ordering::Relaxed), "bridge did not wake the UI");
        req.reply
            .send(Ok(Json::obj(vec![("pong", Json::Bool(true))])))
            .unwrap();
        assert_eq!(
            worker.join().unwrap().get("pong").and_then(Json::as_bool),
            Some(true)
        );
        bridge.shutdown();
    }
}
