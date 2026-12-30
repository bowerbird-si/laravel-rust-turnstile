# laravel-rust-turnstile

<!-- kit:badges -->
[![CI](https://img.shields.io/github/actions/workflow/status/bowerbird-si/laravel-rust-turnstile/ci.yml?branch=main&style=flat&logo=githubactions&logoColor=white&label=CI)](https://github.com/bowerbird-si/laravel-rust-turnstile/actions/workflows/ci.yml) [![status: alpha](https://img.shields.io/badge/status-alpha-orange?style=flat)](#status-and-licence) [![crates.io](https://img.shields.io/crates/v/laravel-rust-turnstile?style=flat&logo=rust&label=crates.io)](https://crates.io/crates/laravel-rust-turnstile) [![docs.rs](https://img.shields.io/docsrs/laravel-rust-turnstile?style=flat&logo=docsdotrs&label=docs.rs)](https://docs.rs/laravel-rust-turnstile) [![PHP parity: full](https://img.shields.io/badge/parity-full%20%C2%B7%20146%20fixtures-brightgreen?style=flat&logo=php)](#php-parity) [![MSRV 1.99](https://img.shields.io/badge/MSRV-1.99-blue?style=flat&logo=rust)](#compatibility) [![Licence: MIT](https://img.shields.io/badge/licence-MIT-blue?style=flat)](LICENSE) [![Discord](https://img.shields.io/badge/community-Discord-5865F2?style=flat&logo=discord)](https://bowerbird.si/community)
<!-- /kit:badges -->

Rust port of [`ryangjchandler/laravel-cloudflare-turnstile`](https://github.com/ryangjchandler/laravel-cloudflare-turnstile): Cloudflare Turnstile verification, validation rule, testing fakes and view helpers.
It checks the Cloudflare Turnstile token a form sends, on the server, for applications built on
[Laravel for Rust](https://github.com/laravel/rust-framework). It renders the widget in a template, sends the
token to Cloudflare's `siteverify` endpoint, and fails the form's validation when Cloudflare does not pass it.
`laravel-rust-turnstile-core` has the parts without I/O (the token and reply checks, the messages, the widget
markup); `laravel-rust-turnstile` adds the config section, the HTTP client, the validation rule, the template
functions and a test fake, and re-exports the core, so an application depends on it alone.

It is tested against fixtures that the PHP package itself generates.

**Status:** alpha. It is on crates.io as `laravel-rust-turnstile`.

## Quick start

The widget uses the current [supported language](https://developers.cloudflare.com/turnstile/reference/supported-languages/).
An explicit `data-language` wins. For unsupported languages, Cloudflare chooses the language.
For validation, put the English message in Laravel’s language JSON file as the key.
Without a translation, Arabic requests use the bundled Arabic text and other requests use English.
Explicit messages and `TURNSTILE_LOCALE` take priority.

```toml
[dependencies]
laravel-rust-turnstile = "0.7"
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

The following entries describe the Rust behavior for each diverged ability in [`parity.toml`](parity.toml).

1. **No site key.** Rendering the widget requires `TURNSTILE_SITE_KEY`. A missing key raises a template error.
2. **No secret.** Verification fails with `missing-input-secret` before making a request.
3. **The client's binding.** Each application shares one `TurnstileClient` for its lifetime.
4. **The client's secret.** The client sends the configured secret.
5. **Invalid tokens.** Verification requires 1 to 2048 bytes of printable ASCII before sending a request.
6. **Reading the reply.** Verification requires an HTTP 200 JSON object of at most 64 KiB, with a boolean
   `success`, unique keys at every depth, and an array of strings for `error-codes` when present. An invalid
   reply produces `internal-error`.
7. **Redirects.** A redirect fails verification.
8. **Retries.** Verification makes up to `TURNSTILE_ATTEMPTS` attempts, with connect, per-attempt and total
   deadlines. It retries transport failures and HTTP 408, 429 and 5xx with one idempotency key.
9. **The response's shape.** Parse a response from the wire or construct one with `success()`,
   `failure()` or `unclaimed_pass()`. Read it through `is_success()` and `error_codes()`.
10. **Empty token and the fake.** Empty tokens fail before reaching the fake. `testing::fake()` installs
    only with `APP_ENV=testing`.
11. **Fake state.** `pass()`, `fail()` and `expired()` each replace the previous state.
12. **A failure with no codes.** Verification rejects with “An unexpected error occurred.”
13. **Implicit rule.** A missing or blank token fails validation even when `required` is omitted.
14. **Non-string values.** Invalid types and oversized strings fail validation before making a request.
15. **Several error codes.** Validation shows the first code's message.
16. **Language.** Laravel supplies the request language. Set `TURNSTILE_LOCALE` to pin the messages or supply custom messages on the rule or in the config.
17. **The script tag.** The crate renders Cloudflare's script tag with an attribute allowlist and escapes
    every value. A load callback goes in the script URL as Cloudflare's `onload` parameter.
18. **The widget.** The crate renders the configured site key. Widget attributes use an allowlist,
    callback names must be plain identifiers, and every value is escaped. For custom markup, write a
    template using `turnstile_site_key()`.
19. **The widget's `id`.** The widget renders `id` as an ordinary escaped attribute.
20. **Livewire.** The widget renders Cloudflare's markup without Livewire bindings or inline scripts.
21. **The provider.** Register `TurnstileServiceProvider` to read the environment and register templates
    for the enabled engines. Supply a `Messages` value to replace translations.

## Installation and configuration

The crate is on crates.io. Add it next to the framework:

```toml
[dependencies]
laravel-rust = "0.7"
laravel-rust-turnstile = "0.7"
```

It needs `laravel-rust` 0.7. Set the two keys from the Cloudflare dashboard:

```sh
TURNSTILE_SITE_KEY=...
TURNSTILE_SECRET_KEY=...
```

Register `TurnstileServiceProvider`, as the quick start does. Timeouts, retries, hostnames, the message
language and the boot checks are in [Configuration](docs/configuration.md); the full [guide](docs/index.md)
covers the rule, the widget and testing.

### Blade templates

Enable the `oxblade` feature and register `oxblade_laravel::BladeServiceProvider` alongside
`TurnstileServiceProvider`. In your Blade view, put the script in the page head and the widget inside
the form.

```blade
<x-turnstile.scripts />

<x-turnstile data-theme="dark" data-size="compact" data-action="contact" />
```

You can also load the script with `@turnstileScripts`. MiniJinja stays enabled by default.
[The widget guide](docs/the-widget.md#blade-with-oxblade) shows the Cargo settings, helpers and nonce handling.

## Compatibility

<!-- kit:compatibility -->
| Crate | Framework | Lowest supported | Latest tested | MSRV |
| --- | --- | --- | --- | --- |
| `laravel-rust-turnstile` | `laravel-rust` 0.7 | 0.7.0 | 0.7.0 | 1.99 |
| `laravel-rust-turnstile-core` | none | — | — | 1.99 |
<!-- /kit:compatibility -->

<!-- kit:counts -->
154 tests · 146 PHP fixtures · 6 fuzz targets (counted by `kit readme`)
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
