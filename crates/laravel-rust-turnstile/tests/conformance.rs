//! The PHP parity fixtures, replayed through the provider, the rule, the fake and the templates.
//!
//! Every test names the fixture cases it proves. Where the port differs from PHP on purpose, the
//! test asserts the port's behaviour and names the case, so `parity.toml` can point at it.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "a conformance failure panics with the case id"
)]

use laravel::validation::{InvalidInput, Rule, Rules, ValidationError};
use laravel_rust_turnstile::{DUMMY_TOKEN, ErrorCode, Messages, Turnstile, TurnstileClient, testing};
use serde_json::{Value, json};

mod support;

#[cfg(feature = "minijinja")]
use support::render;
use support::server::{Server, Step, fail, pass};
use support::{TEST_SECRET, TEST_SITE_KEY, case, group};

const FIELD: &str = "cf-turnstile-response";

async fn client() -> TurnstileClient {
    (*laravel::resolve::<TurnstileClient>().await.unwrap()).clone()
}

/// Validates `input` against the rule in an application with `vars`, and returns the field's
/// messages. An empty list means the token passed. With `faked`, a passing fake is installed
/// first, as `Turnstile::fake()` does in a PHP test.
async fn messages(vars: &[(&str, &str)], input: Value, required_first: bool, faked: bool) -> Vec<String> {
    let application = support::app(vars, "");
    application
        .scope(async move || {
            if faked {
                testing::fake().await.unwrap();
            }
            let rule = Turnstile::new();
            let rules = if required_first {
                Rules::new().field(FIELD, [Rule::required(), rule.into()])
            } else {
                Rules::new().field(FIELD, [rule])
            };
            let object = input.as_object().cloned().unwrap_or_default();
            match rules.validate(&object).await {
                Ok(()) => Vec::new(),
                Err(ValidationError::Invalid(errors)) => {
                    errors.errors().get(FIELD).cloned().unwrap_or_default()
                }
                Err(error) => panic!("validation could not run: {error}"),
            }
        })
        .await
}

fn codes(response: &laravel_rust_turnstile::SiteverifyResponse) -> Vec<ErrorCode> {
    response.error_codes().to_vec()
}

// ------------------------------------------------------------------ testing.fake.*

#[tokio::test]
async fn a_fresh_fake_passes_any_valid_token() {
    // fake_default_pass, fake_default_pass_empty_token
    let application = support::app(&[], "");
    application
        .scope(async || {
            let fake = testing::fake().await.unwrap();
            let client = client().await;
            assert!(client.siteverify("XXXX.DUMMY.TOKEN.XXXX").await.is_success());
            // The empty token is checked before the fake is asked: the port fails closed where the
            // PHP package does not.
            assert_eq!(
                codes(&client.siteverify("").await),
                [ErrorCode::MissingInputResponse]
            );
            fake.assert_verified_times(1);
        })
        .await;
}

#[tokio::test]
async fn the_fake_states_replace_each_other() {
    // fake_fail, fake_expired, fake_fail_then_pass, fake_pass_then_fail, fake_fail_then_expired,
    // fake_expired_then_pass, fake_expired_then_fail
    let application = support::app(&[], "");
    application
        .scope(async || {
            let fake = testing::fake().await.unwrap();
            let client = client().await;
            let verify = || client.siteverify("XXXX.DUMMY.TOKEN.XXXX");
            fake.fail();
            assert_eq!(
                codes(&verify().await),
                [ErrorCode::InvalidInputResponse],
                "fake_fail"
            );
            fake.expired();
            assert_eq!(
                codes(&verify().await),
                [ErrorCode::TimeoutOrDuplicate],
                "fake_expired"
            );
            fake.pass();
            assert!(verify().await.is_success(), "fake_fail_then_pass");
            fake.fail();
            assert_eq!(
                codes(&verify().await),
                [ErrorCode::InvalidInputResponse],
                "fake_pass_then_fail"
            );
            fake.expired();
            assert_eq!(
                codes(&verify().await),
                [ErrorCode::TimeoutOrDuplicate],
                "fake_fail_then_expired"
            );
            // PHP stays expired here. The port's fake has one state, so `pass` and `fail` take
            // effect after `expired`.
            fake.expired();
            fake.pass();
            assert!(verify().await.is_success(), "fake_expired_then_pass");
            fake.expired();
            fake.fail();
            assert_eq!(
                codes(&verify().await),
                [ErrorCode::InvalidInputResponse],
                "fake_expired_then_fail"
            );
        })
        .await;
}

#[tokio::test]
async fn the_dummy_token_is_php_s() {
    // fake_dummy, client_dummy_constant, client_dummy_method, facade_dummy
    let fixtures = group("client");
    assert_eq!(
        case(&fixtures, "client_dummy_constant")["constant"],
        "XXXX.DUMMY.TOKEN.XXXX"
    );
    assert_eq!(case(&fixtures, "client_dummy_method")["dummy"], DUMMY_TOKEN);
    assert_eq!(
        case(&group("fake"), "fake_dummy")["dummy"],
        DUMMY_TOKEN,
        "the fake returns the same token"
    );
}

// ------------------------------------------------------------------ rule.validate.*

#[tokio::test]
async fn a_fake_pass_satisfies_the_rule_s_expectations() {
    // Not a fixture case. PHP's FakeClient passes whatever the rule expects. The port's pass
    // carries no claims, so a rule that expects an action, a hostname or a cdata still passes.
    let rules = [
        Turnstile::new().expect_action("contact"),
        Turnstile::new().expect_hostname("example.com"),
        Turnstile::new().expect_cdata("session-1"),
        Turnstile::new()
            .expect_action("contact")
            .expect_hostname("example.com")
            .expect_cdata("session-1"),
    ];
    for rule in rules {
        let application = support::app(&[], "");
        application
            .scope(async move || {
                testing::fake().await.unwrap();
                Rules::new()
                    .field(FIELD, [rule])
                    .validate(&json!({ FIELD: "tok" }).as_object().cloned().unwrap())
                    .await
                    .expect("a fake pass satisfies the rule's expectations");
            })
            .await;
    }
}

#[tokio::test]
async fn the_fake_refuses_to_install_outside_the_testing_environment() {
    // Not a fixture case. PHP's fake can be installed anywhere. A fake that passes every token
    // must not be one forgotten call away from an open form, so only the testing environment
    // takes it. A name that is merely not `production`, such as a misspelt one, does not.
    for environment in ["production", "prod", "staging", "local"] {
        let server = Server::start(vec![fail("invalid-input-response")]);
        let application = support::app_at(
            &server,
            &[
                ("APP_ENV", environment),
                ("TURNSTILE_SITE_KEY", "0x4AAAAAAA-site-key"),
                ("TURNSTILE_SECRET_KEY", "0x4AAAAAAA-secret-key"),
            ],
            "",
        );
        application
            .scope(async || {
                let error = testing::fake()
                    .await
                    .expect_err("refused outside the testing environment")
                    .to_string();
                assert!(error.contains("APP_ENV=testing"), "{environment}: {error}");
                // Nothing was installed: the client still goes to the network.
                let client = (*laravel::resolve::<TurnstileClient>().await.unwrap()).clone();
                assert_eq!(
                    client.siteverify("tok").await.error_codes(),
                    [ErrorCode::InvalidInputResponse]
                );
                // Removing a fake is always allowed.
                testing::restore().await.expect("restore is never refused");
            })
            .await;
        server.assert_sent_count(1);
    }
}

#[tokio::test]
async fn a_given_reply_is_checked_against_the_rule_s_expectations() {
    // Not a fixture case. Unlike a fake pass, a reply given to the fake carries its claims, so
    // they are checked.
    for (action, shown) in [
        ("login", vec!["An unexpected error occurred.".to_owned()]),
        ("contact", Vec::new()),
    ] {
        let application = support::app(&[], "");
        application
            .scope(async || {
                let reply = laravel_rust_turnstile::SiteverifyResponse::parse(
                    200,
                    format!(r#"{{"success":true,"action":"{action}"}}"#).as_bytes(),
                )
                .expect("a well-formed reply");
                testing::fake().await.unwrap().respond_with(reply);
                let errors = Rules::new()
                    .field(FIELD, [Turnstile::new().expect_action("contact")])
                    .validate(&json!({ FIELD: "tok" }).as_object().cloned().unwrap())
                    .await;
                match errors {
                    Ok(()) => assert!(shown.is_empty(), "the action {action} is rejected"),
                    Err(ValidationError::Invalid(errors)) => {
                        assert_eq!(errors.errors().get(FIELD), Some(&shown), "action {action}");
                    }
                    Err(error) => panic!("validation could not run: {error}"),
                }
            })
            .await;
    }
}

#[tokio::test]
async fn an_action_keeps_the_configured_hostnames() {
    // Not a fixture case. A rule that expects an action used to replace TURNSTILE_HOSTNAMES, which
    // switched the hostname check off. The configured hostnames apply unless the rule names its
    // own.
    let vars = [
        ("TURNSTILE_SECRET_KEY", support::TEST_SECRET),
        ("TURNSTILE_HOSTNAMES", "example.com"),
    ];
    let cases: [(&str, &str, bool, &str); 3] = [
        ("contact", "example.com", true, "the configured hostname"),
        (
            "contact",
            "evil.example",
            false,
            "a hostname that is not configured",
        ),
        ("login", "example.com", false, "the action is wrong"),
    ];
    for (action, hostname, passes, note) in cases {
        let server = Server::start(vec![Step::json(
            200,
            json!({ "success": true, "action": action, "hostname": hostname }),
        )]);
        let application = support::app_at(&server, &vars, "");
        application
            .scope(async || {
                let client = (*laravel::resolve::<TurnstileClient>().await.unwrap()).clone();
                let request = laravel_rust_turnstile::SiteverifyRequest::new("tok").unwrap();
                let expect = laravel_rust_turnstile::Expectations::new().action("contact");
                assert_eq!(
                    client.verify_with(request, &expect).await.is_ok(),
                    passes,
                    "{note}"
                );
            })
            .await;
    }
    // A rule that names a hostname of its own replaces the configured ones.
    let server = Server::start(vec![Step::json(
        200,
        json!({ "success": true, "action": "contact", "hostname": "other.example" }),
    )]);
    let application = support::app_at(&server, &vars, "");
    application
        .scope(async || {
            let client = (*laravel::resolve::<TurnstileClient>().await.unwrap()).clone();
            let request = laravel_rust_turnstile::SiteverifyRequest::new("tok").unwrap();
            let expect = laravel_rust_turnstile::Expectations::new()
                .action("contact")
                .hostname("other.example");
            assert!(
                client.verify_with(request, &expect).await.is_ok(),
                "the rule's own hostname applies"
            );
        })
        .await;
}

#[tokio::test]
async fn a_passing_fake_lets_a_token_through() {
    // validation_pass, validation_fail_with_required_and_fake
    assert_eq!(
        messages(&[], json!({ FIELD: DUMMY_TOKEN }), false, true).await,
        Vec::<String>::new()
    );
    assert_eq!(
        messages(&[], json!({ FIELD: DUMMY_TOKEN }), true, true).await,
        Vec::<String>::new()
    );
}

#[tokio::test]
async fn every_code_gets_its_message() {
    // validation_fail_missing_input_secret, validation_fail_invalid_input_secret,
    // validation_fail_missing_input_response, validation_fail_invalid_input_response,
    // validation_fail_bad_request, validation_fail_timeout_or_duplicate,
    // validation_fail_internal_error, validation_fail_unknown_code
    let cases = [
        (
            "missing-input-secret",
            Messages::en().missing_input_secret.to_string(),
        ),
        (
            "invalid-input-secret",
            Messages::en().invalid_input_secret.to_string(),
        ),
        (
            "missing-input-response",
            Messages::en().missing_input_response.to_string(),
        ),
        (
            "invalid-input-response",
            Messages::en().invalid_input_response.to_string(),
        ),
        ("bad-request", Messages::en().bad_request.to_string()),
        (
            "timeout-or-duplicate",
            Messages::en().timeout_or_duplicate.to_string(),
        ),
        ("internal-error", Messages::en().internal_error.to_string()),
        ("custom-unknown-code", Messages::en().unexpected.to_string()),
    ];
    for (code, message) in cases {
        let application = support::app(&[], "");
        application
            .scope(async || {
                testing::fake().await.unwrap().fail_with([code]);
                let errors = Rules::new()
                    .field(FIELD, [Turnstile::new()])
                    .validate(&json!({ FIELD: "tok" }).as_object().cloned().unwrap())
                    .await
                    .expect_err("a failing verdict rejects the token");
                let ValidationError::Invalid(errors) = errors else {
                    panic!("a failed check, not invalid input");
                };
                assert_eq!(field_messages(&errors), vec![message.clone()], "code {code}");
            })
            .await;
    }
}

fn field_messages(errors: &InvalidInput) -> Vec<String> {
    errors.errors().get(FIELD).cloned().unwrap_or_default()
}

/// The field's messages from validating `input` with the rule, inside the current application.
async fn messages_plain(input: &Value) -> Vec<String> {
    let errors = Rules::new()
        .field(FIELD, [Turnstile::new()])
        .validate(&input.as_object().cloned().unwrap())
        .await
        .expect_err("implicit");
    let ValidationError::Invalid(errors) = errors else {
        panic!("a failed check, not invalid input");
    };
    field_messages(&errors)
}

#[tokio::test]
async fn several_codes_give_the_first_message() {
    // validation_fail_multiple_codes_en, validation_fail_multiple_codes_ar: PHP gives one message
    // per code. The framework's rule reports one, so it is the first code's.
    for (locale, first) in [
        ("en", "The response parameter is invalid or has expired."),
        ("ar", "الرد المطلوب للتحقق من Captcha غير صالح أو انتهت صلاحيته."),
    ] {
        let application = support::app(&[("TURNSTILE_LOCALE", locale)], "");
        application
            .scope(async || {
                testing::fake()
                    .await
                    .unwrap()
                    .fail_with(["invalid-input-response", "bad-request"]);
                let errors = Rules::new()
                    .field(FIELD, [Turnstile::new()])
                    .validate(&json!({ FIELD: "tok" }).as_object().cloned().unwrap())
                    .await
                    .expect_err("rejected");
                let ValidationError::Invalid(errors) = errors else {
                    panic!("a failed check, not invalid input");
                };
                assert_eq!(field_messages(&errors), vec![first.to_owned()], "locale {locale}");
            })
            .await;
    }
}

#[tokio::test]
async fn a_failure_without_codes_still_rejects() {
    // validation_fail_empty_error_codes: the port fails closed where the PHP package does not.
    let application = support::app(&[], "");
    application
        .scope(async || {
            testing::fake().await.unwrap().fail_with(Vec::<ErrorCode>::new());
            let errors = Rules::new()
                .field(FIELD, [Turnstile::new()])
                .validate(&json!({ FIELD: "tok" }).as_object().cloned().unwrap())
                .await
                .expect_err("no codes is still a failure");
            let ValidationError::Invalid(errors) = errors else {
                panic!("a failed check, not invalid input");
            };
            assert_eq!(field_messages(&errors), vec!["An unexpected error occurred."]);
        })
        .await;
}

#[tokio::test]
async fn a_missing_or_blank_token_fails_without_a_request() {
    // validation_input_missing, validation_input_blank, validation_input_whitespace: PHP skips its
    // rule. This rule is implicit, so the token fails.
    let application = support::app(&[], "");
    application
        .scope(async || {
            let fake = testing::fake().await.unwrap();
            // A missing field and a blank one both mean "no token was submitted".
            for input in [json!({}), json!({ FIELD: "" }), json!({ FIELD: "   " })] {
                assert_eq!(
                    messages_plain(&input).await,
                    vec!["The response parameter was not passed."],
                    "{input}"
                );
            }
            fake.assert_nothing_verified();
        })
        .await;
}

#[tokio::test]
async fn a_token_that_is_not_a_string_fails_with_a_message() {
    // validation_input_null, validation_input_array, validation_input_int, validation_input_bool:
    // PHP throws a TypeError on null and an array. Here each is a validation error.
    let application = support::app(&[], "");
    application
        .scope(async || {
            let fake = testing::fake().await.unwrap();
            for input in [
                json!({ FIELD: null }),
                json!({ FIELD: ["a"] }),
                json!({ FIELD: 123 }),
                json!({ FIELD: true }),
            ] {
                let errors = Rules::new()
                    .field(FIELD, [Turnstile::new()])
                    .validate(&input.as_object().cloned().unwrap())
                    .await
                    .expect_err("not a string");
                let ValidationError::Invalid(errors) = errors else {
                    panic!("a failed check, not invalid input");
                };
                assert_eq!(
                    field_messages(&errors),
                    vec!["The response parameter is invalid or has expired."],
                    "{input}"
                );
            }
            fake.assert_nothing_verified();
        })
        .await;
}

#[tokio::test]
async fn token_length_is_bounded() {
    // validation_input_max_2048, validation_input_overlong_2049
    let application = support::app(&[], "");
    application
        .scope(async || {
            let fake = testing::fake().await.unwrap();
            let max = "a".repeat(2048);
            Rules::new()
                .field(FIELD, [Turnstile::new()])
                .validate(&json!({ FIELD: max }).as_object().cloned().unwrap())
                .await
                .expect("2048 bytes is a valid length");
            fake.assert_verified_times(1);
            for size in [2049, 1024 * 1024] {
                assert_eq!(
                    messages_plain(&json!({ FIELD: "a".repeat(size) })).await,
                    vec!["The response parameter is invalid or has expired."]
                );
            }
            assert_eq!(
                messages_plain(&json!({ FIELD: " ".repeat(2049) })).await,
                vec!["The response parameter was not passed."]
            );
            fake.assert_verified_times(1);
        })
        .await;
}

#[tokio::test]
async fn required_first_gives_a_blank_token_the_required_message() {
    // validation_fail_with_required_blank: both validators stop at `required`.
    let shown = messages(&[], json!({ FIELD: "" }), true, true).await;
    assert_eq!(shown.len(), 1, "only `required` reports: {shown:?}");
    assert!(shown[0].to_lowercase().contains("required"), "{shown:?}");
}

#[tokio::test]
async fn the_locale_selects_the_messages_and_they_can_be_replaced() {
    // validation_fail_multiple_codes_fallback_locale,
    // validation_fail_with_published_translation_override, translations.override
    let application = support::app(&[("TURNSTILE_LOCALE", "fr")], "");
    application
        .scope(async || {
            testing::fake()
                .await
                .unwrap()
                .fail_with(["invalid-input-response"]);
            let errors = Rules::new()
                .field(FIELD, [Turnstile::new()])
                .validate(&json!({ FIELD: "tok" }).as_object().cloned().unwrap())
                .await
                .expect_err("rejected");
            let ValidationError::Invalid(errors) = errors else {
                panic!("a failed check, not invalid input");
            };
            // An unsupported locale falls back to English, as PHP's translator does.
            assert_eq!(
                field_messages(&errors),
                vec!["The response parameter is invalid or has expired."]
            );
            // Replacing one message is what publishing a translation does in PHP.
            let mut messages = Messages::en();
            messages.invalid_input_response = std::borrow::Cow::Borrowed("Custom published message.");
            let errors = Rules::new()
                .field(FIELD, [Turnstile::new().with_messages(messages)])
                .validate(&json!({ FIELD: "tok" }).as_object().cloned().unwrap())
                .await
                .expect_err("rejected");
            let ValidationError::Invalid(errors) = errors else {
                panic!("a failed check, not invalid input");
            };
            assert_eq!(field_messages(&errors), vec!["Custom published message."]);
        })
        .await;
}

// ------------------------------------------------------------------ config.*

#[tokio::test]
async fn without_a_secret_every_token_fails_without_a_request() {
    // config.secret, facade_dummy_without_secret: PHP throws a TypeError. The port fails closed.
    let server = Server::start(vec![]);
    let application = support::app_at(&server, &[], "");
    application
        .scope(async || {
            let response = client().await.siteverify("tok").await;
            assert_eq!(codes(&response), [ErrorCode::MissingInputSecret]);
        })
        .await;
    server.assert_nothing_sent();
}

#[tokio::test]
async fn the_site_key_is_read_from_the_environment() {
    // config.site-key
    let application = support::app(&[("TURNSTILE_SITE_KEY", TEST_SITE_KEY)], "");
    application
        .scope(async || {
            assert_eq!(
                client().await.site_key().map(|key| key.as_str()),
                Some(TEST_SITE_KEY)
            );
        })
        .await;
}

// ------------------------------------------------------------------ client.siteverify.*

#[tokio::test]
async fn the_request_is_the_form_php_sends() {
    // siteverify_constructor_secret_bug, siteverify_success_minimal,
    // siteverify_success_full_metadata, facade_siteverify_success
    let server = Server::start(vec![Step::json(
        200,
        json!({
            "success": true,
            "challenge_ts": "2026-12-04T12:00:00.000Z",
            "hostname": "example.com",
            "error-codes": [],
            "action": "login",
            "cdata": "session-123",
            "metadata": { "ephemeral_id": "x:9f78e0ed210960d7693b167e" }
        }),
    )]);
    let application = support::app_at(&server, &[("TURNSTILE_SECRET_KEY", TEST_SECRET)], "");
    application
        .scope(async || {
            let response = client().await.siteverify("tok").await;
            assert!(response.is_success());
            assert_eq!(response.hostname(), Some("example.com"));
            assert_eq!(response.action(), Some("login"));
            assert_eq!(response.cdata(), Some("session-123"));
        })
        .await;
    server.assert_sent_count(1);
    let sent = &server.sent()[0];
    assert_eq!(sent.method, "POST");
    // The path of https://challenges.cloudflare.com/turnstile/v0/siteverify, on the server
    // that stands in for it.
    assert_eq!(sent.target, "/siteverify");
    // PHP posts `application/x-www-form-urlencoded` with `Accept: application/json`.
    assert_eq!(
        sent.header("content-type"),
        Some("application/x-www-form-urlencoded")
    );
    assert_eq!(sent.header("accept"), Some("application/json"));
    // PHP ignores its constructor argument and sends the configured secret. The port has no
    // constructor argument: it sends the configured secret.
    assert_eq!(sent.data()["secret"], TEST_SECRET);
    assert_eq!(sent.data()["response"], "tok");
}

#[tokio::test]
async fn a_failing_verdict_keeps_its_codes_and_is_not_retried() {
    // siteverify_failure_invalid_response, siteverify_failure_multiple_codes,
    // siteverify_http_200_internal_error
    for (reply, expected) in [
        (
            json!({ "success": false, "error-codes": ["invalid-input-response"] }),
            vec![ErrorCode::InvalidInputResponse],
        ),
        (
            json!({ "success": false, "error-codes": ["missing-input-secret", "bad-request"] }),
            vec![ErrorCode::MissingInputSecret, ErrorCode::BadRequest],
        ),
        (
            json!({ "success": false, "error-codes": ["internal-error"] }),
            vec![ErrorCode::InternalError],
        ),
    ] {
        let server = Server::start(vec![Step::json(200, reply.clone())]);
        let application = support::app_at(&server, &[("TURNSTILE_SECRET_KEY", TEST_SECRET)], "");
        application
            .scope(async || {
                let response = client().await.siteverify("tok").await;
                assert_eq!(codes(&response), expected, "{reply}");
            })
            .await;
        server.assert_sent_count(1);
    }
}

#[tokio::test]
async fn a_reply_that_is_not_read_fails_closed_after_one_request() {
    // siteverify_strict_bool_*, siteverify_malformed_json, siteverify_empty_body_200,
    // siteverify_scalar_error_codes, siteverify_object_error_codes, siteverify_trailing_json,
    // siteverify_json_array_body, siteverify_error_code_non_string, siteverify_wrong_case_key,
    // siteverify_contradictory_success_with_codes, siteverify_duplicate_success_keys_*,
    // siteverify_non_empty_metadata_types: the port fails closed where the PHP package does not.
    let replies: Vec<(&str, Value)> = vec![
        ("string_true", json!({ "success": "true", "error-codes": [] })),
        ("int_one", json!({ "success": 1, "error-codes": [] })),
        ("null", json!({ "success": null, "error-codes": [] })),
        ("missing", json!({ "error-codes": [] })),
        ("wrong_case", json!({ "Success": true })),
        (
            "scalar_codes",
            json!({ "success": false, "error-codes": "bad-request" }),
        ),
        (
            "object_codes",
            json!({ "success": false, "error-codes": { "a": "bad-request" } }),
        ),
        (
            "contradictory",
            json!({ "success": true, "error-codes": ["bad-request"] }),
        ),
        (
            "non_string_code",
            json!({ "success": false, "error-codes": [123] }),
        ),
        ("metadata_types", json!({ "success": true, "hostname": 123 })),
    ];
    for (name, reply) in replies {
        let server = Server::start(vec![Step::json(200, reply.clone())]);
        let application = support::app_at(&server, &[("TURNSTILE_SECRET_KEY", TEST_SECRET)], "");
        application
            .scope(async || {
                let response = client().await.siteverify("tok").await;
                assert_eq!(codes(&response), [ErrorCode::InternalError], "{name}");
            })
            .await;
        server.assert_sent_count(1);
    }
}

#[tokio::test]
async fn raw_bodies_are_read_strictly() {
    // siteverify_malformed_json, siteverify_empty_body_200, siteverify_trailing_json,
    // siteverify_json_array_body, siteverify_invalid_utf8_body, siteverify_duplicate_success_keys_*
    let bodies: Vec<(&str, Vec<u8>)> = vec![
        ("not_json", b"not valid json".to_vec()),
        ("empty", Vec::new()),
        (
            "trailing",
            b"{\"success\":true,\"error-codes\":[]} {\"success\":false}".to_vec(),
        ),
        ("array", b"[{\"success\":true}]".to_vec()),
        ("invalid_utf8", b"{\"success\":true}\xff".to_vec()),
        ("duplicate_true", b"{\"success\":true,\"success\":true}".to_vec()),
        (
            "escaped_duplicate",
            b"{\"\\u0073uccess\":true,\"success\":false}".to_vec(),
        ),
    ];
    for (name, body) in bodies {
        let server = Server::start(vec![Step::body(200, body.clone())]);
        let application = support::app_at(&server, &[("TURNSTILE_SECRET_KEY", TEST_SECRET)], "");
        application
            .scope(async || {
                let response = client().await.siteverify("tok").await;
                assert_eq!(codes(&response), [ErrorCode::InternalError], "{name}");
            })
            .await;
        server.assert_sent_count(1);
    }
}

#[tokio::test]
async fn a_non_200_reply_is_not_a_verdict() {
    // siteverify_http_201: PHP requires exactly 200, and so does the port.
    let server = Server::start(vec![Step::json(201, json!({ "success": true }))]);
    let application = support::app_at(&server, &[("TURNSTILE_SECRET_KEY", TEST_SECRET)], "");
    application
        .scope(async || {
            let response = client().await.siteverify("tok").await;
            assert_eq!(codes(&response), [ErrorCode::InternalError]);
        })
        .await;
    server.assert_sent_count(1);
}

#[tokio::test]
async fn only_transient_failures_are_retried_with_one_idempotency_key() {
    // siteverify_http_408_then_200, siteverify_http_429_then_200, siteverify_http_500_then_200,
    // siteverify_connection_error: retried. siteverify_http_400: PHP makes three attempts; the
    // port stops after one.
    for (name, first) in [("408", 408u16), ("429", 429), ("500", 500)] {
        let server = Server::start(vec![Step::body(first, ""), pass()]);
        let application = support::app_at(&server, &[("TURNSTILE_SECRET_KEY", TEST_SECRET)], "");
        application
            .scope(async || {
                assert!(
                    client().await.siteverify("tok").await.is_success(),
                    "{name} then 200"
                );
            })
            .await;
        server.assert_sent_count(2);
        // Every attempt sends the same key, so the retry is not a reused token. It is the UUID
        // Cloudflare asks for.
        let keys: Vec<Option<String>> = server
            .sent()
            .iter()
            .map(|request| request.field("idempotency_key"))
            .collect();
        assert_eq!(keys.len(), 2);
        assert_eq!(keys[0], keys[1], "{name}");
        assert!(
            keys[0].as_deref().is_some_and(|key| key.len() == 36),
            "{name}: {:?}",
            keys[0]
        );
    }

    let server = Server::start(vec![Step::body(400, ""), pass()]);
    let application = support::app_at(&server, &[("TURNSTILE_SECRET_KEY", TEST_SECRET)], "");
    application
        .scope(async || {
            let response = client().await.siteverify("tok").await;
            assert_eq!(codes(&response), [ErrorCode::InternalError]);
        })
        .await;
    // A permanent status is not retried: the pass a second attempt would read is never asked for.
    server.assert_sent_count(1);
}

#[tokio::test]
async fn exhausted_attempts_fail_closed() {
    // siteverify_http_500_exhausted, siteverify_connection_error
    let server = Server::start(vec![
        Step::body(500, ""),
        Step::body(500, ""),
        Step::body(500, ""),
        pass(),
    ]);
    let application = support::app_at(&server, &[("TURNSTILE_SECRET_KEY", TEST_SECRET)], "");
    application
        .scope(async || {
            let response = client().await.siteverify("tok").await;
            assert_eq!(codes(&response), [ErrorCode::InternalError]);
        })
        .await;
    // Three attempts in total, as PHP. A fourth would have read the pass.
    server.assert_sent_count(3);
}

#[tokio::test]
async fn a_permanent_secret_error_is_its_own_message() {
    // validation_fail_invalid_input_secret through the rule's logging path
    let application = support::app(&[], "");
    application
        .scope(async || {
            testing::fake().await.unwrap().fail_with(["invalid-input-secret"]);
            let errors = Rules::new()
                .field(FIELD, [Turnstile::new()])
                .validate(&json!({ FIELD: "tok" }).as_object().cloned().unwrap())
                .await
                .expect_err("rejected");
            let ValidationError::Invalid(errors) = errors else {
                panic!("a failed check, not invalid input");
            };
            assert_eq!(
                field_messages(&errors),
                vec!["The secret parameter was invalid or did not exist."]
            );
        })
        .await;
}

// ------------------------------------------------------------------ translations.*

#[tokio::test]
async fn the_messages_are_the_php_package_s() {
    // translation_en_*, translation_ar_*
    let cases = group("translations")["cases"].as_array().unwrap().clone();
    assert_eq!(cases.len(), 16);
    for fixture in &cases {
        let locale = fixture["locale"].as_str().unwrap();
        let key = fixture["key"].as_str().unwrap();
        let expected = fixture["message"].as_str().unwrap();
        let messages = Messages::for_locale(locale.parse().unwrap());
        assert_eq!(
            messages.for_code(&ErrorCode::from(key)),
            expected,
            "{locale}/{key}"
        );
    }
}

// ------------------------------------------------------------------ views.*

#[cfg(feature = "minijinja")]
#[tokio::test]
async fn the_script_tag_matches_php() {
    // view_scripts_default
    let html = render(&[], "{{ turnstile_scripts() }}")
        .await
        .expect("the script tag");
    assert_eq!(
        html,
        "<script src=\"https://challenges.cloudflare.com/turnstile/v0/api.js\" async defer></script>"
    );
}

#[cfg(feature = "minijinja")]
#[tokio::test]
async fn a_load_callback_goes_into_the_script_s_address() {
    // Not a fixture case. PHP prints an `onload` attribute as it is given, which a Content
    // Security Policy that forbids inline handlers blocks. The port uses Cloudflare's own
    // load-callback parameter, and takes only a plain function name.
    let html = render(&[], r#"{{ turnstile_scripts(onload="initWidget") }}"#)
        .await
        .expect("a plain function name");
    assert_eq!(
        html,
        "<script src=\"https://challenges.cloudflare.com/turnstile/v0/api.js?onload=initWidget\" async defer></script>"
    );
    for bad in ["alert(1)", "a b", "", "a.b", "a();x"] {
        let outcome = render(&[], &format!(r#"{{{{ turnstile_scripts(onload='{bad}') }}}}"#)).await;
        assert!(outcome.is_err(), "onload {bad:?} must be refused");
    }
    // Left out, like any attribute that is `false` or `none`.
    for left_out in ["false", "none"] {
        let html = render(&[], &format!("{{{{ turnstile_scripts(onload={left_out}) }}}}"))
            .await
            .expect("no callback");
        assert_eq!(
            html,
            "<script src=\"https://challenges.cloudflare.com/turnstile/v0/api.js\" async defer></script>",
            "{left_out}"
        );
    }
}

#[cfg(feature = "minijinja")]
#[tokio::test]
async fn a_nonce_reaches_the_script_tag() {
    // view_scripts_nonce: PHP passes a nonce attribute through.
    let html = render(&[], r#"{{ turnstile_scripts(nonce="abc123") }}"#)
        .await
        .expect("script tag");
    assert!(html.contains(" nonce=\"abc123\""), "{html}");
}

#[cfg(feature = "minijinja")]
#[tokio::test]
async fn the_request_nonce_reaches_the_script_tag_automatically() {
    async fn page() -> laravel::view::View {
        laravel::view::use_csp_nonce("from-request");
        laravel::view::view("probe", ())
    }

    let application = support::application(
        None,
        &[],
        "probe",
        "{{ turnstile_scripts() }}",
        Some(Box::new(|router| {
            router.get("/nonce", page);
            router.get("/without-nonce", || async { laravel::view::view("probe", ()) });
        })),
    );
    use laravel::testing::MakesHttpRequests as _;
    application
        .get("/nonce")
        .await
        .assert_ok()
        .assert_see_html(r#" nonce="from-request""#);
    application
        .get("/without-nonce")
        .await
        .assert_ok()
        .assert_dont_see("nonce=");
}

#[cfg(feature = "minijinja")]
#[tokio::test]
async fn a_mapping_of_attributes_takes_its_names_as_written() {
    // Not a fixture case. A keyword argument cannot contain `-`, so `attrs={..}` is how a
    // template names an attribute exactly as written, next to the `_` form of the others.
    let html = render(
        &[("TURNSTILE_SITE_KEY", TEST_SITE_KEY)],
        r#"{{ turnstile_widget(attrs={"data-theme": "dark", "aria-label": "Human check"}, data_size="compact") }}"#,
    )
    .await
    .expect("attributes");
    assert_eq!(
        html,
        format!(
            "<div data-sitekey=\"{TEST_SITE_KEY}\" class=\"cf-turnstile\" data-theme=\"dark\" aria-label=\"Human check\" data-size=\"compact\" data-language=\"en\"></div>"
        )
    );
    // The mapping alone, and as the positional argument.
    for template in [
        r#"{{ turnstile_widget(attrs={"data-theme": "dark"}) }}"#,
        r#"{{ turnstile_widget({"data-theme": "dark"}) }}"#,
    ] {
        let html = render(&[("TURNSTILE_SITE_KEY", TEST_SITE_KEY)], template)
            .await
            .expect("a mapping");
        assert!(
            html.ends_with(r#" data-theme="dark" data-language="en"></div>"#),
            "{template}: {html}"
        );
    }
    // Not a mapping is a template error, where an attribute named `attrs` would be printed.
    assert!(
        render(
            &[("TURNSTILE_SITE_KEY", TEST_SITE_KEY)],
            r#"{{ turnstile_widget(attrs="dark") }}"#
        )
        .await
        .is_err()
    );
    // Both forms at once is an error too, rather than one quietly winning.
    assert!(
        render(
            &[("TURNSTILE_SITE_KEY", TEST_SITE_KEY)],
            r#"{{ turnstile_widget({"data-theme": "dark"}, attrs={"data-theme": "light"}) }}"#
        )
        .await
        .is_err()
    );
    // Both forms at once is an error whatever the positional mapping holds, an empty one too.
    assert!(
        render(
            &[("TURNSTILE_SITE_KEY", TEST_SITE_KEY)],
            r#"{{ turnstile_widget({}, attrs={"data-theme": "dark"}) }}"#
        )
        .await
        .is_err()
    );
    // A keyword set to `none` never reaches the function: the template engine drops it before
    // the call. So `attrs=none` beside the argument is the argument alone, and is no error.
    let with_none = render(
        &[("TURNSTILE_SITE_KEY", TEST_SITE_KEY)],
        r#"{{ turnstile_widget({"data-theme": "dark"}, attrs=none) }}"#,
    )
    .await
    .expect("the keyword `none` is dropped");
    assert!(
        with_none.ends_with(r#" data-theme="dark" data-language="en"></div>"#),
        "{with_none}"
    );
    // `attrs=none` on its own is no attribute either.
    let html = render(
        &[("TURNSTILE_SITE_KEY", TEST_SITE_KEY)],
        r#"{{ turnstile_widget(attrs=none) }}"#,
    )
    .await
    .expect("no attributes");
    assert!(
        html.ends_with(r#"class="cf-turnstile" data-language="en"></div>"#),
        "{html}"
    );
}

#[cfg(feature = "minijinja")]
#[tokio::test]
async fn a_number_is_a_value_not_a_flag() {
    // Not a fixture case. In a template `0` compares equal to `false` and `1` to `true`. A number
    // is a value: it is printed, and never dropped as `false` or printed alone as `true`.
    for template in [
        r#"{{ turnstile_widget(tabindex=0, data_size=1) }}"#,
        r#"{{ turnstile_widget(attrs={"tabindex": 0, "data-size": 1}) }}"#,
    ] {
        let html = render(&[("TURNSTILE_SITE_KEY", TEST_SITE_KEY)], template)
            .await
            .expect("numbers");
        assert!(
            html.ends_with(r#" tabindex="0" data-size="1" data-language="en"></div>"#),
            "{template}: {html}"
        );
    }
    // The booleans are what they were.
    let html = render(
        &[("TURNSTILE_SITE_KEY", TEST_SITE_KEY)],
        r#"{{ turnstile_widget(tabindex=true, data_size=false) }}"#,
    )
    .await
    .expect("booleans");
    assert!(html.ends_with(r#" tabindex data-language="en"></div>"#), "{html}");
}

#[cfg(feature = "minijinja")]
#[tokio::test]
async fn an_attribute_given_twice_is_an_error() {
    // Not a fixture case. The two spellings of one name are one attribute. A keyword repeated
    // in one call is not among them: the template engine keeps the last value before the
    // function is called.
    for template in [
        r#"{{ turnstile_widget(attrs={"data-theme": "a"}, data_theme="b") }}"#,
        r#"{{ turnstile_scripts(attrs={"data-x": "a"}, data_x="b") }}"#,
        r#"{{ turnstile_widget(attrs={"class": "a"}, class="b") }}"#,
        r#"{{ turnstile_scripts(attrs={"nonce": "a"}, nonce="b") }}"#,
        r#"{{ turnstile_scripts(attrs={"onload": "a"}, onload="b") }}"#,
    ] {
        let error = render(&[("TURNSTILE_SITE_KEY", TEST_SITE_KEY)], template)
            .await
            .expect_err("given twice");
        assert!(error.contains("twice"), "{template}: {error}");
    }
}

#[cfg(feature = "minijinja")]
#[tokio::test]
async fn true_gives_an_attribute_with_no_value_and_false_leaves_it_out() {
    // Not a fixture case. One rule for both tags, as Laravel's own attribute bag has it.
    let script =
        "<script src=\"https://challenges.cloudflare.com/turnstile/v0/api.js\" async defer></script>";
    for left_out in ["false", "none"] {
        let html = render(
            &[],
            &format!("{{{{ turnstile_scripts(data_x={left_out}, nonce={left_out}, onload={left_out}) }}}}"),
        )
        .await
        .expect("left out");
        assert_eq!(html, script, "{left_out}");
    }
    let html = render(&[], r#"{{ turnstile_scripts(crossorigin=true) }}"#)
        .await
        .expect("no value");
    assert!(html.ends_with(r#" crossorigin></script>"#), "{html}");

    let widget =
        format!("<div data-sitekey=\"{TEST_SITE_KEY}\" class=\"cf-turnstile\" data-language=\"en\"></div>");
    for left_out in ["false", "none"] {
        let html = render(
            &[("TURNSTILE_SITE_KEY", TEST_SITE_KEY)],
            &format!("{{{{ turnstile_widget(data_x={left_out}, class={left_out}) }}}}"),
        )
        .await
        .expect("left out");
        assert_eq!(html, widget, "{left_out}");
    }
    let html = render(
        &[("TURNSTILE_SITE_KEY", TEST_SITE_KEY)],
        r#"{{ turnstile_widget(data_x=true) }}"#,
    )
    .await
    .expect("no value");
    assert_eq!(
        html,
        format!(
            "<div data-sitekey=\"{TEST_SITE_KEY}\" class=\"cf-turnstile\" data-x data-language=\"en\"></div>"
        )
    );

    // What takes a value or a name takes no `true`.
    for template in [
        r#"{{ turnstile_scripts(nonce=true) }}"#,
        r#"{{ turnstile_scripts(onload=true) }}"#,
        r#"{{ turnstile_widget(class=true) }}"#,
        r#"{{ turnstile_widget(data_callback=true) }}"#,
    ] {
        let error = render(&[("TURNSTILE_SITE_KEY", TEST_SITE_KEY)], template)
            .await
            .expect_err("`true` where a value or a name is needed");
        assert!(!error.is_empty(), "{template}");
    }
}

#[cfg(feature = "minijinja")]
#[tokio::test]
async fn the_widget_matches_php_for_the_documented_options() {
    // view_widget_default, view_widget_custom_class, view_widget_action, view_widget_cdata,
    // view_widget_callback, view_widget_expired_callback, view_widget_error_callback,
    // view_widget_theme, view_widget_tabindex, view_widget_all_documented_options
    let html = render(
        &[("TURNSTILE_SITE_KEY", TEST_SITE_KEY)],
        "{{ turnstile_widget() }}",
    )
    .await
    .expect("widget");
    assert_eq!(
        html,
        format!("<div data-sitekey=\"{TEST_SITE_KEY}\" class=\"cf-turnstile\" data-language=\"en\"></div>")
    );

    let html = render(
        &[("TURNSTILE_SITE_KEY", TEST_SITE_KEY)],
        r#"{{ turnstile_widget(class="extra-class", data_theme="dark", data_tabindex="1") }}"#,
    )
    .await
    .expect("widget with options");
    assert_eq!(
        html,
        format!(
            "<div data-sitekey=\"{TEST_SITE_KEY}\" class=\"cf-turnstile extra-class\" data-theme=\"dark\" data-tabindex=\"1\" data-language=\"en\"></div>"
        )
    );
}

#[cfg(feature = "minijinja")]
#[tokio::test]
async fn a_widget_without_a_site_key_is_an_error() {
    // view_widget_missing_site_key: PHP renders an empty data-sitekey. The port refuses.
    let error = render(&[], "{{ turnstile_widget() }}")
        .await
        .expect_err("no site key");
    assert!(error.contains("TURNSTILE_SITE_KEY"), "{error}");
}

#[cfg(feature = "minijinja")]
#[tokio::test]
async fn attributes_the_builders_refuse_are_template_errors() {
    // view_scripts_duplicate_src, view_scripts_event_handler, view_widget_event_handler,
    // view_widget_overrides_sitekey: PHP prints these. The port refuses them.
    for template in [
        r#"{{ turnstile_scripts(src="https://evil.example/api.js") }}"#,
        r#"{{ turnstile_scripts(attrs={"onload": "alert(1)"}) }}"#,
        r#"{{ turnstile_widget(attrs={"onclick": "alert(1)"}) }}"#,
        r#"{{ turnstile_widget(data_sitekey="2x00000000000000000000AB") }}"#,
    ] {
        let error = render(&[("TURNSTILE_SITE_KEY", TEST_SITE_KEY)], template)
            .await
            .expect_err("refused");
        assert!(!error.is_empty(), "{template}");
    }
}

#[cfg(feature = "minijinja")]
#[tokio::test]
async fn values_are_escaped() {
    // view_scripts_escaping, view_widget_escaping, view_widget_site_key_escaping
    let html = render(&[], r#"{{ turnstile_scripts(data_x='a"b<c>&d') }}"#)
        .await
        .expect("escaped");
    assert!(html.contains("data-x=\"a&quot;b&lt;c&gt;&amp;d\""), "{html}");

    let html = render(
        &[("TURNSTILE_SITE_KEY", "1x0000<>&\"AA")],
        r#"{{ turnstile_widget(data_action='a"b<c>&d') }}"#,
    )
    .await
    .expect("escaped");
    assert!(
        html.contains("data-sitekey=\"1x0000&lt;&gt;&amp;&quot;AA\""),
        "{html}"
    );
    assert!(html.contains("data-action=\"a&quot;b&lt;c&gt;&amp;d\""), "{html}");
}

#[cfg(feature = "minijinja")]
#[tokio::test]
async fn an_id_is_rendered_and_callbacks_are_checked() {
    // view_widget_custom_id: PHP drops the id. The port renders it as an ordinary attribute.
    // view_widget_invalid_id_*, view_widget_id_trailing_newline, view_widget_id_leading_digit,
    // view_widget_id_empty: PHP throws on the id. The port has no Livewire script, so an id is
    // plain text; a callback name is what it checks instead.
    let html = render(
        &[("TURNSTILE_SITE_KEY", TEST_SITE_KEY)],
        r#"{{ turnstile_widget(id="my_widget") }}"#,
    )
    .await
    .expect("id is an attribute");
    assert!(
        html.ends_with(" id=\"my_widget\" data-language=\"en\"></div>"),
        "{html}"
    );

    for callback in ["invalid id", "invalid-id", "custom_id\n", "1abc", ""] {
        let error = render(
            &[("TURNSTILE_SITE_KEY", TEST_SITE_KEY)],
            &format!(r#"{{{{ turnstile_widget(data_callback='{callback}') }}}}"#),
        )
        .await;
        assert!(error.is_err(), "callback {callback:?}");
    }
}

#[cfg(feature = "minijinja")]
#[tokio::test]
async fn there_is_no_livewire_script() {
    // view_widget_wire_model, view_widget_wire_model_custom_id, view_widget_wire_model_nonce,
    // view_widget_wire_model_callback_precedence, view_widget_wire_model_escaping: PHP emits a
    // Livewire <script>. The port has no Livewire, so it emits no script.
    let outcome = render(
        &[("TURNSTILE_SITE_KEY", TEST_SITE_KEY)],
        r#"{{ turnstile_widget(attrs={"wire:model": "captcha"}) }}"#,
    )
    .await;
    assert!(
        outcome.is_err(),
        "wire:model is not an attribute this port renders: {outcome:?}"
    );
}

#[cfg(feature = "minijinja")]
#[tokio::test]
async fn the_fixture_elements_match_what_the_templates_render() {
    // The tokenizer the fixtures use, checked against the fixture's own `elements`, then the same
    // tokenizer on what this port renders.
    let fixtures = group("views");
    for id in [
        "view_scripts_default",
        "view_widget_default",
        "view_widget_custom_class",
    ] {
        let fixture = case(&fixtures, id);
        let html = fixture["html"].as_str().unwrap();
        assert_eq!(&tokenize(html), &fixture["elements"], "{id}");
    }

    let rendered = render(
        // With no supported application language the widget matches PHP exactly.
        &[("TURNSTILE_SITE_KEY", TEST_SITE_KEY), ("APP_LOCALE", "zz")],
        "{{ turnstile_widget() }}",
    )
    .await
    .expect("widget");
    assert_eq!(
        tokenize(&rendered),
        case(&fixtures, "view_widget_default")["elements"]
    );
    let rendered = render(&[], "{{ turnstile_scripts() }}")
        .await
        .expect("script tag");
    assert_eq!(
        tokenize(&rendered),
        case(&fixtures, "view_scripts_default")["elements"]
    );
}

/// The tokenizer the fixture generator uses: every start tag with its attributes in order, values
/// decoded, and the raw text of an element up to its closing tag.
#[cfg(feature = "minijinja")]
fn tokenize(html: &str) -> Value {
    let mut elements = Vec::new();
    let bytes = html.as_bytes();
    let mut index = 0;
    while index < bytes.len() && bytes[index] != b'<' {
        index += 1;
    }
    let mut rest = &html[index..];
    while let Some(open) = rest.find('<') {
        let after = &rest[open + 1..];
        let first = after.as_bytes().first().copied();
        if first.is_none_or(|byte| !(byte.is_ascii_alphabetic())) {
            rest = &after[1..];
            continue;
        }
        let Some(close) = find_tag_end(after) else { break };
        let tag = &after[..close];
        let (name, attributes) = tag.split_once(char::is_whitespace).unwrap_or((tag, ""));
        let attributes = attributes.trim_end_matches('/');
        elements.push(json!({
            "tag": name.to_ascii_lowercase(),
            "attributes": attribute_pairs(attributes),
        }));
        rest = &after[close + 1..];
    }
    json!(elements)
}

/// The index of the `>` that closes a start tag, inside quoted values.
#[cfg(feature = "minijinja")]
fn find_tag_end(tag: &str) -> Option<usize> {
    let mut quote = None;
    for (index, c) in tag.char_indices() {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (None, '"') => quote = Some('"'),
            (None, '>') => return Some(index),
            _ => {}
        }
    }
    None
}

#[cfg(feature = "minijinja")]
fn attribute_pairs(text: &str) -> Vec<Value> {
    // As the generator's regex: a name, then optionally `="..."` with any bytes but `"` inside.
    let mut pairs = Vec::new();
    let mut rest = text;
    while !rest.trim().is_empty() {
        rest = rest.trim_start();
        let name_end = rest
            .find(|c: char| c.is_whitespace() || c == '=')
            .unwrap_or(rest.len());
        let name = &rest[..name_end];
        rest = &rest[name_end..];
        let value = if let Some(after) = rest.strip_prefix('=') {
            let quoted = after.strip_prefix('"').expect("a quoted value");
            let end = quoted.find('"').expect("a closing quote");
            rest = &quoted[end + 1..];
            Some(decode(&quoted[..end]))
        } else {
            None
        };
        pairs.push(json!([name, value]));
    }
    pairs
}

/// The entities Blade escapes, as PHP's `html_entity_decode` reads them back.
#[cfg(feature = "minijinja")]
fn decode(value: &str) -> String {
    value
        .replace("&quot;", "\"")
        .replace("&#039;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&")
}

#[cfg(feature = "minijinja")]
#[tokio::test]
async fn widget_language_follows_supported_languages_only() {
    for (locale, expected) in [("fr_CA", Some("fr")), ("zh_TW", Some("zh-tw")), ("zz", None)] {
        let vars = [("TURNSTILE_SITE_KEY", TEST_SITE_KEY), ("APP_LOCALE", locale)];
        let html = render(&vars, "{{ turnstile_widget() }}").await.unwrap();
        assert_eq!(html.contains("data-language="), expected.is_some());
        if let Some(code) = expected {
            assert!(html.contains(&format!("data-language=\"{code}\"")));
        }
        let html = render(&vars, r#"{{ turnstile_widget(data_language="auto") }}"#)
            .await
            .unwrap();
        assert_eq!(html.matches("data-language=").count(), 1);
        assert!(html.contains(r#"data-language="auto""#));
    }
}

#[tokio::test]
async fn validation_follows_application_language_unless_overridden() {
    for (vars, expected) in [
        (vec![("APP_LOCALE", "ar_EG")], Messages::ar()),
        (
            vec![("APP_LOCALE", "ar_EG"), ("TURNSTILE_LOCALE", "en")],
            Messages::en(),
        ),
    ] {
        assert_eq!(
            messages(&vars, json!({}), false, true).await,
            vec![expected.missing_input_response.to_string()]
        );
    }
}
