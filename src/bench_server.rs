//! A small web server that lets a phone or tablet on the same network follow
//! the Cutting Assistant. It serves one page and a JSON plan. Data requests
//! need the pairing key from the QR code; the page itself holds no data.
//! Phones may only step through playback (see `gemcraft::bench::Command`).
use gemcraft::bench::{Command, parse_command};
use std::{
    collections::{HashMap, VecDeque},
    io::{BufRead, BufReader, Read, Write},
    net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener, TcpStream, UdpSocket},
    sync::{
        Arc, Condvar, Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    time::{Duration, Instant},
};

const PAGE: &str = include_str!("bench_page.html");
/// Ports tried first, so a phone's saved link usually keeps working.
const PORTS: std::ops::RangeInclusive<u16> = 8765..=8774;
const MAX_CONNECTIONS: usize = 24;
const LONG_POLL: Duration = Duration::from_secs(20);

#[derive(Default)]
struct Shared {
    plan: Arc<String>,
    plan_id: String,
    position: String,
    version: u64,
    commands: VecDeque<Command>,
    devices: HashMap<IpAddr, Instant>,
}
type State = Arc<(Mutex<Shared>, Condvar)>;

pub struct BenchServer {
    state: State,
    stop: Arc<AtomicBool>,
    address: SocketAddr,
    /// The link to open on the phone, including the pairing key.
    pub link: String,
}
impl BenchServer {
    /// Start listening. `everywhere` listens on the local network; otherwise
    /// only on this PC (used by tests, so no firewall prompt appears).
    pub fn start(
        key: String,
        everywhere: bool,
        wake: Option<eframe::egui::Context>,
    ) -> std::io::Result<Self> {
        let bind = if everywhere {
            Ipv4Addr::UNSPECIFIED
        } else {
            Ipv4Addr::LOCALHOST
        };
        let listener = PORTS
            .map(|port| TcpListener::bind((bind, port)))
            .find_map(Result::ok)
            .map_or_else(|| TcpListener::bind((bind, 0)), Ok)?;
        let port = listener.local_addr()?.port();
        let host = if everywhere {
            network_address().unwrap_or(IpAddr::V4(Ipv4Addr::LOCALHOST))
        } else {
            IpAddr::V4(Ipv4Addr::LOCALHOST)
        };
        let address = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), port);
        let link = format!("http://{host}:{port}/#k={key}");
        let state: State = Arc::default();
        let stop = Arc::new(AtomicBool::new(false));
        let (thread_state, thread_stop) = (state.clone(), stop.clone());
        let active = Arc::new(AtomicUsize::new(0));
        std::thread::Builder::new()
            .name("bench-companion".into())
            .spawn(move || {
                for stream in listener.incoming() {
                    if thread_stop.load(Ordering::SeqCst) {
                        break;
                    }
                    let Ok(stream) = stream else { continue };
                    if active.load(Ordering::SeqCst) >= MAX_CONNECTIONS {
                        let _ = respond(&stream, 503, "text/plain", b"Busy");
                        continue;
                    }
                    active.fetch_add(1, Ordering::SeqCst);
                    let (state, key, wake, active, stop) = (
                        thread_state.clone(),
                        key.clone(),
                        wake.clone(),
                        active.clone(),
                        thread_stop.clone(),
                    );
                    let _ = std::thread::Builder::new()
                        .name("bench-request".into())
                        .spawn(move || {
                            let _ = handle(stream, &state, &key, wake.as_ref(), &stop);
                            active.fetch_sub(1, Ordering::SeqCst);
                        });
                }
            })?;
        Ok(Self {
            state,
            stop,
            address,
            link,
        })
    }
    /// Replace the plan when the design or instruction order changes.
    pub fn publish_plan(&self, id: String, plan: String) {
        let (lock, changed) = &*self.state;
        let mut shared = lock.lock().unwrap();
        shared.plan = Arc::new(plan);
        shared.plan_id = id;
        shared.version += 1;
        changed.notify_all();
    }
    pub fn publish_position(&self, position: String) {
        let (lock, changed) = &*self.state;
        let mut shared = lock.lock().unwrap();
        if shared.position != position {
            shared.position = position;
            shared.version += 1;
            changed.notify_all();
        }
    }
    pub fn take_commands(&self) -> Vec<Command> {
        self.state.0.lock().unwrap().commands.drain(..).collect()
    }
    /// Phones or tablets heard from in the last 30 seconds.
    pub fn devices(&self) -> usize {
        let shared = self.state.0.lock().unwrap();
        shared
            .devices
            .values()
            .filter(|seen| seen.elapsed() < Duration::from_secs(30))
            .count()
    }
    #[cfg(test)]
    pub fn local_address(&self) -> SocketAddr {
        self.address
    }
}
impl Drop for BenchServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        self.state.1.notify_all();
        // Wake the accept loop so its thread ends.
        let _ = TcpStream::connect_timeout(&self.address, Duration::from_millis(200));
    }
}

/// This PC's address on the local network: the one its default route uses.
/// Connecting a UDP socket only picks a route; no packet is sent.
fn network_address() -> Option<IpAddr> {
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).ok()?;
    socket.connect(("192.0.2.1", 9)).ok()?;
    let ip = socket.local_addr().ok()?.ip();
    (!ip.is_unspecified() && !ip.is_loopback()).then_some(ip)
}

/// A new random pairing key: 20 characters, about 100 bits.
pub fn new_key() -> String {
    const ALPHABET: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";
    let mut bytes = [0u8; 20];
    random_bytes(&mut bytes);
    bytes
        .iter()
        .map(|b| ALPHABET[(*b & 31) as usize] as char)
        .collect()
}
#[cfg(windows)]
fn random_bytes(buffer: &mut [u8]) {
    use windows_sys::Win32::Security::Cryptography::{
        BCRYPT_USE_SYSTEM_PREFERRED_RNG, BCryptGenRandom,
    };
    let status = unsafe {
        BCryptGenRandom(
            std::ptr::null_mut(),
            buffer.as_mut_ptr(),
            buffer.len() as u32,
            BCRYPT_USE_SYSTEM_PREFERRED_RNG,
        )
    };
    assert_eq!(status, 0, "The system random number generator failed.");
}
#[cfg(not(windows))]
fn random_bytes(buffer: &mut [u8]) {
    std::fs::File::open("/dev/urandom")
        .and_then(|mut f| f.read_exact(buffer))
        .expect("The system random number generator failed.");
}

fn same_key(given: &str, key: &str) -> bool {
    given.len() == key.len()
        && given
            .bytes()
            .zip(key.bytes())
            .fold(0u8, |acc, (a, b)| acc | (a ^ b))
            == 0
}

fn handle(
    stream: TcpStream,
    state: &State,
    key: &str,
    wake: Option<&eframe::egui::Context>,
    stop: &AtomicBool,
) -> std::io::Result<()> {
    stream.set_read_timeout(Some(Duration::from_secs(10)))?;
    let peer = stream.peer_addr()?.ip();
    let mut reader = BufReader::new(stream.try_clone()?);
    let mut line = String::new();
    reader.by_ref().take(2048).read_line(&mut line)?;
    let mut parts = line.split_whitespace();
    let (method, target) = (parts.next().unwrap_or(""), parts.next().unwrap_or(""));
    let mut length = 0usize;
    let mut given = String::new();
    let mut host = String::new();
    let mut header_bytes = 0;
    loop {
        let mut header = String::new();
        let n = reader.by_ref().take(4096).read_line(&mut header)?;
        header_bytes += n;
        if n == 0 || header.trim().is_empty() || header_bytes > 16 * 1024 {
            break;
        }
        if let Some((name, value)) = header.split_once(':') {
            match name.trim().to_ascii_lowercase().as_str() {
                "content-length" => length = value.trim().parse().unwrap_or(0),
                "x-bench-key" => given = value.trim().to_string(),
                "host" => host = value.trim().to_string(),
                _ => {}
            }
        }
    }
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    // Phones reach this PC by its IP address. A request under a domain name
    // may be DNS rebinding from a web page, so it gets nothing.
    if !plain_host(&host) {
        return respond(&stream, 421, "text/plain", b"Use this PC's address");
    }
    if method == "GET" && (path == "/" || path == "/index.html") {
        return respond(&stream, 200, "text/html; charset=utf-8", PAGE.as_bytes());
    }
    if !path.starts_with("/api/") {
        return respond(&stream, 404, "text/plain", b"Not found");
    }
    if !same_key(&given, key) {
        return respond(&stream, 401, "text/plain", b"Pairing key needed");
    }
    state.0.lock().unwrap().devices.insert(peer, Instant::now());
    match (method, path) {
        ("GET", "/api/plan") => {
            let plan = state.0.lock().unwrap().plan.clone();
            respond(&stream, 200, "application/json", plan.as_bytes())
        }
        ("GET", "/api/state") => {
            let since: Option<u64> = query
                .split('&')
                .find_map(|p| p.strip_prefix("since="))
                .and_then(|v| v.parse().ok());
            let (lock, changed) = &**state;
            let mut shared = lock.lock().unwrap();
            let deadline = Instant::now() + LONG_POLL;
            while since == Some(shared.version) && !stop.load(Ordering::SeqCst) {
                let left = deadline.saturating_duration_since(Instant::now());
                if left.is_zero() {
                    break;
                }
                shared = changed.wait_timeout(shared, left).unwrap().0;
            }
            let body = format!(
                r#"{{"version":{},"plan":"{}","position":{}}}"#,
                shared.version,
                shared.plan_id,
                if shared.position.is_empty() {
                    "null"
                } else {
                    &shared.position
                }
            );
            drop(shared);
            respond(&stream, 200, "application/json", body.as_bytes())
        }
        ("POST", "/api/command") if length <= 256 => {
            let mut body = vec![0u8; length];
            reader.read_exact(&mut body)?;
            let Some(command) = std::str::from_utf8(&body).ok().and_then(parse_command) else {
                return respond(&stream, 400, "text/plain", b"Unknown command");
            };
            state.0.lock().unwrap().commands.push_back(command);
            if let Some(ctx) = wake {
                ctx.request_repaint();
            }
            respond(&stream, 204, "text/plain", b"")
        }
        _ => respond(&stream, 404, "text/plain", b"Not found"),
    }
}

/// "192.168.1.5:8765", "[fe80::1]:8765" or "localhost:8765".
fn plain_host(host: &str) -> bool {
    let name = if let Some(rest) = host.strip_prefix('[') {
        match rest.split_once(']') {
            Some((ip, port)) if port.is_empty() || port.starts_with(':') => {
                return ip.parse::<std::net::Ipv6Addr>().is_ok()
                    && port
                        .trim_start_matches(':')
                        .bytes()
                        .all(|b| b.is_ascii_digit());
            }
            _ => return false,
        }
    } else {
        let (name, port) = host.split_once(':').unwrap_or((host, ""));
        if !port.bytes().all(|b| b.is_ascii_digit()) {
            return false;
        }
        name
    };
    name.parse::<Ipv4Addr>().is_ok() || name.eq_ignore_ascii_case("localhost")
}

fn respond(mut stream: &TcpStream, status: u16, kind: &str, body: &[u8]) -> std::io::Result<()> {
    let reason = match status {
        200 => "OK",
        204 => "No Content",
        400 => "Bad Request",
        421 => "Misdirected Request",
        401 => "Unauthorized",
        503 => "Service Unavailable",
        _ => "Not Found",
    };
    write!(
        stream,
        "HTTP/1.1 {status} {reason}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\n\
         Cache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\n\
         Referrer-Policy: no-referrer\r\nX-Frame-Options: DENY\r\n\
         Content-Security-Policy: default-src 'none'; script-src 'unsafe-inline'; \
         style-src 'unsafe-inline'; media-src data:; connect-src 'self'; \
         frame-ancestors 'none'; base-uri 'none'; form-action 'none'\r\n\
         Connection: close\r\n\r\n",
        body.len()
    )?;
    stream.write_all(body)?;
    stream.flush()
}

#[cfg(test)]
mod tests {
    use super::*;
    fn request(address: SocketAddr, text: &str) -> String {
        let mut stream = TcpStream::connect(address).unwrap();
        stream.write_all(text.as_bytes()).unwrap();
        let mut out = String::new();
        stream.read_to_string(&mut out).unwrap();
        out
    }
    #[test]
    fn pairing_key_guards_data_and_phones_can_only_step_playback() {
        let key = new_key();
        assert_eq!(key.len(), 20);
        assert_ne!(key, new_key());
        let server = BenchServer::start(key.clone(), false, None).unwrap();
        let at = server.local_address();
        assert!(server.link.starts_with("http://127.0.0.1:"));
        assert!(server.link.ends_with(&format!("/#k={key}")));
        server.publish_plan("7".into(), r#"{"total":3}"#.into());
        server.publish_position(r#"{"kind":"begin","count":0}"#.into());
        let page = request(at, "GET / HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n");
        assert!(page.starts_with("HTTP/1.1 200") && page.contains("<html"));
        let denied = request(at, "GET /api/plan HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n");
        assert!(denied.starts_with("HTTP/1.1 401"), "{denied}");
        let wrong = request(
            at,
            "GET /api/plan HTTP/1.1\r\nHost: 127.0.0.1\r\nX-Bench-Key: AAAAAAAAAAAAAAAAAAAA\r\n\r\n",
        );
        assert!(wrong.starts_with("HTTP/1.1 401"));
        let plan = request(
            at,
            &format!("GET /api/plan HTTP/1.1\r\nHost: 127.0.0.1\r\nX-Bench-Key: {key}\r\n\r\n"),
        );
        assert!(plan.starts_with("HTTP/1.1 200") && plan.ends_with(r#"{"total":3}"#));
        let state = request(
            at,
            &format!("GET /api/state HTTP/1.1\r\nHost: 127.0.0.1\r\nx-bench-key: {key}\r\n\r\n"),
        );
        assert!(
            state.ends_with(r#"{"version":2,"plan":"7","position":{"kind":"begin","count":0}}"#),
            "{state}"
        );
        let ok = request(
            at,
            &format!(
                "POST /api/command HTTP/1.1\r\nHost: 127.0.0.1\r\nX-Bench-Key: {key}\r\nContent-Length: 10\r\n\r\nnext-facet"
            ),
        );
        assert!(ok.starts_with("HTTP/1.1 204"), "{ok}");
        let bad = request(
            at,
            &format!(
                "POST /api/command HTTP/1.1\r\nHost: 127.0.0.1\r\nX-Bench-Key: {key}\r\nContent-Length: 6\r\n\r\ndelete"
            ),
        );
        assert!(bad.starts_with("HTTP/1.1 400"));
        assert_eq!(
            server.take_commands(),
            [Command::Act(gemcraft::cutting_assistant::Action::NextFacet)]
        );
        assert_eq!(server.devices(), 1);
        // A waiting phone hears about a move at once.
        let waiting = std::thread::spawn({
            let key = key.clone();
            move || {
                request(
                    at,
                    &format!(
                        "GET /api/state?since=2 HTTP/1.1\r\nHost: 127.0.0.1\r\nX-Bench-Key: {key}\r\n\r\n"
                    ),
                )
            }
        });
        std::thread::sleep(Duration::from_millis(150));
        server.publish_position(r#"{"kind":"facet","count":1}"#.into());
        assert!(waiting.join().unwrap().contains(r#""version":3"#));
        let missing = request(at, "GET /secret HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n");
        // DNS rebinding: a domain name pointed at this PC gets nothing.
        let rebound = request(
            at,
            &format!(
                "GET /api/plan HTTP/1.1\r\nHost: evil.example:8765\r\nX-Bench-Key: {key}\r\n\r\n"
            ),
        );
        assert!(rebound.starts_with("HTTP/1.1 421"), "{rebound}");
        assert!(page.contains("frame-ancestors 'none'"));
        for host in [
            "192.168.1.5:8765",
            "localhost:8765",
            "[fe80::1]:8765",
            "10.0.0.2",
        ] {
            assert!(plain_host(host), "{host}");
        }
        for host in [
            "",
            "evil.example",
            "192.168.1.5.nip.io:8765",
            "[fe80::1]x",
            "1.2.3.4:80x",
        ] {
            assert!(!plain_host(host), "{host}");
        }
        assert!(missing.starts_with("HTTP/1.1 404"));
    }
}
