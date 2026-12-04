//! Framework-free core for `laravel-rust-turnstile`, porting
//! `ryangjchandler/laravel-cloudflare-turnstile`. Community package, not affiliated with Laravel.
//!
//! Upstream: <https://github.com/ryangjchandler/laravel-cloudflare-turnstile>
#![forbid(unsafe_code)]
#![deny(missing_docs)]

/// The version of this crate.
///
/// ```
/// assert!(!laravel_rust_turnstile_core::version().is_empty());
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
