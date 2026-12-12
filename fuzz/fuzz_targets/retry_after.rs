#![no_main]

use laravel_rust_turnstile_core::retry_after_seconds;
use libfuzzer_sys::fuzz_target;
use std::time::Duration;

fuzz_target!(|input: &str| {
    let trimmed = input.trim();
    let digits = trimmed.strip_prefix('+').unwrap_or(trimmed);
    let parsed = (!digits.is_empty())
        .then(|| {
            digits.bytes().try_fold(0_u64, |seconds, byte| {
                if !byte.is_ascii_digit() {
                    return None;
                }
                seconds.checked_mul(10)?.checked_add(u64::from(byte - b'0'))
            })
        })
        .flatten();

    assert_eq!(retry_after_seconds(Some(input)), parsed.map(Duration::from_secs));
    assert_eq!(retry_after_seconds(None), None);
});
