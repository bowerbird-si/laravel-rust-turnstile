# laravel-rust-turnstile

Rust port of [`ryangjchandler/laravel-cloudflare-turnstile`](https://github.com/ryangjchandler/laravel-cloudflare-turnstile): Cloudflare Turnstile verification, validation rule, testing fakes and view helpers.

It is for applications built on [Laravel for Rust](https://github.com/laravel/rust-framework). It renders
Cloudflare's Turnstile widget in a template, checks the token the widget puts in a form with a validation
rule, and sends that token to Cloudflare's `siteverify` endpoint. A token Cloudflare does not pass fails the
form's validation, and so does a reply that cannot be read.

The package is on crates.io as `laravel-rust-turnstile`. [Getting started](getting-started.md) shows how to add it to an application.

| If you want to… | Read |
| --- | --- |
| Install the package and protect a first form | [Getting started](getting-started.md) |
| Set the keys, timeouts, retries, hostnames and message language | [Configuration](configuration.md) |
| Use the validation rule, its expectations and its messages | [Validation](validation.md) |
| Render the script tag and the widget in a template | [The widget](the-widget.md) |
| Test a form without calling Cloudflare | [Testing](testing.md) |
| Know what is sent to Cloudflare and when a reply counts | [How it works](how-it-works.md) |
| Find the Rust equivalent of a PHP call | [Migrating from PHP](migrating-from-php.md) |
| Follow a recipe: a JSON endpoint, a field of your own, a check outside a form | [Cookbook](cookbook.md) |
| Fix a failure: a message on a form, an application that does not start, a template error | [Troubleshooting](troubleshooting.md) |
| Know what the package guarantees, and what it leaves to the application | [Security](security.md) |

The [README](https://github.com/bowerbird-si/laravel-rust-turnstile#differences-from-php) lists every
difference from the PHP package, one per ability that diverges in its parity matrix.

Community package, not affiliated with Laravel.
