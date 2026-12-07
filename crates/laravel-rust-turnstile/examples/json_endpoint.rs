//! A JSON endpoint protected by Turnstile, for a client that renders the widget itself.
//!
//! The quick start protects a form. This is the same check for an API: the token travels in the
//! JSON body, and the rule sits on that field. CI builds this program, and `tests/cookbook.rs`
//! sends it requests.

use laravel::prelude::*;
use laravel_rust_turnstile::{Turnstile, TurnstileServiceProvider};
use serde_json::json;

/// The request body.
#[laravel::input]
#[validate(anyone)]
pub struct Upload {
    /// The widget's token. The field keeps the name the widget writes by default.
    #[serde(rename = "cf-turnstile-response")]
    #[validate(Turnstile::new().expect_action("upload"))]
    pub turnstile: String,
    /// What the client uploads.
    pub name: String,
}

/// Runs only after Cloudflare has passed the token, and said it was made for the action `upload`.
async fn upload(Valid(form): Valid<Upload>) -> Json<serde_json::Value> {
    Json(json!({ "stored": form.name }))
}

/// The endpoint, in the `api` group.
pub fn routes(route: &mut laravel::routing::Router) {
    route.post("/uploads", upload);
}

fn main() {
    let _builder = laravel::Application::configure()
        .with_providers(|providers| {
            providers.add(TurnstileServiceProvider::new());
        })
        .with_routing(|routing, _| {
            routing.api(routes);
        });
}
