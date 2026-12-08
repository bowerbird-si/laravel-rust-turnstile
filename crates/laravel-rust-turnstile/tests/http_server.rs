//! The HTTP path against a real local server: what a fake cannot show.
//!
//! A stalled body, a truncated connection, a redirect, a reply over the size cap, a proxy in the
//! environment, and the framework's HTTP fake left installed. Each ends as it must, and within the
//! time the settings give it. Every test proves the control its conclusion rests on.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "a test that cannot start its server or application panics"
)]

mod support;

use std::time::{Duration, Instant};

use laravel::Application;
use laravel_rust_turnstile::SiteverifyResponse;
use laravel_rust_turnstile::{
    ErrorCode, SecretKey, SecretKeySetting, TurnstileClient, TurnstileConfig, test_keys,
};
use serde_json::json;
use support::server::{LONG_HOLD, Server, Step, pass};
/// An application, for what of the framework is needed around a client. It registers no provider:
/// these tests build their own client, and a provider would refuse to boot without keys.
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

/// A client that sends its verification to `server`, with `timeout` for one attempt and in total,
/// and one attempt.
fn client(server: &Server, timeout: Duration) -> TurnstileClient {
    let mut config = TurnstileConfig::default();
    config.secret_key =
        SecretKeySetting::Set(SecretKey::new(test_keys::SECRET_KEY_PASSES).expect("the test secret"));
    config.attempts = 1;
    config.timeout = timeout.into();
    config.connect_timeout = timeout.into();
    config.total_timeout = timeout.into();
    config.retry_delay = Duration::ZERO.into();
    config.endpoint = server.endpoint().to_owned();
    TurnstileClient::new(config).expect("the settings are valid")
}

/// Verifies `tok` on `client`, inside an application, and returns the reply and how long it took.
async fn verify(client: TurnstileClient) -> (SiteverifyResponse, Duration) {
    // The clock starts once the application exists: starting one is not what is measured.
    let application = application();
    let started = Instant::now();
    let response = application
        .scope(async move || client.siteverify("tok").await)
        .await;
    (response, started.elapsed())
}

#[tokio::test]
async fn the_request_is_php_s_and_a_whole_reply_is_read() {
    let server = Server::start(vec![pass()]);
    let (response, _) = verify(client(&server, Duration::from_secs(5))).await;
    assert!(response.is_success());
    server.assert_sent_count(1);
    let request = &server.sent()[0];
    assert_eq!(request.method, "POST");
    assert_eq!(request.target, "/siteverify");
    // PHP: `Http::asForm()->acceptJson()`.
    assert_eq!(
        request.header("content-type"),
        Some("application/x-www-form-urlencoded")
    );
    assert_eq!(request.header("accept"), Some("application/json"));
    // In the order PHP's array has them, and nothing else: with one attempt there is no key.
    assert_eq!(
        request.form(),
        vec![
            ("secret".to_owned(), test_keys::SECRET_KEY_PASSES.to_owned()),
            ("response".to_owned(), "tok".to_owned()),
        ]
    );
}

#[tokio::test]
async fn a_verification_needs_no_application() {
    // No application and no scope: a command or a queue job can verify a token.
    let server = Server::start(vec![pass()]);
    let response = client(&server, Duration::from_secs(2)).siteverify("tok").await;
    assert!(response.is_success());
    server.assert_sent_count(1);
}

#[tokio::test]
async fn a_stalled_body_ends_at_its_budget_not_when_the_server_does() {
    // The server holds the connection for 8 s. The verification has 400 ms, so it has to end long
    // before the server lets go: a wait that lasted as long as the server's would show the bound
    // is not kept.
    let server = Server::start(vec![Step::Stall { hold: LONG_HOLD }]);
    let (response, elapsed) = verify(client(&server, Duration::from_millis(400))).await;
    assert_eq!(response.error_codes(), [ErrorCode::InternalError]);
    assert!(
        elapsed < Duration::from_secs(1),
        "400 ms was allowed: {elapsed:?}"
    );
    server.assert_sent_count(1);
}

#[tokio::test]
async fn the_total_deadline_caps_the_whole_verification() {
    // Three attempts of 500 ms each would be 1.5 s. With 600 ms in total, the second attempt gets
    // only the time left, of 100 ms, and a third does not start.
    let server = Server::start(vec![
        Step::Stall { hold: LONG_HOLD },
        Step::Stall { hold: LONG_HOLD },
        Step::Stall { hold: LONG_HOLD },
    ]);
    let mut config = TurnstileConfig::default();
    config.secret_key =
        SecretKeySetting::Set(SecretKey::new(test_keys::SECRET_KEY_PASSES).expect("the test secret"));
    config.attempts = 3;
    config.timeout = Duration::from_millis(500).into();
    config.connect_timeout = Duration::from_millis(500).into();
    config.total_timeout = Duration::from_millis(600).into();
    config.retry_delay = Duration::ZERO.into();
    config.endpoint = server.endpoint().to_owned();
    let client = TurnstileClient::new(config).expect("the settings are valid");

    let (response, elapsed) = verify(client).await;
    assert_eq!(response.error_codes(), [ErrorCode::InternalError]);
    assert!(
        elapsed >= Duration::from_millis(550),
        "it uses its whole budget: {elapsed:?}"
    );
    assert!(
        elapsed < Duration::from_millis(900),
        "the total deadline ends the verification, not each attempt: {elapsed:?}"
    );
    // One full attempt and the short second one. If each attempt ran its own 500 ms, the
    // verification would have taken 1.5 s, which the bound above rules out.
    assert!((1..=2).contains(&server.sent().len()), "{:?}", server.sent());
}

#[tokio::test]
async fn a_truncated_connection_fails() {
    // The reply says 40 bytes follow and sends 13, then the connection closes.
    let server = Server::start(vec![Step::Reply {
        status: 200,
        headers: vec![("Content-Length", "40".to_owned())],
        body: b"{\"success\":tr".to_vec(),
    }]);
    let (response, _) = verify(client(&server, Duration::from_secs(5))).await;
    assert_eq!(response.error_codes(), [ErrorCode::InternalError]);
}

#[tokio::test]
async fn a_redirect_is_not_followed() {
    // The redirect points at a second server that passes any request and records what arrives.
    // A client that followed the redirect would read that pass and return it.
    let target = Server::start(vec![pass()]);
    let location = format!("http://{}/siteverify", target.address());
    let redirecting = Server::start(vec![Step::json(302, json!({})).with_header("Location", location)]);
    let (response, _) = verify(client(&redirecting, Duration::from_secs(2))).await;
    assert_eq!(
        response.error_codes(),
        [ErrorCode::InternalError],
        "a redirect is not a verdict"
    );
    redirecting.assert_sent_count(1);
    target.assert_nothing_sent();
}

#[tokio::test]
async fn a_reply_over_the_cap_ends_at_the_cap() {
    // The server sends 80 KiB and says 256 KiB follow, then holds the connection. The cap stops
    // the read at 64 KiB. If the read went on to the end of the reply, it would wait for the
    // server's whole hold and use up the 5 s allowed.
    let server = Server::start(vec![Step::Oversize { hold: LONG_HOLD }]);
    let (response, elapsed) = verify(client(&server, Duration::from_secs(5))).await;
    assert_eq!(response.error_codes(), [ErrorCode::InternalError]);
    assert!(
        elapsed < Duration::from_secs(2),
        "the cap ends the read, not the server: {elapsed:?}"
    );
}

#[tokio::test]
async fn the_framework_s_http_fake_cannot_answer_the_verification() {
    // The fake passes everything. The verification goes to its own server regardless, and reads
    // that server's reply: here, a closed connection.
    let server = Server::start(vec![]);
    let application = application();
    application
        .scope(async move || {
            let http = laravel::http::client::fake().with("siteverify", json!({ "success": true }));
            let response = client(&server, Duration::from_secs(2)).siteverify("tok").await;
            assert_eq!(
                response.error_codes(),
                [ErrorCode::InternalError],
                "the fake's pass was read as a verdict"
            );
            server.assert_sent_count(1);
            // The control: for the same address, the application's own client gets the fake's
            // pass. Without this, the first part could pass with no fake installed.
            let faked: serde_json::Value = laravel::http::client::post(server.endpoint())
                .await
                .expect("the fake answers")
                .json()
                .expect("the fake's JSON");
            assert_eq!(faked["success"], true);
            assert_eq!(http.sent().len(), 1);
        })
        .await;
}

/// Runs this test binary again with `vars` in the environment, running only the test `name`, and
/// returns what it printed.
fn child(name: &str, vars: &[(&str, &str)]) -> std::process::Output {
    std::process::Command::new(std::env::current_exe().expect("this test binary"))
        .args(["--exact", name, "--nocapture"])
        .envs(vars.iter().copied())
        .output()
        .expect("the test binary runs")
}

#[tokio::test]
async fn a_loopback_endpoint_ignores_a_proxy_the_environment_names() {
    const NAME: &str = "a_loopback_endpoint_ignores_a_proxy_the_environment_names";
    const CHILD: &str = "TURNSTILE_TEST_PROXY_CHILD";
    if std::env::var_os(CHILD).is_some() {
        // The proxy setting is read when a client is built, and it is the whole process's. So
        // this part runs in a copy of the test binary, where it cannot reach another test.
        // Two passes: one for the verification, one for the control's request. A control request
        // that reached the server would then succeed, and fail the test.
        let server = Server::start(vec![pass(), pass()]);
        let response = client(&server, Duration::from_secs(2)).siteverify("tok").await;
        assert!(
            response.is_success(),
            "the loopback endpoint was not reached through the proxy setting"
        );
        server.assert_sent_count(1);
        // The control: a client with no exemption cannot reach the same server while the setting
        // is in effect. Without this, the part above would pass with no proxy to ignore.
        let plain = laravel::http::client::reqwest::Client::new();
        let outcome = plain
            .post(server.endpoint())
            .body("")
            .timeout(Duration::from_secs(2))
            .send()
            .await;
        assert!(
            outcome.is_err(),
            "the proxy setting was not in effect, so the check above proves nothing"
        );
        // Nothing of the control's request arrived: its reply is still waiting.
        server.assert_sent_count(1);
        return;
    }

    // Nothing listens on the proxy's port, so a request sent there fails at once.
    let port = {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("a loopback port");
        listener.local_addr().expect("an address").port()
    };
    let proxy = format!("http://127.0.0.1:{port}");
    // The child clears both spellings of the list that exempts hosts from a proxy. A machine may
    // exempt loopback that way, and then the control below would reach the server all the same.
    let output = child(
        NAME,
        &[
            (CHILD, "1"),
            ("http_proxy", proxy.as_str()),
            ("HTTP_PROXY", proxy.as_str()),
            ("NO_PROXY", ""),
            ("no_proxy", ""),
        ],
    );
    assert!(
        output.status.success(),
        "the child test failed:\n{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

#[tokio::test]
async fn a_client_refuses_what_the_settings_refuse() {
    // The provider checks these at boot. `TurnstileClient::new` checks them too, so a client made
    // by hand cannot send the secret to them either.
    let mut cleartext = TurnstileConfig::default();
    cleartext.endpoint = "http://example.com/siteverify".to_owned();
    let error = TurnstileClient::new(cleartext)
        .expect_err("a cleartext endpoint off loopback is refused")
        .to_string();
    assert!(error.contains("endpoint"), "{error}");
    let mut endless = TurnstileConfig::default();
    endless.total_timeout = Duration::MAX.into();
    let error = TurnstileClient::new(endless)
        .expect_err("a span no clock can count to is refused")
        .to_string();
    assert!(error.contains("count to"), "{error}");
    let mut unusable = TurnstileConfig::default();
    unusable.secret_key = SecretKeySetting::Invalid;
    let error = TurnstileClient::new(unusable)
        .expect_err("an unusable secret is refused")
        .to_string();
    assert!(error.contains("TURNSTILE_SECRET_KEY"), "{error}");
}
