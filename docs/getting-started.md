# Getting started

This page adds Turnstile to one form: install the crate, set the keys, render the widget and validate the token.

## Install

Add it from crates.io, next to the framework:

```toml
[dependencies]
laravel-rust = "0.4"
laravel-rust-turnstile = "0.4"
```

`laravel-rust-turnstile` re-exports everything from `laravel-rust-turnstile-core`, so this is the only
Turnstile crate an application needs.

## Set the keys

Create a widget in the Cloudflare dashboard. It gives you a site key, which is public, and a secret key.
Put both in the environment:

```sh
TURNSTILE_SITE_KEY=...
TURNSTILE_SECRET_KEY=...
```

For local work, Cloudflare publishes test keys that always pass or always fail; see [Testing](testing.md).
In production the application refuses to start with a test key or without both keys
([Configuration](configuration.md#checks-at-boot)).

## Register the provider

```rust
use laravel::Application;
use laravel_rust_turnstile::TurnstileServiceProvider;

let _builder = Application::configure().with_providers(|providers| {
    providers.add(TurnstileServiceProvider::new());
});
```

The provider registers the `turnstile` config section, the client that talks to Cloudflare, the template
functions, and keeps the token field out of the old input a failed form flashes back.

## Add the widget to a template

This example uses the default MiniJinja feature. For Blade setup and examples, see
[Blade with Oxblade](the-widget.md#blade-with-oxblade).

In the page's `<head>`, load Cloudflare's script. Inside the form, render the widget with the action
the rule below expects, and the framework's CSRF field:

```html
<head>
    {{ turnstile_scripts() }}
</head>
<body>
    <form method="post" action="/contact">
        {{ csrf_field() }}
        <textarea name="message"></textarea>
        {{ turnstile_widget(data_action="contact") }}
        <button>Send</button>
    </form>
</body>
```

`turnstile_widget()` renders `<div data-sitekey="…" class="cf-turnstile" data-action="contact"></div>`: the
configured site key and the action, as Cloudflare's `data-action`. A template's keyword cannot contain
`-`, so `data_action` writes `data-action`. When the visitor solves the challenge, Cloudflare's script puts
a token into a hidden `cf-turnstile-response` field of the form. [The widget](the-widget.md) has the
other options.

## Validate the token

Add the `Turnstile` rule to the field that receives the token:

```rust
use laravel_rust_turnstile::Turnstile;

#[laravel::input]
#[validate(anyone)]
struct ContactForm {
    #[serde(rename = "cf-turnstile-response")]
    #[validate(Turnstile::new().expect_action("contact"))]
    turnstile: String,
}
```

A handler that takes `Valid<ContactForm>` runs only after Cloudflare has passed the token.
`expect_action("contact")` also requires the token to have been made for a widget with
`data-action="contact"`; leave it out if your widget sets no action. The code of this guide, as one
program, is the README's [quick start](https://github.com/bowerbird-si/laravel-rust-turnstile#quick-start):
an example that CI builds and tests against a local Siteverify server.

## Run the example

From a checkout of this repository, start the example with Cloudflare's public always-pass test
keys. Generate a local application key for the form's session cookie.

```sh
APP_ENV=local \
APP_KEY="base64:$(openssl rand -base64 32)" \
SERVER_HOST=127.0.0.1 SERVER_PORT=8080 \
TURNSTILE_SITE_KEY=1x00000000000000000000AA \
TURNSTILE_SECRET_KEY=1x0000000000000000000000000000000AA \
cargo run -p laravel-rust-turnstile --example quickstart
```

Open `http://127.0.0.1:8080/contact`. Wait for the widget to pass, type a message and select
**Send**. The page replies “Thanks, we have your message.”

Cloudflare omits `action` from successful dummy verification responses. The example skips the
action check when both configured keys are test keys and checks for `contact` with real keys.
[Cloudflare's testing guide](https://developers.cloudflare.com/turnstile/troubleshooting/testing/)
lists the dummy responses.

## What happens with a bad token

The form fails validation and the visitor sees a message on the `cf-turnstile-response` field, as with any
other rule:

- No token, or a blank one: "The response parameter was not passed." No request is made.
- A token that is not 1 to 2048 bytes of printable ASCII: "The response parameter is invalid or has
  expired." No request is made.
- A token Cloudflare rejects: the message for Cloudflare's first error code, such as "The response
  parameter has already been validated before." for a token used twice.
- Cloudflare cannot be reached, or its reply cannot be read: "An internal error happened while
  validating the response." The form does not pass.

[Validation](validation.md) lists every message and how to replace them.
