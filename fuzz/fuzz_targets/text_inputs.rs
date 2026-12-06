//! The text a visitor and an application supply: the token, the idempotency key and both keys.
//!
//! Each is accepted exactly when it is 1 to its limit in bytes of printable ASCII, without
//! spaces, and a token read back is the token given.
#![no_main]

use laravel_rust_turnstile_core::{
    MAX_IDEMPOTENCY_KEY_BYTES, MAX_TOKEN_BYTES, SecretKey, SiteKey, SiteverifyRequest,
};
use libfuzzer_sys::fuzz_target;

/// What the rules accept: 1 to `max` bytes of printable ASCII, without spaces.
fn acceptable(text: &str, max: usize) -> bool {
    !text.is_empty() && text.len() <= max && text.bytes().all(|byte| byte.is_ascii_graphic())
}

const KEY_BYTES: usize = 256;

fuzz_target!(|input: &str| {
    let token = SiteverifyRequest::new(input);
    assert_eq!(
        token.is_ok(),
        acceptable(input, MAX_TOKEN_BYTES),
        "a token was accepted or refused against its rule: {input:?}"
    );
    if let Ok(token) = token {
        assert_eq!(token.token(), input, "a token came back changed");
    }

    let request = SiteverifyRequest::new("tok").expect("a valid token");
    assert_eq!(
        request.with_idempotency_key(input).is_ok(),
        acceptable(input, MAX_IDEMPOTENCY_KEY_BYTES),
        "an idempotency key was accepted or refused against its rule: {input:?}"
    );

    assert_eq!(
        SiteKey::new(input).is_ok(),
        acceptable(input, KEY_BYTES),
        "a site key was accepted or refused against its rule: {input:?}"
    );
    assert_eq!(
        SecretKey::new(input).is_ok(),
        acceptable(input, KEY_BYTES),
        "a secret key was accepted or refused against its rule: {input:?}"
    );
});
