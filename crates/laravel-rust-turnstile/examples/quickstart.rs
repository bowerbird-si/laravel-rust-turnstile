//! A runnable contact form. See the getting-started guide for the local test-key command.

use std::process::ExitCode;

use laravel::config::{Config, Env};
use laravel::prelude::*;
use laravel_rust_turnstile::{SecretKey, SiteKey, Turnstile, TurnstileConfig, TurnstileServiceProvider};

struct DummyKeys;

fn contact_rule() -> Turnstile {
    let rule = Turnstile::new();
    if laravel::config().get::<DummyKeys>().is_some() {
        rule
    } else {
        rule.expect_action("contact")
    }
}

/// Cloudflare's dummy response omits the action. Keep the action check for real keys.
pub fn configure_demo(config: &mut Config, _: &Env) {
    let turnstile = config.section::<TurnstileConfig>();
    if turnstile.site_key.as_ref().is_some_and(SiteKey::is_test_key)
        && turnstile.secret_key.key().is_some_and(SecretKey::is_test_key)
    {
        config.set(DummyKeys);
    }
}

/// The form a visitor submits. The widget writes its token into `cf-turnstile-response`.
#[laravel::input]
#[validate(anyone)]
pub struct ContactForm {
    #[serde(rename = "cf-turnstile-response")]
    /// The rule is implicit: a missing, blank or non-string token fails it. `expect_action` checks
    /// that a live token was minted for this form.
    #[validate(contact_rule())]
    pub turnstile: String,
    /// What the visitor wrote.
    #[validate(required, max_length(2000))]
    pub message: String,
}

/// The page with the widget. Its template calls `turnstile_scripts()` in the head, to load
/// Cloudflare's script, and `turnstile_widget(data_action="contact")` inside the form, to render the
/// widget with the configured site key and the action the rule expects.
pub async fn contact() -> laravel::view::View {
    laravel::view::view("contact", laravel::view::data! { title => "Contact" })
}

/// The submission. Validation runs the Turnstile rule before the handler is reached.
pub async fn submit(Valid(form): Valid<ContactForm>) -> &'static str {
    // The token has been verified with Cloudflare by the time this runs.
    let _message = form.message;
    "Thanks, we have your message."
}

/// The page and its submission, in the web group.
pub fn routes(route: &mut laravel::routing::Router) {
    route.get("/contact", contact);
    route.post("/contact", submit);
}

fn main() -> ExitCode {
    laravel::Application::configure()
        .with_env(
            "APP_BASE_PATH",
            concat!(env!("CARGO_MANIFEST_DIR"), "/examples/quickstart"),
        )
        .with_providers(|providers| {
            providers.add(TurnstileServiceProvider::new());
        })
        .with_config(configure_demo)
        .with_routing(|routing, _| {
            routing.web(routes);
        })
        .run()
}
