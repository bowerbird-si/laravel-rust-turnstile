//! Verifies a token where no form rule runs: a request made by the page's own script, a command.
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

/// A request from the page's script, with the token in a header, where no form rule can check
/// it. The handler still authenticates the visitor, as any other does: a solved challenge says
/// nothing about who sent the request.
async fn received(request: Request) -> laravel::Result<Json<serde_json::Value>> {
    let token = request.header("x-turnstile-token").unwrap_or_default();
    verify(token, "subscribe").await?;
    Ok(Json(serde_json::json!({ "accepted": true })))
}

/// The request, in the `api` group.
pub fn routes(route: &mut laravel::routing::Router) {
    route.post("/subscribe", received);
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
