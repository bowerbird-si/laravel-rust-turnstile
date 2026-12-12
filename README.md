# laravel-rust-turnstile

<!-- kit:badges -->
[![CI](https://img.shields.io/github/actions/workflow/status/bowerbird-si/laravel-rust-turnstile/ci.yml?branch=main&style=flat&logo=githubactions&logoColor=white&label=CI)](https://github.com/bowerbird-si/laravel-rust-turnstile/actions/workflows/ci.yml) [![status: alpha](https://img.shields.io/badge/status-alpha-orange?style=flat)](#status-and-licence) [![crates.io](https://img.shields.io/crates/v/laravel-rust-turnstile?style=flat&logo=rust&label=crates.io)](https://crates.io/crates/laravel-rust-turnstile) [![docs.rs](https://img.shields.io/docsrs/laravel-rust-turnstile?style=flat&logo=docsdotrs&label=docs.rs)](https://docs.rs/laravel-rust-turnstile) [![PHP parity: full](https://img.shields.io/badge/parity-full%20%C2%B7%20146%20fixtures-brightgreen?style=flat&logo=php)](#php-parity) [![MSRV 1.99](https://img.shields.io/badge/MSRV-1.99-blue?style=flat&logo=rust)](#compatibility) [![Licence: MIT](https://img.shields.io/badge/licence-MIT-blue?style=flat)](LICENSE)
<!-- /kit:badges -->

Rust port of [`ryangjchandler/laravel-cloudflare-turnstile`](https://github.com/ryangjchandler/laravel-cloudflare-turnstile): Cloudflare Turnstile verification, validation rule, testing fakes and view helpers.
It checks the Cloudflare Turnstile token a form sends, on the server, for applications built on
[Laravel for Rust](https://github.com/laravel/rust-framework). It renders the widget in a template, sends the
token to Cloudflare's `siteverify` endpoint, and fails the form's validation when Cloudflare does not pass it.
`laravel-rust-turnstile-core` has the parts without I/O (the token and reply checks, the messages, the widget
markup); `laravel-rust-turnstile` adds the config section, the HTTP client, the validation rule, the template
functions and a test fake, and re-exports the core, so an application depends on it alone.

It is tested against fixtures that the PHP package itself generates.

**Status:** alpha, the first release. It is on crates.io as `laravel-rust-turnstile`.

## Quick start

```toml
[dependencies]
laravel-rust-turnstile = "0.2"
```

```rust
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
```

Run the [quickstart example](crates/laravel-rust-turnstile/examples/quickstart.rs) with Cloudflare's
test keys and open its contact form. [Getting started](docs/getting-started.md#run-the-example)
has the command and template.

## PHP parity

<!-- kit:parity -->
Follows [ryangjchandler/laravel-cloudflare-turnstile](https://github.com/ryangjchandler/laravel-cloudflare-turnstile) v3.0.4 (commit `37f4618ec650`).

| Parity level | Abilities | Covered | Diverged | Planned | PHP fixtures | Last verified |
| --- | --- | --- | --- | --- | --- | --- |
| full | 40 | 19 | 21 | 0 | 146 | 2026-12-04 |

Fixtures are generated by PHP itself: PHP 8.5, guzzlehttp/guzzle 8.6.2, laravel/framework v13.45.0, orchestra/testbench v11.3.1, phpunit/phpunit 13.4.8, ryangjchandler/laravel-cloudflare-turnstile v3.0.4, spatie/laravel-package-tools 1.93.3.

Every ability is listed in [`parity.toml`](https://github.com/bowerbird-si/laravel-rust-turnstile/blob/main/parity.toml), with the tests that cover it or the reason it differs.
<!-- /kit:parity -->

## Differences from PHP

Each difference, one per diverged ability in [`parity.toml`](parity.toml), in the same order. What PHP does comes first.

1. **No site key.** PHP renders the widget with an empty `data-sitekey`. Here `turnstile_widget()` is a
   template error that names `TURNSTILE_SITE_KEY`.
2. **No secret.** PHP throws a `TypeError` when the client is resolved without a secret. Here every token
   fails with `missing-input-secret`, and no request is made.
3. **The client's binding.** PHP binds `ClientInterface` as a scoped instance, a new one in each scope. Here
   there is one `TurnstileClient` per application, the same for the application's life.
4. **The client's secret.** PHP's `Client::__construct(string $secret)` ignores its argument and reads the
   config. Here there is no such argument: the configured secret is sent.
5. **Bad tokens.** PHP sends any string to Cloudflare, empty, with control characters or multibyte bytes
   included. Here such a token fails locally, and no request is made.
6. **Reading the reply.** PHP reads a 200 body for two keys: a pass needs `success` to be the boolean `true`,
   whatever else the body says, and a repeated key takes its last value. Any other reply is a failure whose
   codes are the body's `error-codes` as PHP casts them to an array, so a missing key or a body that is
   not JSON gives none. Here a reply counts only when it is an HTTP 200 JSON object of at most 64 KiB,
   with one boolean `success`, no key repeated at any depth, and an `error-codes` that is an array of
   strings when it is present. Anything else is `internal-error`.
7. **Redirects.** PHP follows up to five redirects, as a GET, and trusts the reply at the end. Here
   redirects are not followed.
8. **Retries.** PHP's `Http::retry(3, 100)` makes three attempts on any reply that fails, `400` and `500`
   included, and on a connection error, with the HTTP client's default timeouts. A 201 is not retried.
   Here there are at most `TURNSTILE_ATTEMPTS` attempts, one request each at most, within a connect, a
   per-attempt and a total deadline, only after a transport failure or HTTP 408, 429 or 5xx, with one
   idempotency key.
9. **The response's shape.** PHP's `SiteverifyResponse` has a public constructor and public `success` and
   `errorCodes` fields. Here a response is read from the wire, or made with `success()`, `failure()` or
   `unclaimed_pass()`, and read through `is_success()` and `error_codes()`.
10. **Empty token and the fake.** PHP's fresh `FakeClient` passes an empty token, and the fake can be
    installed anywhere. Here an empty token is checked before the fake is asked, so it fails. And
    `testing::fake()` installs only in the testing environment, `APP_ENV=testing`: a fake passes every
    token, so a call left in a route would open the form to everyone.
11. **Fake state.** PHP's `FakeClient::expired()` sets a flag that `pass()` and `fail()` leave on, so
    `expired()->pass()` still reports expired. Here `pass()`, `fail()` and `expired()` each replace the
    previous state.
12. **A failure with no codes.** PHP's rule reports one failure per error code, so a failure with no codes
    passes validation. Here a failure always rejects, with "An unexpected error occurred." when there is
    no code.
13. **Implicit rule.** PHP's rule is skipped for a missing or blank value unless `required` is also given.
    Here the rule is implicit: a missing or blank token fails it.
14. **Non-string values.** PHP passes the value to `siteverify(string)` as it is: `null` and arrays throw
    a `TypeError`, scalars are cast, long strings are sent. Here each is a validation error, and no
    request is made.
15. **Several error codes.** PHP reports one message per code. The framework's rule reports one message,
    so the first code's message is shown.
16. **Language.** PHP takes the locale from the application, and published vendor translations replace a
    message. Here `TURNSTILE_LOCALE` picks `en` or `ar`, any other value falls back to English, and a
    `Messages` value on the rule or in the config replaces the texts.
17. **The script tag.** PHP prints every attribute on its script tag, a second `src` or an event handler
    included, prints an `onload` attribute as given, and the Blade view can be published and edited. Here
    a fixed set of attributes is allowed, `src`, `async` and `defer` cannot be given, every value is
    escaped, a load callback goes into the script's address as Cloudflare's own parameter, and the markup
    comes from the crate.
18. **The widget.** PHP prints every attribute on the widget `div`, event handlers and a second
    `data-sitekey` included, and the Blade view can be published and edited. Here a fixed set of
    attributes is allowed, callback names must be plain function names, `data-sitekey` comes from the
    configuration, every value is escaped, and an application that wants other markup writes its own
    template.
19. **The widget's `id`.** PHP checks it with `/^[a-zA-Z_][a-zA-Z0-9_]*$/` (a final newline passes) and
    leaves it off the `div`. Here there is no Livewire script to put it into, so `id` is an ordinary
    escaped attribute; the pattern is enforced on JavaScript callback names instead.
20. **Livewire.** With `wire:model`, PHP adds `wire:ignore`, generated callbacks and an inline Livewire
    `<script>`. Here there is no Livewire, and no script is added.
21. **The provider.** PHP's provider registers publishable views and translations, binds the client for
    the length of a request, registers two Blade components, and Laravel finds it through Composer. It
    merges no config file: the application's own `services.turnstile` holds the key and the secret. Here
    the settings come from the environment, the application registers the provider itself, the provider
    registers the template functions, and nothing is published: the markup is code, and a `Messages`
    value replaces the texts.

## Installation and configuration

The crate is on crates.io. Add it next to the framework:

```toml
[dependencies]
laravel-rust = "0.3"
laravel-rust-turnstile = "0.2"
```

It needs `laravel-rust` 0.3. Set the two keys from the Cloudflare dashboard:

```sh
TURNSTILE_SITE_KEY=...
TURNSTILE_SECRET_KEY=...
```

Register `TurnstileServiceProvider`, as the quick start does. Timeouts, retries, hostnames, the message
language and the boot checks are in [Configuration](docs/configuration.md); the full [guide](docs/index.md)
covers the rule, the widget and testing.

## Compatibility

<!-- kit:compatibility -->
| Crate | Framework | Lowest supported | Latest tested | MSRV |
| --- | --- | --- | --- | --- |
| `laravel-rust-turnstile` | `laravel-rust` 0.3 | 0.3.0 | 0.3.0 | 1.99 |
| `laravel-rust-turnstile-core` | none | — | — | 1.99 |
<!-- /kit:compatibility -->

<!-- kit:counts -->
146 tests · 146 PHP fixtures · 6 fuzz targets (counted by `kit readme`)
<!-- /kit:counts -->

<!-- kit:related -->
## Related packages

- [`laravel-go-turnstile`](https://github.com/bowerbird-si/laravel-go-turnstile) ([docs](https://oss.bowerbird.si/go-turnstile/)): the Go version of this package.
<!-- /kit:related -->

## Contributing

Issues and pull requests are welcome, of any size: bug reports, failing test cases, docs fixes, new
features. Contributions written with AI coding agents are welcome too; please say what you checked. Run
`scripts/kit ci` before opening a pull request, and see [CONTRIBUTING.md](CONTRIBUTING.md). If you aren't
sure, open an issue first.

## Credits

Based on [ryangjchandler/laravel-cloudflare-turnstile](https://github.com/ryangjchandler/laravel-cloudflare-turnstile),
whose behaviour, messages and tests this port follows. Its licence notice is in [NOTICE](NOTICE).

## Status and licence

Maintenance status: active. MIT licensed, see [LICENSE](LICENSE).

Community package, not affiliated with Laravel.
