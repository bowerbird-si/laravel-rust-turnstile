# Changelog

All notable changes to this package. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions follow the package standards'
versioning rules: while the version is `0.x`, a minor release may break, a patch never does.

## [Unreleased]

## [0.7.0] - 2026-12-30

### Changed

- **Breaking:** Laravel widgets and validation messages now follow the current language by default.

### Migration from 0.6

Before, the browser selected the widget language and messages defaulted to English.
After upgrading, pass `data-language="auto"` and set `TURNSTILE_LOCALE=en` to retain those defaults.

The widget uses the current [supported language](https://developers.cloudflare.com/turnstile/reference/supported-languages/).
An explicit `data-language` wins. For unsupported languages, Cloudflare chooses the language.
For validation, put the English message in Laravel’s language JSON file as the key.
Without a translation, Arabic requests use the bundled Arabic text and other requests use English.
Explicit messages and `TURNSTILE_LOCALE` take priority.

## [0.6.0] - 2026-12-27

Requires `oxblade` 0.9 (was 0.8) and `laravel-rust` 0.7 (was 0.5).

### Changed

- **Breaking:** requires `oxblade` 0.9 (was 0.8) and `laravel-rust` 0.7 (was 0.5).

### Migration from 0.5
Update your dependencies in `Cargo.toml`.
Before:

```toml
[dependencies]
oxblade = "0.8"
laravel-rust = "0.5"
laravel-rust-turnstile = "0.5"
```

After:

```toml
[dependencies]
oxblade = "0.9"
laravel-rust = "0.7"
laravel-rust-turnstile = "0.6"
```

If you use only `laravel-rust-turnstile-core`, update it to `"0.6"`. The core crate remains independent of Laravel.

## [0.5.0] - 2026-12-22

Requires `oxblade` 0.8 (was 0.7) and `laravel-rust` 0.5 (was 0.4).

### Changed

- **Breaking:** requires `oxblade` 0.8 (was 0.7) and `laravel-rust` 0.5 (was 0.4).

### Added

- A Discord community badge, a "Questions and help" contact in the issue chooser and `SUPPORT.md`.

### Fixed

- The status line, install commands and requirement lines in the README and the guides name the current versions.

### Migration from 0.4

Update your dependencies in `Cargo.toml`.

Before:

```toml
[dependencies]
oxblade = "0.7"
laravel-rust = "0.4"
laravel-rust-turnstile = "0.4"
```

After:

```toml
[dependencies]
oxblade = "0.8"
laravel-rust = "0.5"
laravel-rust-turnstile = "0.5"
```

If you use only `laravel-rust-turnstile-core`, update it to `"0.5"`. The core crate remains independent of Laravel.

## [0.4.0] - 2026-12-17

Requires `oxblade` 0.7 (was 0.6) and `laravel-rust` 0.4 (was 0.3).

### Changed

- **Breaking:** requires `oxblade` 0.7 (was 0.6) and `laravel-rust` 0.4 (was 0.3).

### Migration from 0.3

Update your dependencies in `Cargo.toml`.

Before:

```toml
[dependencies]
oxblade = "0.6"
laravel-rust = "0.3"
laravel-rust-turnstile = "0.3"
```

After:

```toml
[dependencies]
oxblade = "0.7"
laravel-rust = "0.4"
laravel-rust-turnstile = "0.4"
```

If you use only `laravel-rust-turnstile-core`, update it to `"0.4"`. The core crate remains independent of Laravel.

## [0.3.0] - 2026-12-14

### Added

- The opt-in `oxblade` feature registers `<x-turnstile />`, `<x-turnstile.scripts />`,
  `@turnstileScripts` and three Blade helpers with Oxblade 0.6.
- Blade script rendering uses the active request's CSP nonce by default. Widget and script
  attributes share the core builders' validation and escaping rules.
- Standalone engines can use `laravel_rust_turnstile::blade::register`.

### Changed

- Updated the package kit to v0.3.21.

### Upgrade from 0.2

Bump `laravel-rust-turnstile` and any direct `laravel-rust-turnstile-core` dependency to `0.3`.
MiniJinja remains the default. For Blade views, enable `oxblade` and register the two providers
as shown in [the widget guide](docs/the-widget.md#blade-with-oxblade).

## [0.2.1] - 2026-12-12

### Fixed

- Validate borrowed tokens before copying them into the Siteverify request. The rule keeps its
  existing messages for blank and invalid input.

### Added

- Run the quickstart as a local application using Cloudflare's test keys.
- Fuzz the transport's `Retry-After` parser and cover request CSP nonces and trusted proxies in
  integration tests.

## [0.2.0] - 2026-12-11

Requires `laravel-rust` 0.3 (was 0.2).

### Changed

- **Breaking:** requires `laravel-rust` 0.3 (was 0.2).
- Keep the optional `remoteip` behavior with the Laravel 0.3 HTTP crate. No rule or configuration changes are needed.

### Migration from 0.1

Before:

```toml
[dependencies]
laravel-rust = "0.2"
laravel-rust-turnstile = "0.1"
```

After:

```toml
[dependencies]
laravel-rust = "0.3"
laravel-rust-turnstile = "0.2"
```

If you depend directly on the framework-free core, update `laravel-rust-turnstile-core` to `0.2`.

## [0.1.0] - 2026-12-08

### Added

- `laravel-rust-turnstile-core`: the token and reply checks, the messages and the widget markup, with no I/O.
- `laravel-rust-turnstile`: the config section, the client, the validation rule, the template functions and a test fake, for Laravel for Rust.
- A verification on an HTTP client of the package's own. It is bounded by a connect, a per-attempt and a total deadline, retried only after a transport failure or HTTP 408, 429 or a 5xx, and it carries one idempotency key.
- A strict reading of Cloudflare's reply: status 200, at most 64 KiB, one JSON object with no repeated key at any depth, and a boolean `success`. Anything else fails closed.
- Template functions with an allowlist of attributes, escaped values, an `attrs={..}` mapping, and a load callback through Cloudflare's own `onload` parameter.
- Checks of the settings at boot, and of the keys in production. A secret that is set but unusable stops the application, and the error never prints the key.
- 146 fixtures that the PHP package generates, which the package is tested against, and a local server that stands in for Cloudflare in its tests.
