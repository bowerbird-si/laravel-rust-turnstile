//! Framework-free core for `laravel-rust-turnstile`, a Rust port of
//! [`ryangjchandler/laravel-cloudflare-turnstile`](https://github.com/ryangjchandler/laravel-cloudflare-turnstile).
//! Community package, not affiliated with Laravel.
//!
//! This crate has no I/O. It holds the pieces a `siteverify` client needs, so the same rules apply
//! wherever the request is sent from:
//!
//! - [`SiteverifyRequest`] validates the token and builds the form body; [`SiteverifyResponse::parse`]
//!   reads Cloudflare's reply strictly.
//! - [`Expectations`] checks the reply's `hostname`, `action` and `cdata`.
//! - [`Messages`] and [`ErrorCode`] carry the PHP package's validation messages.
//! - [`html::Scripts`] and [`html::Widget`] render the widget markup.
//!
//! ```
//! use laravel_rust_turnstile_core::{ErrorCode, SiteverifyResponse};
//!
//! let response = SiteverifyResponse::parse(
//!     200,
//!     br#"{"success":false,"error-codes":["invalid-input-response"]}"#,
//! )
//! .unwrap();
//!
//! assert_eq!(response.error_codes(), [ErrorCode::InvalidInputResponse]);
//! ```
#![forbid(unsafe_code)]
#![deny(missing_docs)]

pub mod html;
mod keys;
mod messages;
mod request;
mod response;

pub use keys::{SecretKey, SiteKey};
pub use messages::{ErrorCode, Locale, Messages};
pub use request::{SiteverifyForm, SiteverifyRequest};
pub use response::{Expectations, Rejection, SiteverifyResponse};

/// The version of this crate.
///
/// ```
/// assert!(!laravel_rust_turnstile_core::version().is_empty());
/// ```
#[must_use]
pub fn version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

/// Cloudflare's `siteverify` endpoint. PHP: the URL in `Client::siteverify()`.
pub const SITEVERIFY_URL: &str = "https://challenges.cloudflare.com/turnstile/v0/siteverify";

/// Cloudflare's widget script. PHP: `resources/views/components/scripts.blade.php`.
pub const SCRIPT_URL: &str = "https://challenges.cloudflare.com/turnstile/v0/api.js";

/// The form field the widget writes its token into.
pub const RESPONSE_FIELD: &str = "cf-turnstile-response";

/// The token the test site keys produce, and the one to post in tests. PHP:
/// `ClientInterface::RESPONSE_DUMMY_TOKEN`.
pub const DUMMY_TOKEN: &str = "XXXX.DUMMY.TOKEN.XXXX";

/// The longest token Cloudflare accepts, in bytes.
pub const MAX_TOKEN_BYTES: usize = 2048;

/// The longest `siteverify` reply this crate reads, in bytes. Cloudflare's reply is a few hundred
/// bytes; anything larger is not a reply.
pub const MAX_RESPONSE_BYTES: usize = 64 * 1024;

/// The length of an `idempotency_key` in bytes: a UUID in its hyphenated form, which is what
/// Cloudflare asks for.
pub const MAX_IDEMPOTENCY_KEY_BYTES: usize = 36;

/// Cloudflare's published test keys. They pass or fail on purpose, on any hostname, and never
/// prove a visitor solved anything. See [Cloudflare's testing page](https://developers.cloudflare.com/turnstile/troubleshooting/testing/).
pub mod test_keys {
    /// A visible widget that always passes.
    pub const SITE_KEY_PASSES: &str = "1x00000000000000000000AA";
    /// A visible widget that always fails.
    pub const SITE_KEY_BLOCKS: &str = "2x00000000000000000000AB";
    /// An invisible widget that always passes.
    pub const SITE_KEY_PASSES_INVISIBLE: &str = "1x00000000000000000000BB";
    /// An invisible widget that always fails.
    pub const SITE_KEY_BLOCKS_INVISIBLE: &str = "2x00000000000000000000BB";
    /// A widget that always asks for an interaction.
    pub const SITE_KEY_INTERACTIVE: &str = "3x00000000000000000000FF";

    /// A secret that accepts every token.
    pub const SECRET_KEY_PASSES: &str = "1x0000000000000000000000000000000AA";
    /// A secret that rejects every token.
    pub const SECRET_KEY_FAILS: &str = "2x0000000000000000000000000000000AA";
    /// A secret that reports every token as already spent.
    pub const SECRET_KEY_SPENT: &str = "3x0000000000000000000000000000000AA";

    /// Every test site key.
    pub(crate) const SITE_KEYS: [&str; 5] = [
        SITE_KEY_PASSES,
        SITE_KEY_BLOCKS,
        SITE_KEY_PASSES_INVISIBLE,
        SITE_KEY_BLOCKS_INVISIBLE,
        SITE_KEY_INTERACTIVE,
    ];

    /// Every test secret key.
    pub(crate) const SECRET_KEYS: [&str; 3] = [SECRET_KEY_PASSES, SECRET_KEY_FAILS, SECRET_KEY_SPENT];
}

/// Whether a status is worth another attempt: `408`, `429`, and every `5xx`.
///
/// PHP retries any non-200 reply, `400` and `403` included, which cannot succeed on a second try.
#[must_use]
#[doc(hidden)]
pub fn is_retryable_status(status: u16) -> bool {
    status == 408 || status == 429 || (500..600).contains(&status)
}

/// Whether a `siteverify` endpoint is `http` on a loopback address written as an address:
/// `127.0.0.1` or `::1`. Only a local server standing in for Cloudflare uses it. A name is not
/// enough: `localhost` is resolved by the system, and a wrong resolution would send the secret
/// somewhere else.
///
/// The address is read the way the HTTP client reads it, with the same URL parser, so a host
/// written in an unusual form is judged by where it really points.
#[doc(hidden)]
#[must_use]
pub fn is_loopback_endpoint(endpoint: &str) -> bool {
    let Ok(url) = url::Url::parse(endpoint) else {
        return false;
    };
    url.scheme() == "http"
        && match url.host() {
            Some(url::Host::Domain(_)) => false,
            Some(url::Host::Ipv4(ip)) => ip.is_loopback(),
            Some(url::Host::Ipv6(ip)) => ip.is_loopback(),
            None => false,
        }
}

/// Whether a `siteverify` endpoint may be used: `https` anywhere, or `http` on a loopback
/// address, so a local test server can stand in for Cloudflare. Cleartext to any other host would
/// send the secret key where anyone could read it.
///
/// The address is read the way the HTTP client reads it, with the same URL parser, so a host
/// written in an unusual form is judged by where it really points.
#[doc(hidden)]
#[must_use]
pub fn is_allowed_endpoint(endpoint: &str) -> bool {
    is_loopback_endpoint(endpoint)
        || url::Url::parse(endpoint).is_ok_and(|url| url.scheme() == "https" && url.host_str().is_some())
}

/// An invalid key, token or attribute. The message never contains a secret or a token.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum Error {
    /// The key is empty, too long or not printable ASCII.
    #[error("the Turnstile secret key is empty or not printable ASCII")]
    InvalidSecretKey,
    /// The key is empty, too long or not printable ASCII.
    #[error("the Turnstile site key is empty or not printable ASCII")]
    InvalidSiteKey,
    /// The token is empty.
    #[error("the Turnstile token is empty")]
    MissingToken,
    /// The token is longer than [`MAX_TOKEN_BYTES`] or not printable ASCII.
    #[error("the Turnstile token is too long or not printable ASCII")]
    InvalidToken,
    /// The key is not a UUID in its hyphenated form.
    #[error("the Turnstile idempotency key is not a UUID")]
    InvalidIdempotencyKey,
    /// The reply did not have status 200.
    #[error("Turnstile replied with status {0}")]
    ResponseStatus(u16),
    /// The reply is longer than [`MAX_RESPONSE_BYTES`].
    #[error("the Turnstile reply is longer than {} bytes", MAX_RESPONSE_BYTES)]
    ResponseTooLarge,
    /// The reply is not UTF-8, not one JSON object, or its fields have the wrong shape.
    #[error("the Turnstile reply is not a well-formed siteverify response")]
    MalformedResponse,
    /// An attribute name is not a plain HTML attribute name.
    #[error("`{0}` is not a valid HTML attribute name")]
    InvalidAttributeName(String),
    /// The same attribute was given twice.
    #[error("the attribute `{0}` was given twice")]
    DuplicateAttribute(String),
    /// The attribute is set by the package and cannot be given.
    #[error("the attribute `{0}` is set by the package and cannot be overridden")]
    ReservedAttribute(String),
    /// The attribute is not on this element's allowlist.
    #[error("the attribute `{0}` is not allowed on this element")]
    DisallowedAttribute(String),
    /// A callback name is not a JavaScript identifier.
    #[error("a callback name must match ^[A-Za-z_][A-Za-z0-9_]*$")]
    InvalidCallbackName,
    /// A callback attribute was given with no value, so it names no function.
    #[error("the callback attribute `{0}` needs a function name")]
    CallbackNeedsName(String),
}

/// Reads the number of seconds in a Siteverify `Retry-After` header.
#[doc(hidden)]
#[must_use]
pub fn retry_after_seconds(value: Option<&str>) -> Option<std::time::Duration> {
    value
        .and_then(|seconds| seconds.trim().parse::<u64>().ok())
        .map(std::time::Duration::from_secs)
}

#[cfg(test)]
mod tests {
    #[test]
    fn version_is_set() {
        assert_eq!(super::version(), env!("CARGO_PKG_VERSION"));
    }

    #[test]
    fn an_endpoint_is_https_or_http_on_loopback() {
        for good in [
            "https://challenges.cloudflare.com/turnstile/v0/siteverify",
            "https://challenges.cloudflare-cn.com/turnstile/v0/siteverify",
            "https://example.com",
            // The URL parser reads this as https://x/, so it is an https endpoint.
            "https:///x",
            "http://127.0.0.1:8080/siteverify",
            // Any address of the loopback block.
            "http://127.0.0.2/x",
            "http://[::1]:8080/siteverify",
            "http://user:pw@127.0.0.1:8080/x",
        ] {
            assert!(super::is_allowed_endpoint(good), "{good}");
        }
        for bad in [
            "",
            "http://example.com/siteverify",
            "http://192.168.1.2/siteverify",
            "ftp://127.0.0.1/x",
            "file:///etc/passwd",
            "challenges.cloudflare.com/turnstile/v0/siteverify",
            "http://127.0.0.1.evil.example/x",
            "http://evil@localhost.evil.example/x",
            "http://127.0.0.1@evil.example/x",
            "http://localhost.evil.example/",
            "http://sub.localhost/",
            "http://localhost/siteverify",
            "http://LOCALHOST/x",
        ] {
            assert!(!super::is_allowed_endpoint(bad), "{bad}");
        }
    }
}
