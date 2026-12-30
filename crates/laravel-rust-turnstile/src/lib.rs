//! Rust port of [`ryangjchandler/laravel-cloudflare-turnstile`](https://github.com/ryangjchandler/laravel-cloudflare-turnstile)
//! for [Laravel for Rust](https://github.com/laravel/rust-framework): Cloudflare Turnstile
//! verification, a validation rule, the widget markup and a test fake. Community package, not
//! affiliated with Laravel.
//!
//! The validation rule checks the token before sending it to Cloudflare and requires a
//! well-formed verification reply. The `minijinja` feature registers template helpers by
//! default. Enable `oxblade` to use the Blade helpers, components and directive.
//!
//! ```
//! use laravel::Application;
//! use laravel_rust_turnstile::TurnstileServiceProvider;
//!
//! let _builder = Application::configure().with_providers(|providers| {
//!     providers.add(TurnstileServiceProvider::new());
//! });
//! ```
//!
//! # Configuration
//!
//! `TURNSTILE_SITE_KEY` and `TURNSTILE_SECRET_KEY` are the keys Cloudflare gives you. The rest has
//! defaults that suit most applications; see [`TurnstileConfig`].
//!
//! # Testing
//!
//! [`testing::fake`] answers every token without a request, as PHP's `Turnstile::fake()`.

#![forbid(unsafe_code)]
#![deny(missing_docs)]

#[cfg(feature = "oxblade")]
pub mod blade;
pub mod testing;

mod client;
mod config;
mod http;
mod provider;
mod rule;
#[cfg(feature = "minijinja")]
mod views;

pub use client::TurnstileClient;
pub use config::{ConfigError, SecretKeySetting, TurnstileConfig};
pub use provider::TurnstileServiceProvider;
pub use rule::Turnstile;

pub use laravel_rust_turnstile_core::{
    DUMMY_TOKEN, Error, ErrorCode, Expectations, Locale, MAX_RESPONSE_BYTES, MAX_TOKEN_BYTES, Messages,
    RESPONSE_FIELD, Rejection, SCRIPT_URL, SITEVERIFY_URL, SecretKey, SiteKey, SiteverifyRequest,
    SiteverifyResponse, html, test_keys,
};

/// The version of this crate.
///
/// ```
/// assert!(!laravel_rust_turnstile::version().is_empty());
/// ```
#[must_use]
pub fn version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

#[cfg(test)]
mod tests {
    #[test]
    fn version_is_set() {
        assert_eq!(super::version(), env!("CARGO_PKG_VERSION"));
    }
}

// https://developers.cloudflare.com/turnstile/reference/supported-languages/
#[cfg(any(feature = "oxblade", feature = "minijinja"))]
fn widget_language() -> Option<String> {
    laravel::context::Context::current()?;
    let tag = laravel::lang::locale().to_ascii_lowercase().replace('_', "-");
    if tag == "zh-tw" || tag == "zh-hant" || tag.starts_with("zh-hant-") {
        return Some("zh-tw".into());
    }
    let base = tag.split('-').next()?;
    "ar bg zh hr cs da nl en fa fi fr de el he hi hu id it ja tlh ko lt ms nb pl pt ro ru sr sk sl es sw sv tl th tr uk vi"
        .split_whitespace().find(|code| *code == base).map(str::to_owned)
}
