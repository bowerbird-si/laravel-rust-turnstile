//! Rust port of `ryangjchandler/laravel-cloudflare-turnstile`: Cloudflare Turnstile
//! verification, validation rule, testing fakes and view helpers. Community package, not
//! affiliated with Laravel.
//!
//! Upstream: <https://github.com/ryangjchandler/laravel-cloudflare-turnstile>
//!
//! ```
//! assert_eq!(laravel_rust_turnstile::version(), env!("CARGO_PKG_VERSION"));
//! ```
#![forbid(unsafe_code)]
#![deny(missing_docs)]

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
