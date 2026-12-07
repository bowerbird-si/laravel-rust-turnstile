//! Verifies a token where no form rule runs: a webhook, a queue job, a command.
//!
//! CI builds this program, and `tests/cookbook.rs` calls its function against a local server.

use laravel::prelude::*;
use laravel_rust_turnstile::{Expectations, TurnstileClient, TurnstileServiceProvider};

/// Verifies `token`, and checks that it was made for `action`.
///
/// A verification that could not be made fails the token. So `Err` means one of three things: the
/// token did not pass, it was made for another action, or no client is registered.
///
/// # Errors
///
/// When the token does not pass for `action`, or the client cannot be resolved.
pub async fn verify(token: &str, action: &str) -> laravel::Result<()> {
    let client = (*laravel::resolve::<TurnstileClient>().await?).clone();
    // A pass comes back as the reply. Its claims were checked, so nothing more is read here.
    let _passed = client.verify(token, &Expectations::new().action(action)).await?;
    Ok(())
}

/// A webhook whose token travels in a header, where no form rule can check it.
async fn received(request: Request) -> laravel::Result<Json<serde_json::Value>> {
    let token = request.header("x-turnstile-token").unwrap_or_default();
    verify(token, "payment").await?;
    Ok(Json(serde_json::json!({ "accepted": true })))
}

/// The webhook, in the `api` group.
pub fn routes(route: &mut laravel::routing::Router) {
    route.post("/webhooks/payments", received);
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
