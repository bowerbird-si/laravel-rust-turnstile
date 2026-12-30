//! The code of `docs/cookbook.md`, run. Each recipe's program is an example that CI builds; these
//! tests send it requests, or call its functions, against a local server.
#![allow(
    dead_code,
    reason = "an example is included as a module, for its routes and functions"
)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "a recipe that does not work panics with what it returned"
)]

mod support;

#[path = "../examples/json_endpoint.rs"]
mod json_endpoint;
#[path = "../examples/verify_outside_a_form.rs"]
mod verify_outside_a_form;

use laravel::testing::prelude::*;
use serde_json::json;
use support::server::{Server, Step};
use support::{Group, TEST_SECRET, TEST_SITE_KEY};

fn keys() -> Vec<(&'static str, &'static str)> {
    vec![
        ("TURNSTILE_SITE_KEY", TEST_SITE_KEY),
        ("TURNSTILE_SECRET_KEY", TEST_SECRET),
    ]
}

#[tokio::test]
async fn a_json_endpoint_is_protected_like_a_form() {
    // Three requests, in order: one passes for the action `upload`, one carries a token Cloudflare
    // rejects, one carries no token.
    let server = Server::start(vec![
        Step::json(
            200,
            json!({ "success": true, "action": "upload", "hostname": "example.com" }),
        ),
        Step::json(
            200,
            json!({ "success": false, "error-codes": ["invalid-input-response"] }),
        ),
        Step::json(200, json!({ "success": true })),
    ]);
    let application = support::routed(
        Some(server.endpoint()),
        &keys(),
        "unused",
        "",
        Some(Box::new(json_endpoint::routes)),
        Group::Api,
    );
    application
        .scope(async || {
            let body = json!({ "cf-turnstile-response": "a-token", "name": "notes.txt" });
            // Passed, and made for `upload`: the handler runs.
            let response = application.post("/api/uploads").json(body.clone()).await;
            response.assert_ok();
            assert_eq!(response.json()["stored"], "notes.txt");
            // A token Cloudflare rejects fails the field.
            application
                .post("/api/uploads")
                .json(body)
                .await
                .assert_invalid(&["cf-turnstile-response"]);
            // No token: the rule is implicit, so the field fails and nothing is sent.
            application
                .post("/api/uploads")
                .json(json!({ "name": "notes.txt" }))
                .await
                .assert_invalid(&["cf-turnstile-response"]);
        })
        .await;
    // The third reply was never asked for: two requests reached the server.
    server.assert_sent_count(2);
}

#[tokio::test]
async fn the_rule_sends_the_request_ip_only_when_specified() {
    let reply = json!({ "success": true, "action": "upload", "hostname": "example.com" });
    let server = Server::start(vec![Step::json(200, reply.clone()), Step::json(200, reply)]);
    let mut vars = keys();
    vars.push(("TURNSTILE_SEND_REMOTE_IP", "true"));
    let application = support::routed(
        Some(server.endpoint()),
        &vars,
        "unused",
        "",
        Some(Box::new(json_endpoint::routes)),
        Group::Api,
    );
    application
        .scope(async || {
            for ip in [[192, 0, 2, 7], [0, 0, 0, 0]] {
                application
                    .post("/api/uploads")
                    .with_ip(ip)
                    .json(json!({ "cf-turnstile-response": "a-token", "name": "notes.txt" }))
                    .await
                    .assert_ok();
            }
        })
        .await;

    server.assert_sent_count(2);
    let requests = server.sent();
    assert!(
        requests[0]
            .form()
            .contains(&("remoteip".into(), "192.0.2.7".into()))
    );
    assert!(!requests[1].form().iter().any(|(key, _)| key == "remoteip"));
}

#[tokio::test]
async fn the_rule_uses_the_forwarded_client_only_with_a_trusted_proxy_and_opt_in() {
    let reply = || Step::json(200, json!({ "success": true, "action": "upload" }));
    let server = Server::start(vec![reply(), reply(), reply()]);

    for (send_ip, peer, expected) in [
        (true, [10, 0, 0, 1], Some("203.0.113.7")),
        (false, [10, 0, 0, 1], None),
        (true, [192, 0, 2, 1], Some("192.0.2.1")),
    ] {
        let mut vars = keys();
        if send_ip {
            vars.push(("TURNSTILE_SEND_REMOTE_IP", "true"));
        }
        let application = support::application_configured(
            Some(server.endpoint()),
            &vars,
            "unused",
            "",
            Some(Box::new(json_endpoint::routes)),
            Group::Api,
            |builder| {
                builder.with_middleware(|middleware, _| {
                    middleware.trust_proxies(["10.0.0.0/8"]);
                })
            },
        );
        let count = server.sent().len();
        application
            .post("/api/uploads")
            .with_ip(peer)
            .header("x-forwarded-for", "203.0.113.7")
            .json(json!({ "cf-turnstile-response": "a-token", "name": "notes.txt" }))
            .await
            .assert_ok();
        server.assert_sent_count(count + 1);
        assert_eq!(server.sent()[count].field("remoteip").as_deref(), expected);
    }
}

#[cfg(feature = "minijinja")]
#[tokio::test]
async fn the_widget_can_write_its_token_into_a_field_of_the_application_s_own() {
    // The widget setting is Cloudflare's `response-field-name`.
    let html = support::render(
        &[("TURNSTILE_SITE_KEY", TEST_SITE_KEY)],
        r#"{{ turnstile_widget(data_response_field_name="captcha") }}"#,
    )
    .await
    .expect("the widget");
    assert_eq!(
        html,
        format!(
            "<div data-sitekey=\"{TEST_SITE_KEY}\" class=\"cf-turnstile\" data-response-field-name=\"captcha\" data-language=\"en\"></div>"
        )
    );
    // The rule works on that field, and the application keeps it out of the old input:
    // `the_token_stays_out_of_the_old_input` in `tests/quickstart.rs`.
}

#[tokio::test]
async fn a_token_can_be_checked_where_no_form_rule_runs() {
    // One reply for the action `subscribe`, one for another action, then nothing.
    let server = Server::start(vec![
        Step::json(
            200,
            json!({ "success": true, "action": "subscribe", "hostname": "example.com" }),
        ),
        Step::json(
            200,
            json!({ "success": true, "action": "signup", "hostname": "example.com" }),
        ),
    ]);
    let application = support::routed(
        Some(server.endpoint()),
        &keys(),
        "unused",
        "",
        Some(Box::new(verify_outside_a_form::routes)),
        Group::Api,
    );
    application
        .scope(async || {
            assert!(
                verify_outside_a_form::verify("a-token", "subscribe")
                    .await
                    .is_ok()
            );
            // A pass made for another action does not satisfy the check.
            assert!(
                verify_outside_a_form::verify("a-token", "subscribe")
                    .await
                    .is_err()
            );
            // The request, with its token in a header. The server has no reply left, so the check
            // fails, and the handler's error is the response.
            application
                .post("/api/subscribe")
                .header("x-turnstile-token", "a-token")
                .await
                .assert_status(500);
        })
        .await;
    // Two replies, one request each. The unanswered check is tried three times, the default number
    // of attempts, before it fails.
    server.assert_sent_count(5);
}
