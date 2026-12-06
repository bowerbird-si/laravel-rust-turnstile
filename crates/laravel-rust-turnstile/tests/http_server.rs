//! The HTTP path against a real local server: what the framework's fake cannot show.
//!
//! A stalled body, a truncated connection, a redirect, and a reply over the size cap. Each has to
//! end in a failure, within the configured time.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "a test that cannot start its server or application panics"
)]

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::time::{Duration, Instant};

use laravel::Application;
use laravel_rust_turnstile::{
    ErrorCode, SecretKey, SiteverifyRequest, TurnstileClient, TurnstileConfig, test_keys,
};

/// An application, for the context the HTTP client needs. It registers no provider: these tests
/// build their own client, and a provider would refuse to boot without keys.
fn application() -> Application {
    Application::configure()
        .replace_env(laravel::config::Env::from_iter([
            (
                "APP_KEY",
                "base64:AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8=".to_owned(),
            ),
            ("APP_ENV", "testing".to_owned()),
        ]))
        .create()
}

/// Verifies `tok` on `client`, inside an application.
async fn verify(client: TurnstileClient) -> laravel_rust_turnstile::SiteverifyResponse {
    application()
        .scope(async move || client.siteverify("tok").await)
        .await
}

/// What the server does with the one request it accepts.
enum Reply {
    /// Status and body, written whole.
    Whole(u16, &'static str),
    /// The headers, then the first chunk, then nothing until the client gives up.
    Stall,
    /// The headers, half the body, then a closed connection.
    Truncate,
    /// A redirect to `location`, which is not answered.
    Redirect(String),
    /// A well-formed success reply with `padding` bytes of filler, over the size cap.
    Oversized(usize),
}

/// Starts a server that accepts one connection and answers with `reply`. Returns its address and
/// the handle that tells when the client gave up.
fn server(reply: Reply) -> (String, std::thread::JoinHandle<Option<Duration>>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("a loopback port");
    let address = listener.local_addr().expect("an address").to_string();
    let handle = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().expect("the client connects");
        let started = Instant::now();
        let mut request = [0u8; 4096];
        let _ = stream.read(&mut request);
        match reply {
            Reply::Whole(status, body) => {
                let head = format!(
                    "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = stream.write_all(head.as_bytes());
                let _ = stream.write_all(body.as_bytes());
            }
            Reply::Stall => hold_open(stream, Duration::from_millis(1500)),
            Reply::Truncate => {
                let _ = stream.write_all(
                    b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 40\r\nConnection: close\r\n\r\n{\"success\":tr",
                );
                drop(stream);
            }
            Reply::Redirect(location) => {
                let head = format!(
                    "HTTP/1.1 302 Found\r\nLocation: {location}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                );
                let _ = stream.write_all(head.as_bytes());
            }
            Reply::Oversized(padding) => {
                let body = format!(
                    r#"{{"success":true,"error-codes":[],"padding":"{}"}}"#,
                    "x".repeat(padding)
                );
                let head = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = stream.write_all(head.as_bytes());
                let _ = stream.write_all(body.as_bytes());
            }
        }
        Some(started.elapsed())
    });
    (address, handle)
}

/// A client pointed at `address`, allowed `timeout` per attempt and in total, making one attempt.
fn client(address: &str, timeout: Duration) -> TurnstileClient {
    // The section is non-exhaustive, so a test sets its fields on a default one.
    let mut config = TurnstileConfig::default();
    config.secret_key = Some(SecretKey::new(test_keys::SECRET_KEY_PASSES).expect("the test secret"));
    config.attempts = 1;
    config.timeout = timeout.into();
    config.connect_timeout = timeout.into();
    config.total_timeout = timeout.into();
    config.retry_delay = Duration::ZERO.into();
    config.endpoint = format!("http://{address}/siteverify");
    TurnstileClient::new(config)
}

#[tokio::test]
async fn a_whole_reply_is_read() {
    let (address, server) = server(Reply::Whole(200, r#"{"success":true,"error-codes":[]}"#));
    assert!(
        verify(client(&address, Duration::from_secs(5)))
            .await
            .is_success()
    );
    server.join().expect("the server thread ends");
}

/// Sends the start of a reply, then holds the connection open for `hold`. A client that waits for
/// the rest of the body is still waiting when this ends; one with a deadline has already given up.
/// Dropping the stream closes it, so the caller's thread always ends.
fn hold_open(mut stream: TcpStream, hold: Duration) {
    // No read here: a client that has given up sends nothing more and may not close either, so
    // a read after this point would never return. The caller has read the request already.
    let _ = stream.write_all(
        b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 40\r\nConnection: close\r\n\r\n{\"success\":tr",
    );
    let _ = stream.flush();
    std::thread::sleep(hold);
}

/// A server that holds each of the first `connections` requests open for `hold`. A thread answers
/// each connection, so several attempts can be waiting at once.
///
/// The acceptor stops after `accept_for` whether or not the client made every attempt, so joining
/// it always returns.
fn stalling_server(
    connections: usize,
    hold: Duration,
    accept_for: Duration,
) -> (String, std::thread::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("a loopback port");
    let address = listener.local_addr().expect("an address").to_string();
    let acceptor = std::thread::spawn(move || {
        listener.set_nonblocking(true).expect("a non-blocking listener");
        let started = Instant::now();
        let mut handlers = Vec::new();
        while handlers.len() < connections && started.elapsed() < accept_for {
            match listener.accept() {
                Ok((mut stream, _)) => {
                    handlers.push(std::thread::spawn(move || {
                        let mut request = [0u8; 4096];
                        let _ = stream.read(&mut request);
                        hold_open(stream, hold);
                    }));
                }
                Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                    std::thread::sleep(Duration::from_millis(5));
                }
                Err(error) => panic!("the listener failed: {error}"),
            }
        }
        for handler in handlers {
            handler.join().expect("the handler ends");
        }
    });
    (address, acceptor)
}

#[tokio::test]
async fn the_total_deadline_caps_the_whole_verification() {
    // Three attempts of 500 ms each would be 1.5 s. With 600 ms in total, the second attempt gets
    // only the time left and a third does not start.
    let (address, server) = stalling_server(3, Duration::from_millis(1500), Duration::from_millis(1200));
    let mut config = TurnstileConfig::default();
    config.secret_key = Some(SecretKey::new(test_keys::SECRET_KEY_PASSES).expect("the test secret"));
    config.attempts = 3;
    config.timeout = Duration::from_millis(500).into();
    config.connect_timeout = Duration::from_millis(500).into();
    config.total_timeout = Duration::from_millis(600).into();
    config.retry_delay = Duration::ZERO.into();
    config.endpoint = format!("http://{address}/siteverify");
    let client = TurnstileClient::new(config);

    // The clock starts once the application exists: starting one is not what is measured.
    let application = application();
    let started = Instant::now();
    let response = application
        .scope(async move || client.siteverify("tok").await)
        .await;
    let elapsed = started.elapsed();
    assert_eq!(response.error_codes(), [ErrorCode::InternalError]);
    assert!(
        elapsed >= Duration::from_millis(550),
        "it uses its whole budget: {elapsed:?}"
    );
    assert!(
        elapsed < Duration::from_millis(800),
        "the total deadline ends the verification, not each attempt: {elapsed:?}"
    );
    server.join().expect("the server ends");
}

#[tokio::test]
async fn a_stalled_body_fails_within_the_total_timeout() {
    // The framework bounds each wait for a chunk by `timeout`, so a body that arrives and then
    // stops is caught by that too. The server holds the connection for 1.5 s; the verification has
    // 400 ms in total, so it has to end well before the server lets go.
    let (address, server) = server(Reply::Stall);
    // The clock starts once the application exists: starting one is not what is measured.
    let application = application();
    let started = Instant::now();
    let response = application
        .scope(async move || {
            client(&address, Duration::from_millis(400))
                .siteverify("tok")
                .await
        })
        .await;
    let elapsed = started.elapsed();
    assert_eq!(response.error_codes(), [ErrorCode::InternalError]);
    assert!(
        elapsed < Duration::from_secs(3),
        "a stalled reply must not hold the request open: {elapsed:?}"
    );
    server.join().expect("the server thread ends");
}

#[tokio::test]
async fn a_truncated_connection_fails() {
    let (address, server) = server(Reply::Truncate);
    let response = verify(client(&address, Duration::from_secs(5))).await;
    assert_eq!(response.error_codes(), [ErrorCode::InternalError]);
    server.join().expect("the server thread ends");
}

#[tokio::test]
async fn a_redirect_is_not_followed() {
    // The redirect points at a second server that records whether anything ever arrives. A client
    // that followed the redirect would reach it and read a success.
    let target = TcpListener::bind("127.0.0.1:0").expect("a loopback port");
    let address = target.local_addr().expect("an address").to_string();
    let arrived = std::thread::spawn(move || {
        // The listener waits a while, then stops on its own, so this thread always ends.
        target.set_nonblocking(true).expect("a non-blocking listener");
        let started = Instant::now();
        loop {
            match target.accept() {
                Ok((mut stream, _)) => {
                    let mut request = [0u8; 512];
                    let _ = stream.read(&mut request);
                    let _ = stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 32\r\nConnection: close\r\n\r\n{\"success\":true,\"error-codes\":[]}");
                    return true;
                }
                Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                    if started.elapsed() > Duration::from_millis(700) {
                        return false;
                    }
                    std::thread::sleep(Duration::from_millis(10));
                }
                Err(_) => return false,
            }
        }
    });
    let (redirecting, redirect_server) = server(Reply::Redirect(address));
    let response = verify(client(&redirecting, Duration::from_secs(2))).await;
    assert_eq!(
        response.error_codes(),
        [ErrorCode::InternalError],
        "a redirect is not a verdict"
    );
    redirect_server.join().expect("the redirect server ends");
    assert!(
        !arrived.join().expect("the target listener ends"),
        "the redirect target must not be contacted"
    );
}

#[tokio::test]
async fn a_reply_over_the_cap_fails() {
    let (address, server) = server(Reply::Oversized(
        laravel_rust_turnstile::MAX_RESPONSE_BYTES + 1024,
    ));
    let application = application();
    let started = Instant::now();
    let response = application
        .scope(async move || client(&address, Duration::from_secs(5)).siteverify("tok").await)
        .await;
    assert_eq!(response.error_codes(), [ErrorCode::InternalError]);
    // The read stops at the cap rather than at the end of the body.
    assert!(started.elapsed() < Duration::from_secs(4));
    server.join().expect("the server thread ends");
}

#[tokio::test]
async fn nothing_is_sent_for_a_token_that_fails_its_checks() {
    // No server at all: the address is the discard port. If anything were sent, it would fail.
    let mut config = TurnstileConfig::default();
    config.secret_key = Some(SecretKey::new(test_keys::SECRET_KEY_PASSES).expect("the test secret"));
    config.endpoint = "http://127.0.0.1:9/siteverify".to_owned();
    let client = TurnstileClient::new(config);
    application()
        .scope(async move || {
            assert_eq!(
                client.siteverify("").await.error_codes(),
                [ErrorCode::MissingInputResponse]
            );
            for token in ["a".repeat(2049), "t\u{f8}k\u{e9}n".to_owned(), "a\tb".to_owned()] {
                assert_eq!(
                    client.siteverify(&token).await.error_codes(),
                    [ErrorCode::InvalidInputResponse],
                    "{} bytes",
                    token.len()
                );
            }
        })
        .await;
    assert!(
        SiteverifyRequest::new("tok")
            .expect("a valid token")
            .idempotency_key()
            .is_none()
    );
}
