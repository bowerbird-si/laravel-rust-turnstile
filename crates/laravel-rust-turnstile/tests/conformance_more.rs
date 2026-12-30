//! The fixture cases the first conformance file did not reach: the client's container binding and
//! response shape, the facade's entry points, and the reply and view details that round out the
//! matrix. Every test names the cases it proves.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "a conformance failure panics with the case id"
)]

use laravel::validation::{Rules, ValidationError};
use laravel_rust_turnstile::{
    DUMMY_TOKEN, ErrorCode, SiteverifyResponse, Turnstile, TurnstileClient, testing,
};
use serde_json::json;

mod support;

use support::server::{Server, Step, pass};
use support::{TEST_SECRET, case, group};
#[cfg(feature = "minijinja")]
use support::{TEST_SITE_KEY, render};

const FIELD: &str = "cf-turnstile-response";

async fn client() -> TurnstileClient {
    (*laravel::resolve::<TurnstileClient>().await.unwrap()).clone()
}

// ------------------------------------------------------------------ client.interface, response.*

#[tokio::test]
async fn the_client_is_one_scoped_service_named_by_the_interface() {
    // client_interface_binding: PHP binds ClientInterface to a scoped Client, so two resolutions
    // give the same instance. The port registers one TurnstileClient per application.
    let server = Server::start(vec![pass(), pass()]);
    let application = support::app_at(&server, &[("TURNSTILE_SECRET_KEY", TEST_SECRET)], "");
    application
        .scope(async || {
            let first = client().await;
            let second = client().await;
            assert!(first.siteverify("tok").await.is_success());
            assert!(second.siteverify("tok").await.is_success());
            // A fake installed through one handle is seen by the other: they share their state.
            testing::fake().await.unwrap().fail();
            assert_eq!(
                second.siteverify("tok").await.error_codes(),
                [ErrorCode::InvalidInputResponse]
            );
        })
        .await;
    // Two requests reached the server. A third, the faked one, would have read a pass and
    // passed, and the fake's failure says it was the fake that answered.
    server.assert_sent_count(2);
}

#[test]
fn the_service_takes_a_token_as_the_interface_does() {
    // client_interface_shape: ClientInterface declares one method, siteverify(string $response),
    // and one constant. `dummy()` is on Client and FakeClient, not on the interface.
    let fixtures = group("client");
    let shape = case(&fixtures, "client_interface_shape");
    let methods = shape["interface_methods"].as_array().unwrap();
    assert_eq!(methods.len(), 1, "PHP's interface has one method");
    assert_eq!(methods[0]["name"], "siteverify");
    assert_eq!(methods[0]["parameters"][0]["type"], "string");
    assert_eq!(
        shape["interface_constants"]["RESPONSE_DUMMY_TOKEN"], DUMMY_TOKEN,
        "the dummy token is the interface's constant"
    );
    // PHP's constructor takes the secret, and never reads it (client.constructor-secret). The
    // port's service takes the whole configuration instead.
    let constructor = shape["client_constructor"].as_array().unwrap();
    assert_eq!(constructor[0]["name"], "secret");
    // That `siteverify` takes text is what every other test proves by calling it with a `&str`.
}

#[tokio::test]
async fn the_response_shape_is_php_s() {
    // response_construct_public_fields, response_success_factory, response_failure_default,
    // response_failure_with_codes, response_to_array
    let fixtures = group("client");
    let expected = |id: &str| -> serde_json::Value { case(&fixtures, id)["to_array"].clone() };

    assert_eq!(
        serde_json::to_value(SiteverifyResponse::success()).unwrap(),
        expected("response_success_factory")
    );
    assert_eq!(
        serde_json::to_value(SiteverifyResponse::failure(Vec::<ErrorCode>::new())).unwrap(),
        expected("response_failure_default")
    );
    assert_eq!(
        serde_json::to_value(SiteverifyResponse::failure(["bad-request", "internal-error"])).unwrap(),
        expected("response_failure_with_codes")
    );
    // response_failure_as_arrayable: the two keys, in PHP's order.
    assert_eq!(
        serde_json::to_string(&SiteverifyResponse::failure(["invalid-input-response"])).unwrap(),
        r#"{"success":false,"error-codes":["invalid-input-response"]}"#
    );
    // response_construct_public_fields: `success` and `errorCodes` are readable on every response.
    let response = SiteverifyResponse::parse(200, br#"{"success":false,"error-codes":["bad-request"]}"#)
        .expect("a well-formed failure");
    assert!(!response.is_success());
    assert_eq!(response.error_codes(), [ErrorCode::BadRequest]);
}

// ------------------------------------------------------------------ facade.turnstile

#[tokio::test]
async fn the_facade_entry_points_have_their_equivalents() {
    // facade_dummy, facade_fake, facade_fake_fail, facade_siteverify_success
    let server = Server::start(vec![pass()]);
    let application = support::app_at(&server, &[("TURNSTILE_SECRET_KEY", TEST_SECRET)], "");
    application
        .scope(async || {
            assert_eq!(DUMMY_TOKEN, "XXXX.DUMMY.TOKEN.XXXX", "facade_dummy");
            assert!(
                client()
                    .await
                    .siteverify("XXXX.DUMMY.TOKEN.XXXX")
                    .await
                    .is_success()
            );

            let fake = testing::fake().await.unwrap();
            assert_eq!(
                DUMMY_TOKEN, "XXXX.DUMMY.TOKEN.XXXX",
                "facade_fake: the fake's dummy"
            );
            assert!(
                client()
                    .await
                    .siteverify("XXXX.DUMMY.TOKEN.XXXX")
                    .await
                    .is_success()
            );
            fake.fail();
            assert_eq!(
                client()
                    .await
                    .siteverify("XXXX.DUMMY.TOKEN.XXXX")
                    .await
                    .error_codes(),
                [ErrorCode::InvalidInputResponse],
                "facade_fake_fail"
            );
        })
        .await;
    // One request reached the server, before the fake was installed. The two the fake answered
    // did not: the server has no second reply, so either would have failed instead.
    server.assert_sent_count(1);
}

// ------------------------------------------------------------------ the client on the wire

#[tokio::test]
async fn a_failure_with_no_codes_is_still_a_failure() {
    // siteverify_failure_empty_error_codes, siteverify_failure_missing_error_codes
    for body in [
        json!({ "success": false, "error-codes": [] }),
        json!({ "success": false }),
    ] {
        let server = Server::start(vec![Step::json(200, body.clone())]);
        let application = support::app_at(&server, &[("TURNSTILE_SECRET_KEY", TEST_SECRET)], "");
        application
            .scope(async || {
                let response = client().await.siteverify("tok").await;
                assert!(!response.is_success(), "{body}");
                assert!(response.error_codes().is_empty(), "{body}");
            })
            .await;
        server.assert_sent_count(1);
    }
}

#[tokio::test]
async fn the_content_type_does_not_decide() {
    // siteverify_text_html_content_type, siteverify_no_content_type: the body is read whatever its
    // Content-Type, as PHP reads it.
    for content_type in [Some("text/html"), None] {
        let mut reply = Step::json(200, json!({ "success": true }));
        if let Some(content_type) = content_type {
            reply = reply.with_header("Content-Type", content_type);
        }
        // The reply has a Content-Type only where the case gives one.
        let server = Server::start(vec![reply]);
        let application = support::app_at(&server, &[("TURNSTILE_SECRET_KEY", TEST_SECRET)], "");
        application
            .scope(async || {
                assert!(
                    client().await.siteverify("tok").await.is_success(),
                    "Content-Type {content_type:?}"
                );
            })
            .await;
    }
}

#[tokio::test]
async fn a_reply_over_the_cap_is_not_read_as_a_pass() {
    // siteverify_oversized_body
    let padding = "x".repeat(laravel_rust_turnstile::MAX_RESPONSE_BYTES);
    let body = format!(r#"{{"success":true,"error-codes":[],"padding":"{padding}"}}"#);
    let server = Server::start(vec![Step::body(200, body)]);
    let application = support::app_at(&server, &[("TURNSTILE_SECRET_KEY", TEST_SECRET)], "");
    application
        .scope(async || {
            let response = client().await.siteverify("tok").await;
            assert_eq!(response.error_codes(), [ErrorCode::InternalError]);
        })
        .await;
    server.assert_sent_count(1);
}

#[tokio::test]
async fn a_redirect_is_not_followed() {
    // siteverify_http_302: PHP follows the redirect. The port does not.
    let target = Server::start(vec![pass()]);
    let location = format!("http://{}/redirect", target.address());
    let server = Server::start(vec![Step::json(302, json!({})).with_header("Location", location)]);
    let application = support::app_at(&server, &[("TURNSTILE_SECRET_KEY", TEST_SECRET)], "");
    application
        .scope(async || {
            let response = client().await.siteverify("tok").await;
            assert_eq!(response.error_codes(), [ErrorCode::InternalError]);
        })
        .await;
    // PHP records eighteen requests here. The port makes one, and the target gets none: it has
    // a pass ready, which a followed redirect would have read.
    server.assert_sent_count(1);
    target.assert_nothing_sent();
}

#[tokio::test]
async fn an_empty_or_special_token_needs_no_request() {
    // siteverify_empty_token, siteverify_long_token_2048, siteverify_unicode_token,
    // siteverify_control_char_token
    let server = Server::start(vec![pass()]);
    let application = support::app_at(&server, &[("TURNSTILE_SECRET_KEY", TEST_SECRET)], "");
    application
        .scope(async || {
            let client = client().await;
            // PHP sends an empty token. The port does not send it, and reports it missing.
            assert_eq!(
                client.siteverify("").await.error_codes(),
                [ErrorCode::MissingInputResponse]
            );
            // A 2048-byte token is a valid length, and is sent.
            assert!(client.siteverify(&"a".repeat(2048)).await.is_success());
            // Multibyte and control characters cannot be a token. PHP sends them; the port does
            // not.
            assert_eq!(
                client.siteverify("t\u{f8}k\u{e9}n").await.error_codes(),
                [ErrorCode::InvalidInputResponse]
            );
            assert_eq!(
                client.siteverify("a\tb\nc\r\0d\u{b}e").await.error_codes(),
                [ErrorCode::InvalidInputResponse]
            );
        })
        .await;
    // One request: the 2048-byte token, and no other. The server has one pass, so a request
    // for any of the others would have got a closed connection and a failure.
    server.assert_sent_count(1);
    assert_eq!(
        server.sent()[0].field("response").as_deref().map(str::len),
        Some(2048)
    );
}

#[tokio::test]
async fn without_a_secret_the_dummy_token_is_still_available_and_nothing_is_sent() {
    // siteverify_missing_config_secret, siteverify_dummy_token
    assert_eq!(DUMMY_TOKEN, "XXXX.DUMMY.TOKEN.XXXX");
    let server = Server::start(vec![]);
    let application = support::app_at(&server, &[], "");
    application
        .scope(async || {
            assert_eq!(
                client().await.siteverify("tok").await.error_codes(),
                [ErrorCode::MissingInputSecret]
            );
        })
        .await;
    server.assert_nothing_sent();
}

// ------------------------------------------------------------------ rule details

#[tokio::test]
async fn the_arabic_messages_name_their_codes() {
    // validation_fail_ar_single_code, validation_fail_ar_unknown_code
    for (code, expected) in [
        ("timeout-or-duplicate", "تم استخدام رد Captcha هذا مسبقًا."),
        (
            "custom-unknown-code",
            "حدث خطأ غير متوقع أثناء التحقق من Captcha.",
        ),
    ] {
        let application = support::app(&[("TURNSTILE_LOCALE", "ar")], "");
        application
            .scope(async || {
                testing::fake().await.unwrap().fail_with([code]);
                let errors = Rules::new()
                    .field(FIELD, [Turnstile::new()])
                    .validate(&json!({ FIELD: "tok" }).as_object().cloned().unwrap())
                    .await
                    .expect_err("rejected");
                let ValidationError::Invalid(errors) = errors else {
                    panic!("a failed check, not invalid input");
                };
                assert_eq!(
                    errors.errors().get(FIELD),
                    Some(&vec![expected.to_owned()]),
                    "code {code}"
                );
            })
            .await;
    }
}

// ------------------------------------------------------------------ views, the rest

#[cfg(feature = "minijinja")]
#[tokio::test]
async fn the_view_details_match_php() {
    // view_scripts_data_attribute, view_widget_custom_attr
    let html = render(&[], r#"{{ turnstile_scripts(data_foo="bar") }}"#)
        .await
        .expect("script tag");
    assert!(html.ends_with(r#" data-foo="bar"></script>"#), "{html}");
    let html = render(
        &[("TURNSTILE_SITE_KEY", TEST_SITE_KEY)],
        r#"{{ turnstile_widget(data_size="compact", aria_label="Human check") }}"#,
    )
    .await
    .expect("widget");
    assert!(
        html.ends_with(r#" data-size="compact" aria-label="Human check" data-language="en"></div>"#),
        "{html}"
    );
}

#[cfg(feature = "minijinja")]
#[tokio::test]
async fn ids_that_php_rejects_render_here() {
    // view_widget_invalid_id_space, view_widget_invalid_id_hyphen,
    // view_widget_id_invalid_with_wire_model: PHP throws on these ids. The port has no Livewire
    // script to put an id into, so an id is an ordinary attribute.
    for id in ["invalid id", "invalid-id"] {
        let html = render(
            &[("TURNSTILE_SITE_KEY", TEST_SITE_KEY)],
            &format!(r#"{{{{ turnstile_widget(id='{id}') }}}}"#),
        )
        .await;
        assert!(html.is_ok(), "id {id:?} is plain text here: {html:?}");
    }
    // The nonce prop without wire:model: PHP drops it. The port has no nonce attribute on the
    // widget, so it is refused.
    let outcome = render(
        &[("TURNSTILE_SITE_KEY", TEST_SITE_KEY)],
        r#"{{ turnstile_widget(nonce="csp123") }}"#,
    )
    .await;
    assert!(
        outcome.is_err(),
        "view_widget_nonce_without_wire_model: {outcome:?}"
    );
}
