//! Cloudflare's reply, read strictly.
//!
//! The input is a status (two bytes, little-endian) followed by the reply's body. Anything read
//! as a pass is checked against an independent reading of the same body, so a reply that is not
//! exactly what Cloudflare sends for a pass cannot be read as one.
#![no_main]

use laravel_rust_turnstile_core::{MAX_RESPONSE_BYTES, SiteverifyResponse};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|input: &[u8]| {
    let Some((status, body)) = input.split_first_chunk::<2>() else {
        return;
    };
    let status = u16::from_le_bytes(*status);
    let Ok(response) = SiteverifyResponse::parse(status, body) else {
        return;
    };

    // A reply is read only from status 200 and within the size cap.
    assert_eq!(status, 200, "a reply was read from another status");
    assert!(
        body.len() <= MAX_RESPONSE_BYTES,
        "a reply over the cap was read"
    );

    // An independent reading of the same body.
    let text = std::str::from_utf8(body).expect("a reply that was read is UTF-8");
    let value: serde_json::Value =
        serde_json::from_str(text).expect("a reply that was read is one JSON value");
    let serde_json::Value::Object(fields) = &value else {
        panic!("a reply that was read is not an object");
    };
    let success = fields.get("success").expect("a reply that was read has `success`");
    assert!(success.is_boolean(), "`success` is not a boolean and was read");
    assert_eq!(
        response.is_success(),
        success == &serde_json::Value::Bool(true),
        "read as a pass when it is not one, or the other way round"
    );

    // Every code comes back as it was sent, in order.
    if let Some(codes) = fields.get("error-codes") {
        let serde_json::Value::Array(codes) = codes else {
            panic!("`error-codes` is not an array and was read");
        };
        let sent: Vec<&str> = codes
            .iter()
            .map(|code| code.as_str().expect("every code is a string and was read"))
            .collect();
        let read: Vec<&str> = response
            .error_codes()
            .iter()
            .map(|code| code.as_str())
            .collect();
        assert_eq!(sent, read, "the codes came back changed");
    }

    if response.is_success() {
        // A pass has no codes next to it.
        assert!(response.error_codes().is_empty());
        // And it serialises to what PHP's `toArray()` gives for a pass.
        assert_eq!(
            serde_json::to_string(&response).expect("serialises"),
            r#"{"success":true,"error-codes":[]}"#
        );
    }
});
