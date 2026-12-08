# Cookbook

Short recipes for the jobs this package is used for. Each one is a program that CI builds and a test runs; the path of the program is under the title.

## Protect a form, and tie the token to it

The widget's `data-action` comes back in Cloudflare's reply, and `expect_action` compares it. A token made for another page of your site then fails this form.

Program: `crates/laravel-rust-turnstile/examples/quickstart.rs`, run by `tests/quickstart.rs` with the template of [Getting started](getting-started.md).

```rust
use laravel::prelude::*;
use laravel_rust_turnstile::Turnstile;

#[laravel::input]
#[validate(anyone)]
pub struct ContactForm {
    #[serde(rename = "cf-turnstile-response")]
    #[validate(Turnstile::new().expect_action("contact"))]
    pub turnstile: String,
    #[validate(required, max_length(2000))]
    pub message: String,
}

pub async fn submit(Valid(form): Valid<ContactForm>) -> &'static str {
    "Thanks, we have your message."
}
```

```html
<form method="post" action="/contact">
    {{ csrf_field() }}
    <textarea name="message"></textarea>
    {{ turnstile_widget(data_action="contact") }}
    <button>Send</button>
</form>
```

- The widget and the rule have to name the same action. A widget with no `data-action` gives a token with no action, which fails a rule that expects one.
- The rule is implicit: a missing token fails it. `required` is not needed, and gives a missing token its own message when it comes first.
- The handler runs only after the token passed. It needs no check of its own.

## Protect a JSON endpoint

A client that renders the widget itself, as a single-page application does, sends the token in the body. The rule works on a JSON field as it does on a form field.

Program: `crates/laravel-rust-turnstile/examples/json_endpoint.rs`, run by `tests/cookbook.rs`.

```rust
use laravel::prelude::*;
use laravel_rust_turnstile::{Turnstile, TurnstileServiceProvider};
use serde_json::json;

#[laravel::input]
#[validate(anyone)]
pub struct Upload {
    #[serde(rename = "cf-turnstile-response")]
    #[validate(Turnstile::new().expect_action("upload"))]
    pub turnstile: String,
    pub name: String,
}

async fn upload(Valid(form): Valid<Upload>) -> Json<serde_json::Value> {
    Json(json!({ "stored": form.name }))
}

/// The endpoint, in the `api` group.
fn routes(route: &mut laravel::routing::Router) {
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
```

- The field keeps the name the widget writes by default, `cf-turnstile-response`, with a `serde` rename.
- The `api` group puts the route at `/api/uploads`.
- An invalid field answers `422` with the field's message, as for a form. The client reads `errors["cf-turnstile-response"]` and asks for a new token.
- The widget for this client sets `data-action="upload"`.

## Read the token from a field of your own

A form may want the token under a name of its own. Tell the widget which field to write, and put the rule on that field.

Program: `tests/quickstart.rs` runs the form with the field `captcha`, and `tests/cookbook.rs` checks the widget call.

```html
{{ turnstile_widget(data_response_field_name="captcha") }}
```

```rust
use laravel::Application;
use laravel_rust_turnstile::Turnstile;

#[laravel::input]
#[validate(anyone)]
struct CaptchaForm {
    #[validate(Turnstile::new())]
    captcha: String,
}

let _builder = Application::configure().with_errors(|errors, _config| {
    errors.dont_flash(["captcha"]);
});
```

- `data_response_field_name` is Cloudflare's `response-field-name`. The widget writes its token into that field of the form.
- The rule checks the field it is on, whatever its name. Add `expect_action` as in the first recipe.
- Register the field with `dont_flash`, as above. The provider does that for `cf-turnstile-response` only, and a failed form flashes its input back for the next page. `tests/quickstart.rs` checks that the token stays out of the old input once the field is registered.

## Check a token where no form rule runs

A request made by the page's own script, a queue job or a command has no form for the rule. Resolve the client and check the token yourself.

Turnstile proves that a browser solved a challenge. It does not say who sent a request, and a request from another server never carries a token: a provider's webhook authenticates itself, with the signature the provider documents, and not with Turnstile.

Program: `crates/laravel-rust-turnstile/examples/verify_outside_a_form.rs`, run by `tests/cookbook.rs`.

```rust
use laravel::prelude::*;
use laravel_rust_turnstile::{Expectations, TurnstileClient};

pub async fn verify(token: &str, action: &str) -> laravel::Result<()> {
    let client = (*laravel::resolve::<TurnstileClient>().await?).clone();
    let _passed = client
        .verify(token, &Expectations::new().action(action))
        .await?;
    Ok(())
}

async fn received(request: Request) -> laravel::Result<Json<serde_json::Value>> {
    let token = request.header("x-turnstile-token").unwrap_or_default();
    verify(token, "subscribe").await?;
    Ok(Json(serde_json::json!({ "accepted": true })))
}
```

- `Err` means the token did not pass, it was made for another action, or no client is registered. A verification that could not be made fails the token: the function never passes a token because Cloudflare was unreachable.
- The hostnames from `TURNSTILE_HOSTNAMES` apply here too, unless the expectations name a hostname.
- The handler above returns the error as its response. Answer your clients the way they expect, by matching on the error instead of returning it.
- The handler authenticates the visitor the way its application does. The check above is one more thing it asks of the request, not the only one.
