//! The text a visitor and an application supply: the token, the idempotency key and both keys.
//!
//! The token and both keys are accepted exactly when they are 1 to their limit in bytes of
//! printable ASCII, without spaces. The idempotency key is accepted exactly when it is a UUID in
//! its hyphenated form. A token read back is the token given.
#![no_main]

use laravel_rust_turnstile_core::{
    MAX_IDEMPOTENCY_KEY_BYTES, MAX_TOKEN_BYTES, SecretKey, SiteKey, SiteverifyRequest,
};
use libfuzzer_sys::fuzz_target;

/// What the rules accept: 1 to `max` bytes of printable ASCII, without spaces.
fn acceptable(text: &str, max: usize) -> bool {
    !text.is_empty() && text.len() <= max && text.bytes().all(|byte| byte.is_ascii_graphic())
}

/// What the idempotency key's rule accepts: a UUID as text, 8, 4, 4, 4 and 12 hexadecimal digits.
fn uuid(text: &str) -> bool {
    let bytes = text.as_bytes();
    bytes.len() == MAX_IDEMPOTENCY_KEY_BYTES
        && bytes.iter().enumerate().all(|(index, byte)| match index {
            8 | 13 | 18 | 23 => *byte == b'-',
            _ => byte.is_ascii_hexdigit(),
        })
}

const KEY_BYTES: usize = 256;

fuzz_target!(|input: &str| {
    let token = SiteverifyRequest::from_token(input);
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
        uuid(input),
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
