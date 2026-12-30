//! The README's quick start, end to end: the page with the widget, and the form's POST.
//!
//! The program of `examples/quickstart.rs`, included here as it is, with the template read from
//! the getting-started guide, and a local server where Cloudflare would be. The widget has to set
//! the action the rule expects, so the two are checked against each other: a guide whose widget
//! sets no action would fail every submission.
#![cfg(feature = "minijinja")]
#![allow(
    dead_code,
    reason = "the example is included as a module, and its main is never called"
)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "a guide that does not work panics with the page it shows"
)]

#[path = "../examples/quickstart.rs"]
mod quickstart;

mod support;

use laravel::prelude::*;
use laravel::testing::prelude::*;
use laravel_rust_turnstile::Turnstile;
use serde_json::json;
use support::server::{Server, Step};
use support::{TEST_SECRET, TEST_SITE_KEY};
/// The guide's template, read from `docs/getting-started.md`, so the test runs what the guide
/// shows: its first block of HTML.
fn guide_template() -> String {
    let guide = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../docs/getting-started.md"
    ))
    .expect("the getting-started guide");
    let fenced = "```html\n";
    let start = guide.find(fenced).expect("a block of HTML") + fenced.len();
    let end = start + guide[start..].find("```").expect("the end of the block");
    let template = &guide[start..end];
    assert_eq!(
        template,
        include_str!("../examples/quickstart/resources/views/contact.html")
    );
    template.to_owned()
}

/// The application of the quick start, its verification sent to `server`.
fn quick_start(server: &Server) -> laravel::Application {
    support::application(
        Some(server.endpoint()),
        &[
            ("TURNSTILE_SITE_KEY", TEST_SITE_KEY),
            ("TURNSTILE_SECRET_KEY", TEST_SECRET),
        ],
        "contact",
        &guide_template(),
        Some(Box::new(quickstart::routes)),
    )
}

/// The value of the page's hidden `_token` field, which `csrf_field()` renders.
fn csrf_token(page: &str) -> String {
    let field = "name=\"_token\" value=\"";
    let start = page.find(field).expect("a CSRF field") + field.len();
    let end = start + page[start..].find('"').expect("the end of the value");
    page[start..end].to_owned()
}

#[tokio::test]
async fn the_quick_start_page_has_the_widget_the_script_and_the_csrf_field() {
    let server = Server::start(vec![]);
    let application = quick_start(&server);
    application
        .scope(async || {
            application
                .get("/contact")
                .await
                .assert_ok()
                // The widget sets the action the rule expects.
                .assert_see_html(
                    r#"<div data-sitekey="1x00000000000000000000AA" class="cf-turnstile" data-action="contact" data-language="en"></div>"#,
                )
                .assert_see_html(
                    r#"<script src="https://challenges.cloudflare.com/turnstile/v0/api.js" async defer></script>"#,
                )
                .assert_see_html(r#"<form method="post" action="/contact">"#)
                .assert_see_html(r#"name="_token""#);
        })
        .await;
    // A page makes no verification.
    server.assert_nothing_sent();
}

#[tokio::test]
async fn the_quick_start_form_passes_with_a_token_made_for_its_action() {
    let server = Server::start(vec![Step::json(
        200,
        json!({ "success": true, "action": "contact", "hostname": "example.com" }),
    )]);
    let application = quick_start(&server);
    application
        .scope(async || {
            // As a browser submits it: the session of the page, with the page's CSRF token.
            let page = application.get("/contact").await;
            page.assert_ok();
            let token = csrf_token(&page.text());
            application
                .post("/contact")
                .with_cookies_from(&page)
                .form(json!({
                    "_token": token,
                    "cf-turnstile-response": "a-token",
                    "message": "Hello",
                }))
                .await
                .assert_ok()
                .assert_see("Thanks, we have your message.");
        })
        .await;
    // One request reached the server that stands in for Cloudflare, with the form's token.
    server.assert_sent_count(1);
    let request = &server.sent()[0];
    assert_eq!(request.field("secret").as_deref(), Some(TEST_SECRET));
    assert_eq!(request.field("response").as_deref(), Some("a-token"));
}

#[tokio::test]
async fn a_token_made_for_another_action_fails_the_quick_start_form() {
    // The pass is real, but for a widget whose action is `login`. The rule expects `contact`.
    let server = Server::start(vec![Step::json(
        200,
        json!({ "success": true, "action": "login", "hostname": "example.com" }),
    )]);
    let application = quick_start(&server);
    application
        .scope(async || {
            let page = application.get("/contact").await;
            page.assert_ok();
            let token = csrf_token(&page.text());
            application
                .post("/contact")
                .with_cookies_from(&page)
                .from("/contact")
                .form(json!({
                    "_token": token,
                    "cf-turnstile-response": "a-token",
                    "message": "Hello",
                }))
                .await
                .assert_redirect_back_with_errors(&["cf-turnstile-response"]);
        })
        .await;
    server.assert_sent_count(1);
}

#[tokio::test]
async fn the_runnable_example_accepts_cloudflares_dummy_reply_without_an_action() {
    let server = Server::start(vec![Step::json(
        200,
        json!({ "success": true, "hostname": "example.com" }),
    )]);
    let application = support::application_configured(
        Some(server.endpoint()),
        &[
            ("TURNSTILE_SITE_KEY", TEST_SITE_KEY),
            ("TURNSTILE_SECRET_KEY", TEST_SECRET),
        ],
        "contact",
        &guide_template(),
        Some(Box::new(quickstart::routes)),
        support::Group::Web,
        |builder| builder.with_config(quickstart::configure_demo),
    );
    application
        .scope(async || {
            post_from_page(
                &application,
                "/contact",
                json!({ "cf-turnstile-response": laravel_rust_turnstile::DUMMY_TOKEN, "message": "Hello" }),
            )
            .await
            .assert_ok()
            .assert_see("Thanks, we have your message.");
        })
        .await;
    server.assert_sent_count(1);
}

/// Posts `body` to `path` as the page's browser would: with the session of the page and the
/// page's CSRF token, back to the page.
async fn post_from_page(
    application: &laravel::Application,
    path: &str,
    mut body: serde_json::Value,
) -> laravel::testing::TestResponse {
    let page = application.get("/contact").await;
    page.assert_ok();
    let token = csrf_token(&page.text());
    body["_token"] = json!(token);
    application
        .post(path)
        .with_cookies_from(&page)
        .from("/contact")
        .form(body)
        .await
}

/// A form that reads the token from a field of its own, not the widget's.
#[laravel::input]
#[validate(anyone)]
struct CaptchaForm {
    #[validate(Turnstile::new())]
    captcha: String,
}

async fn captcha_submit(Valid(form): Valid<CaptchaForm>) -> &'static str {
    let _captcha = form.captcha;
    "Thanks, we have your message."
}

fn every_route(route: &mut laravel::routing::Router) {
    quickstart::routes(route);
    route.post("/captcha", captcha_submit);
}

#[tokio::test]
async fn the_token_stays_out_of_the_old_input() {
    // A form that fails validation flashes its input back for the next page. The provider keeps
    // the widget's field out of that. A form with a token field of its own registers it the same
    // way: without that, the token comes back with the rest.
    let reply = || support::server::fail("invalid-input-response");
    let server = Server::start(vec![reply(), reply(), reply()]);
    let vars = [
        ("TURNSTILE_SITE_KEY", TEST_SITE_KEY),
        ("TURNSTILE_SECRET_KEY", TEST_SECRET),
    ];
    let template = guide_template();

    // The widget's own field is never flashed back, while the rest of the form is.
    let application = support::application(
        Some(server.endpoint()),
        &vars,
        "contact",
        &template,
        Some(Box::new(every_route)),
    );
    application
        .scope(async || {
            post_from_page(
                &application,
                "/contact",
                json!({ "cf-turnstile-response": "widget-token", "message": "Hello" }),
            )
            .await
            .assert_redirect_back_with_errors(&["cf-turnstile-response"])
            .assert_session_missing_input("cf-turnstile-response")
            .assert_session_has_input("message", "Hello");
        })
        .await;

    // A field of the form's own that is not registered: the token is flashed back.
    let application = support::application(
        Some(server.endpoint()),
        &vars,
        "contact",
        &template,
        Some(Box::new(every_route)),
    );
    application
        .scope(async || {
            post_from_page(&application, "/captcha", json!({ "captcha": "own-token" }))
                .await
                .assert_redirect_back_with_errors(&["captcha"])
                .assert_session_has_input("captcha", "own-token");
        })
        .await;

    // The same field, registered by the application: out of the old input.
    let application = support::application_configured(
        Some(server.endpoint()),
        &vars,
        "contact",
        &template,
        Some(Box::new(every_route)),
        support::Group::Web,
        |builder| {
            builder.with_errors(|errors, _config| {
                errors.dont_flash(["captcha"]);
            })
        },
    );
    application
        .scope(async || {
            post_from_page(&application, "/captcha", json!({ "captcha": "own-token" }))
                .await
                .assert_redirect_back_with_errors(&["captcha"])
                .assert_session_missing_input("captcha");
        })
        .await;
    server.assert_sent_count(3);
}
