//! Quick start: the README shows this program, and CI builds it.
//!
//! It needs an application to run in, so it compiles here and does not send anything. To try it,
//! set `TURNSTILE_SITE_KEY` and `TURNSTILE_SECRET_KEY` and serve the route in a Laravel for Rust
//! application.

use laravel::prelude::*;
use laravel_rust_turnstile::{Turnstile, TurnstileServiceProvider};

/// The form a visitor submits. The widget writes its token into `cf-turnstile-response`.
#[laravel::input]
#[validate(anyone)]
pub struct ContactForm {
    #[serde(rename = "cf-turnstile-response")]
    /// The rule is implicit: a missing, blank or non-string token fails it. `expect_action` checks
    /// that the token was minted for this form.
    #[validate(Turnstile::new().expect_action("contact"))]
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

fn main() {
    let _builder = laravel::Application::configure()
        .with_providers(|providers| {
            providers.add(TurnstileServiceProvider::new());
        })
        .with_routing(|routing, _| {
            routing.web(routes);
        });
}
