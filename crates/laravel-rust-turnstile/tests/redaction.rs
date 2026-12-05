//! Nothing that should stay private reaches the logs: not the secret, not a token, not the `cdata`
//! an application binds a token to.
//!
//! `tracing::subscriber::with_default` installs a subscriber for the current thread, so each test
//! records exactly what the package logs while it runs.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "a leaked secret in a log line panics with the line"
)]

use std::sync::{Arc, Mutex};
use std::time::Duration;

use laravel::validation::{Rules, ValidationError};
use laravel_rust_turnstile::{
    Messages, SecretKey, Turnstile, TurnstileClient, TurnstileConfig, testing,
};
use serde_json::json;

mod support;

use support::{TEST_SITE_KEY, app};

const FIELD: &str = "cf-turnstile-response";
/// A secret shaped like a real one, which no log line may contain.
const SECRET: &str = "0x4AAAAAAA_s3cret-4e2f-4c1e-9a4b-000000000001";
/// A token shaped like a real one, which no log line may contain.
const TOKEN: &str = "0.AbCdEf0123456789abcdefghijklmnopqrstu-vwxyz-0123456789_abcdef";

/// A subscriber that records every event's message and the values of its fields.
///
/// The `tracing` facade is all the package uses, so this needs no other dependency: a subscriber
/// provides `enabled` and `new_span`, and records each event by visiting its fields.
#[derive(Clone, Default)]
struct Recorder(Arc<Mutex<Vec<String>>>);

struct Visit<'a>(&'a mut String);

impl tracing::field::Visit for Visit<'_> {
    fn record_str(&mut self, field: &tracing::field::Field, value: &str) {
        self.0.push_str(&format!(" {}={:?}", field.name(), value));
    }

    fn record_debug(&mut self, field: &tracing::field::Field, value: &dyn std::fmt::Debug) {
        self.0.push_str(&format!(" {}={:?}", field.name(), value));
    }
}

impl tracing::Subscriber for Recorder {
    fn enabled(&self, _: &tracing::Metadata<'_>) -> bool {
        true
    }

    fn new_span(&self, _: &tracing::span::Attributes<'_>) -> tracing::span::Id {
        tracing::span::Id::from_u64(1)
    }

    fn record(&self, _: &tracing::span::Id, _: &tracing::span::Record<'_>) {}

    fn record_follows_from(&self, _: &tracing::span::Id, _: &tracing::span::Id) {}

    fn event(&self, event: &tracing::Event<'_>) {
        let mut line = format!(
            "{} {}: {}",
            event.metadata().level(),
            event.metadata().target(),
            event.metadata().name()
        );
        event.record(&mut Visit(&mut line));
        self.0.lock().unwrap().push(line);
    }

    fn enter(&self, _: &tracing::span::Id) {}

    fn exit(&self, _: &tracing::span::Id) {}
}

/// Runs `work` with the recorder installed, and returns what was logged.
///
/// `with_default` is scoped to the thread it runs on, and each test runs on one thread, so the
/// recorder sees exactly what the package logs while `work` runs.
async fn logged<F, Fut, T>(work: F) -> (T, Vec<String>)
where
    F: FnOnce() -> Fut,
    Fut: Future<Output = T>,
{
    let recorder = Recorder::default();
    let lines = Arc::clone(&recorder.0);
    let out = tracing::subscriber::with_default(recorder, work).await;
    (out, lines.lock().unwrap().clone())
}

fn assert_private(lines: &[String], context: &str) {
    for line in lines {
        assert!(!line.contains(SECRET), "{context}: the secret is in a log line: {line}");
        assert!(!line.contains(TOKEN), "{context}: a token is in a log line: {line}");
        assert!(
            !line.contains("session-xyz-42"),
            "{context}: the cdata is in a log line: {line}"
        );
    }
}

#[tokio::test]
async fn nothing_private_is_logged_on_a_pass() {
    let application = app(
        &[("TURNSTILE_SECRET_KEY", SECRET), ("TURNSTILE_SITE_KEY", TEST_SITE_KEY)],
        "",
    );
    let ((), lines) = logged(|| async {
        application
            .scope(async || {
                let http = laravel::http::client::fake().with(
                    "challenges.cloudflare.com/*",
                    json!({ "success": true, "hostname": "example.com", "cdata": "session-xyz-42" }),
                );
                let client = (*laravel::resolve::<TurnstileClient>().await.unwrap()).clone();
                let request = laravel_rust_turnstile::SiteverifyRequest::new(TOKEN)
                    .unwrap()
                    .idempotency_key("6f1c1b2e-4d0a-4c1e-9a4b-000000000001")
                    .unwrap();
                let expect = laravel_rust_turnstile::Expectations::new().cdata("session-xyz-42");
                assert!(client.verify_with(request, &expect).await.is_ok());
                // The request and its form never show the secret or the token either.
                let debug = format!("{:?}", laravel_rust_turnstile::SiteverifyRequest::new(TOKEN).unwrap());
                assert!(!debug.contains(TOKEN), "{debug}");
                let http_debug = format!("{:?}", http.sent()[0].data()["secret"]);
                assert_ne!(http_debug, format!("String(\"{SECRET}\")"));
            })
            .await;
    })
    .await;
    assert_private(&lines, "pass");
}

#[tokio::test]
async fn nothing_private_is_logged_on_a_rejection() {
    let application = app(
        &[("TURNSTILE_SECRET_KEY", SECRET), ("TURNSTILE_SITE_KEY", TEST_SITE_KEY)],
        "",
    );
    let (errors, lines) = logged(|| async {
        application
            .scope(async || {
                testing::fake().await.unwrap().fail_with(["invalid-input-response"]);
                Rules::new()
                    .field(FIELD, [Turnstile::new().expect_cdata("session-xyz-42")])
                    .validate(&json!({ FIELD: TOKEN }).as_object().cloned().unwrap())
                    .await
                    .expect_err("rejected")
            })
            .await
    })
    .await;
    let ValidationError::Invalid(errors) = errors else {
        panic!("invalid input");
    };
    // The visitor is told why, in the message, and nothing else.
    assert_eq!(
        errors.errors().get(FIELD),
        Some(&vec![Messages::en().invalid_input_response.to_string()])
    );
    assert_private(&lines, "rejection");
}

#[tokio::test]
async fn nothing_private_is_logged_when_the_network_fails() {
    // A secret error is logged at error level, and a network failure at warn. Neither carries
    // anything private.
    let mut config = TurnstileConfig::default();
    config.secret_key = Some(SecretKey::new(SECRET).unwrap());
    config.endpoint = "http://127.0.0.1:9/siteverify".to_owned();
    config.attempts = 2;
    config.timeout = Duration::from_millis(80).into();
    config.connect_timeout = Duration::from_millis(80).into();
    config.total_timeout = Duration::from_millis(300).into();
    config.retry_delay = Duration::from_millis(10).into();
    let client = TurnstileClient::new(config);
    let application = app(&[], "");

    let (response, lines) = logged(|| async {
        application.scope(async move || client.siteverify(TOKEN).await).await
    })
    .await;
    assert!(!response.is_success());
    assert_private(&lines, "network failure");

    // And with no secret at all: the error names the setting, not a key.
    let client = TurnstileClient::new(TurnstileConfig::default());
    let application = app(&[], "");
    let (response, lines) = logged(|| async {
        application.scope(async move || client.siteverify(TOKEN).await).await
    })
    .await;
    assert_eq!(
        response.error_codes(),
        [laravel_rust_turnstile::ErrorCode::MissingInputSecret]
    );
    assert!(lines.iter().any(|line| line.contains("no secret key")), "{lines:?}");
    assert_private(&lines, "no secret");
}
