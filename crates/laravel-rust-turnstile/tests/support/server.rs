//! A local server that stands in for Cloudflare's `siteverify` endpoint.
//!
//! The package sends its request on an HTTP client of its own, which the framework's HTTP fake
//! cannot see. These tests give it a real server on loopback instead: scripted reply by reply, and
//! reading back every request that arrives.

use std::collections::VecDeque;
use std::io::{ErrorKind, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{Value, json};

/// How long a server holds a connection it was told to stall, and so outlives the attempt.
pub const LONG_HOLD: Duration = Duration::from_secs(8);

/// What the server answers one request with. The replies are used in order; a request that comes
/// after the last one gets a closed connection and no reply.
#[derive(Debug, Clone)]
pub enum Step {
    /// A reply with this status, these headers and this body.
    Reply {
        status: u16,
        headers: Vec<(&'static str, String)>,
        body: Vec<u8>,
    },
    /// The head of a reply that says 40 bytes follow, the first 13 of them, and then nothing
    /// until `hold` is over.
    Stall { hold: Duration },
    /// The start of a reply far over the size cap: `Content-Length` says 256 KiB, and as much
    /// arrives as is written at once. Then nothing until `hold` is over.
    Oversize { hold: Duration },
    /// A closed connection, with no reply.
    Drop,
}

impl Step {
    /// A reply with a status and a JSON body.
    pub fn json(status: u16, body: Value) -> Self {
        Self::Reply {
            status,
            headers: Vec::new(),
            body: body.to_string().into_bytes(),
        }
    }

    /// A reply with a status and a raw body.
    pub fn body(status: u16, body: impl Into<Vec<u8>>) -> Self {
        Self::Reply {
            status,
            headers: Vec::new(),
            body: body.into(),
        }
    }

    /// A reply with one more header.
    #[must_use]
    pub fn with_header(mut self, name: &'static str, value: impl Into<String>) -> Self {
        if let Self::Reply { headers, .. } = &mut self {
            headers.push((name, value.into()));
        }
        self
    }
}

/// One request the server got.
#[derive(Debug, Clone)]
pub struct Request {
    /// The method, such as `POST`.
    pub method: String,
    /// The path and the query, as the request line names them.
    pub target: String,
    /// The headers, their names in lowercase, in their order.
    pub headers: Vec<(String, String)>,
    /// The body.
    pub body: Vec<u8>,
}

impl Request {
    /// The first header with this name, without regard to the case of either.
    #[must_use]
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(seen, _)| seen.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }

    /// The form fields of the body, decoded, in their order.
    #[must_use]
    pub fn form(&self) -> Vec<(String, String)> {
        let text = String::from_utf8_lossy(&self.body);
        text.split('&')
            .filter(|pair| !pair.is_empty())
            .map(|pair| match pair.split_once('=') {
                Some((name, value)) => (decode(name), decode(value)),
                None => (decode(pair), String::new()),
            })
            .collect()
    }

    /// The value of one form field, or `None` when it was not sent.
    #[must_use]
    pub fn field(&self, name: &str) -> Option<String> {
        self.form()
            .into_iter()
            .find(|(seen, _)| seen == name)
            .map(|(_, value)| value)
    }

    /// The form fields as a JSON object, as a test reads one field.
    #[must_use]
    pub fn data(&self) -> Value {
        let mut object = serde_json::Map::new();
        for (name, value) in self.form() {
            object.insert(name, Value::String(value));
        }
        Value::Object(object)
    }
}

/// `application/x-www-form-urlencoded` decoding: `+` is a space, and `%XX` a byte.
fn decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        let escaped = bytes[index] == b'%'
            && index + 2 < bytes.len()
            && bytes[index + 1].is_ascii_hexdigit()
            && bytes[index + 2].is_ascii_hexdigit();
        if escaped {
            let digit = |byte: u8| (byte as char).to_digit(16).expect("a hexadecimal digit");
            out.push((digit(bytes[index + 1]) * 16 + digit(bytes[index + 2])) as u8);
            index += 3;
        } else {
            out.push(if bytes[index] == b'+' { b' ' } else { bytes[index] });
            index += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// The server, on a loopback port, until it is dropped.
pub struct Server {
    endpoint: String,
    address: String,
    state: Arc<State>,
    acceptor: Option<std::thread::JoinHandle<()>>,
}

struct State {
    replies: Mutex<VecDeque<Step>>,
    requests: Mutex<Vec<Request>>,
    stop: AtomicBool,
}

impl Server {
    /// Starts a server that answers with `replies`, one per request.
    #[must_use]
    pub fn start(replies: Vec<Step>) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").expect("a loopback port");
        let address = listener.local_addr().expect("an address").to_string();
        let state = Arc::new(State {
            replies: Mutex::new(replies.into()),
            requests: Mutex::new(Vec::new()),
            stop: AtomicBool::new(false),
        });
        let shared = Arc::clone(&state);
        let acceptor = std::thread::spawn(move || {
            listener.set_nonblocking(true).expect("a non-blocking listener");
            while !shared.stop.load(Ordering::Acquire) {
                match listener.accept() {
                    Ok((stream, _)) => {
                        let state = Arc::clone(&shared);
                        std::thread::spawn(move || answer(stream, state));
                    }
                    Err(error) if error.kind() == ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(2));
                    }
                    Err(error) => panic!("the listener failed: {error}"),
                }
            }
        });
        Self {
            endpoint: format!("http://{address}/siteverify"),
            address,
            state,
            acceptor: Some(acceptor),
        }
    }

    /// The `TURNSTILE_ENDPOINT` that sends the verification here.
    #[must_use]
    pub fn endpoint(&self) -> &str {
        &self.endpoint
    }

    /// `host:port`, for a redirect target or a proxy setting.
    #[must_use]
    pub fn address(&self) -> &str {
        &self.address
    }

    /// The requests that arrived, in their order.
    #[must_use]
    pub fn sent(&self) -> Vec<Request> {
        self.state.requests.lock().expect("the request list").clone()
    }
}

impl Server {
    /// Panics unless exactly `count` requests arrived.
    #[track_caller]
    pub fn assert_sent_count(&self, count: usize) {
        let sent = self.sent();
        assert_eq!(
            sent.len(),
            count,
            "expected {count} request(s), got {}",
            sent.len()
        );
    }

    /// Panics unless no request arrived.
    #[track_caller]
    pub fn assert_nothing_sent(&self) {
        self.assert_sent_count(0);
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.state.stop.store(true, Ordering::Release);
        if let Some(acceptor) = self.acceptor.take() {
            acceptor.join().expect("the acceptor ends");
        }
    }
}

impl std::fmt::Debug for Server {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Server")
            .field("address", &self.address)
            .field("requests", &self.sent().len())
            .finish()
    }
}

/// Answers one connection. The request is recorded before anything is answered, so a count read
/// after a verification has returned is final.
fn answer(mut stream: TcpStream, state: Arc<State>) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(10)));
    let Some(request) = read_request(&mut stream) else {
        // The client gave up before its request was whole.
        return;
    };
    state.requests.lock().expect("the request list").push(request);
    let reply = state.replies.lock().expect("the replies").pop_front();
    match reply {
        Some(Step::Reply {
            status,
            headers,
            body,
        }) => {
            let mut head = format!("HTTP/1.1 {status} X\r\n");
            for (name, value) in &headers {
                head.push_str(name);
                head.push_str(": ");
                head.push_str(value);
                head.push_str("\r\n");
            }
            // A test that gives its own length, such as one for a truncated reply, is obeyed.
            let length_given = headers
                .iter()
                .any(|(name, _)| name.eq_ignore_ascii_case("content-length"));
            if !length_given {
                head.push_str(&format!("Content-Length: {}\r\n", body.len()));
            }
            head.push_str("Connection: close\r\n\r\n");
            let _ = stream.write_all(head.as_bytes());
            let _ = stream.write_all(&body);
        }
        Some(Step::Stall { hold }) => {
            let _ = stream.write_all(
                b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 40\r\nConnection: close\r\n\r\n{\"success\":tr",
            );
            let _ = stream.flush();
            std::thread::sleep(hold);
        }
        Some(Step::Oversize { hold }) => {
            let _ = stream.write_all(
                b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 262144\r\nConnection: close\r\n\r\n{\"success\":true,\"error-codes\":[],\"padding\":\"",
            );
            // Well over the cap, and far short of the length announced, so the rest never comes.
            let chunk = vec![b'x'; 8192];
            for _ in 0..10 {
                let _ = stream.write_all(&chunk);
            }
            std::thread::sleep(hold);
        }
        Some(Step::Drop) | None => {}
    }
}

/// Reads one request: its head, then as much of its body as `Content-Length` names.
fn read_request(stream: &mut TcpStream) -> Option<Request> {
    let mut bytes = Vec::new();
    let mut buffer = [0u8; 4096];
    let head_end = loop {
        if let Some(at) = find(&bytes, b"\r\n\r\n") {
            break at + 4;
        }
        let read = stream.read(&mut buffer).ok()?;
        if read == 0 {
            return None;
        }
        bytes.extend_from_slice(&buffer[..read]);
        if bytes.len() > 64 * 1024 {
            return None;
        }
    };
    let head = String::from_utf8_lossy(&bytes[..head_end]).into_owned();
    let mut lines = head.split("\r\n");
    let request_line = lines.next()?;
    let mut parts = request_line.split(' ');
    let method = parts.next()?.to_owned();
    let target = parts.next()?.to_owned();
    let headers: Vec<(String, String)> = lines
        .filter(|line| !line.is_empty())
        .filter_map(|line| line.split_once(':'))
        .map(|(name, value)| (name.to_ascii_lowercase(), value.trim().to_owned()))
        .collect();
    let length = headers
        .iter()
        .find(|(name, _)| name == "content-length")
        .and_then(|(_, value)| value.parse::<usize>().ok())
        .unwrap_or(0);
    let mut body = bytes[head_end..].to_vec();
    while body.len() < length {
        let read = stream.read(&mut buffer).ok()?;
        if read == 0 {
            break;
        }
        body.extend_from_slice(&buffer[..read]);
    }
    Some(Request {
        method,
        target,
        headers,
        body,
    })
}

/// Where `needle` starts in `haystack`.
fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).position(|window| window == needle)
}

/// A reply that passes the token.
pub fn pass() -> Step {
    Step::json(200, json!({ "success": true, "error-codes": [] }))
}

/// A reply that fails the token with `code`.
pub fn fail(code: &str) -> Step {
    Step::json(200, json!({ "success": false, "error-codes": [code] }))
}
