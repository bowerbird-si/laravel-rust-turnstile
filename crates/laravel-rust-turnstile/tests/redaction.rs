//! Nothing that should stay private reaches the logs: not the secret, not a token, not the `cdata`
//! an application binds a token to.
//!
//! The `tracing` facade is all the package uses, so this needs no other dependency. Each test
//! installs a recorder for its thread and holds it across the whole run, then checks two things:
//! that the recorder was live (a positive control), so an empty capture cannot pass, and that the
//! package logged what it is expected to log, with nothing private in it.
//!
//! The local server the requests go to is a different matter: it records what it is sent, secret
//! included, so that tests can assert on it. That is why these tests use made-up keys.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "a leaked secret in a log line panics with the line"
)]

use std::fmt;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use laravel::validation::{Rules, ValidationError};
use laravel_rust_turnstile::{
    Messages, SecretKey, SecretKeySetting, Turnstile, TurnstileClient, TurnstileConfig, testing,
};
use serde_json::json;

mod support;

use support::server::{Server, Step};
use support::{TEST_SITE_KEY, app};

const FIELD: &str = "cf-turnstile-response";
/// A secret shaped like a real one, which no log line may contain.
const SECRET: &str = "0x4AAAAAAA_s3cret-4e2f-4c1e-9a4b-000000000001";
/// A token shaped like a real one, which no log line may contain.
const TOKEN: &str = "0.AbCdEf0123456789abcdefghijklmnopqrstu-vwxyz-0123456789_abcdef";
/// A `cdata` an application binds a token to, which no log line may contain.
const CDATA: &str = "session-xyz-42";
/// Text a reply may carry in a code this crate does not know, which no log line may contain.
const REPLY_TEXT: &str = "private-text-from-the-reply";
/// The action a rule expects, which no log line may contain.
const EXPECTED_ACTION: &str = "private-expected-action";

/// A subscriber that records every event: its level, target, message and field values.
#[derive(Clone, Default)]
struct Recorder(Arc<Mutex<Vec<String>>>);

/// Appends each field's name and value to a line.
struct Visit<'a>(&'a mut String);

impl tracing::field::Visit for Visit<'_> {
    fn record_str(&mut self, field: &tracing::field::Field, value: &str) {
        self.0.push_str(&format!(" {}={:?}", field.name(), value));
    }

    fn record_debug(&mut self, field: &tracing::field::Field, value: &dyn fmt::Debug) {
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

/// Runs `work` with a recorder installed for the thread, and returns what was logged.
///
/// The guard is held until `work` has finished, so everything the package logs while it runs is
/// recorded. A line is logged first as a positive control: if it is missing afterwards, the
/// recorder was not live and the caller's assertions would say nothing.
async fn logged<F, Fut, T>(work: F) -> (T, Vec<String>)
where
    F: FnOnce() -> Fut,
    Fut: Future<Output = T>,
{
    const CONTROL: &str = "turnstile test: recorder is live";
    let recorder = Recorder::default();
    let lines = Arc::clone(&recorder.0);
    // A test runs on one thread, so the thread's recorder sees the whole run.
    let guard = tracing::subscriber::set_default(recorder);
    tracing::info!("{CONTROL}");
    let out = work().await;
    drop(guard);
    let lines = lines.lock().unwrap().clone();
    assert!(
        lines.iter().any(|line| line.contains(CONTROL)),
        "the recorder captured nothing, so the log assertions would prove nothing"
    );
    (out, lines)
}

/// What the package logged, without the positive control's line.
fn package_lines(lines: &[String]) -> Vec<&str> {
    lines
        .iter()
        .map(String::as_str)
        .filter(|line| !line.contains("recorder is live"))
        .collect()
}

#[tokio::test]
async fn nothing_private_is_logged_on_a_pass() {
    let server = Server::start(vec![Step::json(
        200,
        json!({ "success": true, "hostname": "example.com", "cdata": CDATA }),
    )]);
    let application = support::app_at(
        &server,
        &[
            ("TURNSTILE_SECRET_KEY", SECRET),
            ("TURNSTILE_SITE_KEY", TEST_SITE_KEY),
        ],
        "",
    );
    let (checked, lines) = logged(|| async {
        application
            .scope(async || {
                let client = (*laravel::resolve::<TurnstileClient>().await.unwrap()).clone();
                let request = laravel_rust_turnstile::SiteverifyRequest::new(TOKEN)
                    .unwrap()
                    .with_idempotency_key("6f1c1b2e-4d0a-4c1e-9a4b-000000000001")
                    .unwrap();
                let expect = laravel_rust_turnstile::Expectations::new().cdata(CDATA);
                client.verify_with(request, &expect).await.is_ok()
            })
            .await
    })
    .await;

    assert!(checked, "the token passes");
    // The request went over the wire, with the secret and the token in it.
    server.assert_sent_count(1);
    let logged = package_lines(&lines);
    // The package logs nothing on a pass, and its HTTP client logs nothing either. The positive
    // control has shown the recorder was live, so an empty list is a real answer and not a dead
    // recorder.
    let ours: Vec<&str> = logged
        .iter()
        .copied()
        .filter(|line| line.contains("turnstile"))
        .collect();
    assert!(ours.is_empty(), "the package logged on a pass: {ours:?}");
    assert_private(&logged, "pass");
}

#[tokio::test]
async fn nothing_private_is_logged_on_a_rejection() {
    let application = app(
        &[
            ("TURNSTILE_SECRET_KEY", SECRET),
            ("TURNSTILE_SITE_KEY", TEST_SITE_KEY),
        ],
        "",
    );
    let (errors, lines) = logged(|| async {
        application
            .scope(async || {
                testing::fake()
                    .await
                    .unwrap()
                    .fail_with(["invalid-input-response"]);
                Rules::new()
                    .field(
                        FIELD,
                        [Turnstile::new().expect_action("contact").expect_cdata(CDATA)],
                    )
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
    let logged = package_lines(&lines);
    assert!(
        logged.iter().any(|line| line.contains("token rejected")),
        "the rejection is logged: {logged:?}"
    );
    assert_private(&logged, "rejection");
}

#[tokio::test]
async fn nothing_private_is_logged_when_the_network_fails() {
    let mut config = TurnstileConfig::default();
    config.secret_key = SecretKeySetting::Set(SecretKey::new(SECRET).unwrap());
    // Nothing listens on the discard port, so every attempt fails to connect.
    config.endpoint = "http://127.0.0.1:9/siteverify".to_owned();
    config.attempts = 2;
    config.timeout = Duration::from_millis(80).into();
    config.connect_timeout = Duration::from_millis(80).into();
    config.total_timeout = Duration::from_millis(300).into();
    config.retry_delay = Duration::from_millis(10).into();
    let client = TurnstileClient::new(config).expect("the settings are valid");
    let application = app(&[], "");

    let (response, lines) = logged(|| async {
        application
            .scope(async move || client.siteverify(TOKEN).await)
            .await
    })
    .await;
    assert!(!response.is_success());
    let logged = package_lines(&lines);
    assert!(
        logged
            .iter()
            .any(|line| line.contains("no verdict could be read")),
        "the failure is logged: {logged:?}"
    );
    // This is the path on which the package's own HTTP client sends a form with the secret in
    // it, so every line logged on the way is checked, whoever logged it.
    assert_private(&logged, "network failure");
}

#[tokio::test]
async fn nothing_private_is_logged_when_no_secret_is_configured() {
    let client = TurnstileClient::new(TurnstileConfig::default()).expect("the default settings are valid");
    let application = app(&[], "");
    let (response, lines) = logged(|| async {
        application
            .scope(async move || client.siteverify(TOKEN).await)
            .await
    })
    .await;
    assert_eq!(
        response.error_codes(),
        [laravel_rust_turnstile::ErrorCode::MissingInputSecret]
    );
    let logged = package_lines(&lines);
    // The error names the setting, not a key.
    assert!(
        logged
            .iter()
            .any(|line| line.contains("no secret key is configured")),
        "{logged:?}"
    );
    assert_private(&logged, "no secret");
}

fn assert_private(lines: &[&str], context: &str) {
    for line in lines {
        assert!(
            !line.contains(SECRET),
            "{context}: the secret is in a log line: {line}"
        );
        assert!(
            !line.contains(TOKEN),
            "{context}: a token is in a log line: {line}"
        );
        assert!(
            !line.contains(CDATA),
            "{context}: the cdata is in a log line: {line}"
        );
    }
}

#[tokio::test]
async fn nothing_from_a_reply_or_from_the_rule_s_expected_action_is_logged() {
    // A code Cloudflare has not documented is text from the reply, and the action a rule expects
    // is the application's own. The rejection line names the kind of rejection and the codes
    // Cloudflare documents, and nothing else.
    let server = Server::start(vec![
        Step::json(200, json!({ "success": false, "error-codes": [REPLY_TEXT] })),
        Step::json(200, json!({ "success": true, "action": "contact" })),
    ]);
    let application = support::app_at(&server, &[("TURNSTILE_SECRET_KEY", SECRET)], "");
    let (rejected, lines) = logged(|| async {
        application
            .scope(async || {
                let validate = |rule: Turnstile| async move {
                    Rules::new()
                        .field(FIELD, [rule])
                        .validate(&json!({ FIELD: TOKEN }).as_object().cloned().unwrap())
                        .await
                        .is_err()
                };
                // The reply's unknown code, then a pass whose action is not the expected one.
                let unknown = validate(Turnstile::new()).await;
                let action = validate(Turnstile::new().expect_action(EXPECTED_ACTION)).await;
                [unknown, action]
            })
            .await
    })
    .await;
    assert_eq!(rejected, [true, true]);
    server.assert_sent_count(2);
    let logged = package_lines(&lines);
    let rejections: Vec<&str> = logged
        .iter()
        .copied()
        .filter(|line| line.contains("token rejected"))
        .collect();
    assert_eq!(rejections.len(), 2, "{logged:?}");
    assert!(rejections[0].contains("Unknown(..)"), "{}", rejections[0]);
    assert!(
        rejections[1].contains("Action { expected: .. }"),
        "{}",
        rejections[1]
    );
    for line in &logged {
        assert!(
            !line.contains(REPLY_TEXT),
            "the reply's text is in a log line: {line}"
        );
        assert!(
            !line.contains(EXPECTED_ACTION),
            "the expected action is in a log line: {line}"
        );
    }
}
