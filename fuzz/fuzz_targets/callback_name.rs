//! A JavaScript function name, as the widget's callback attributes and the script tag's `onload`
//! take one.
//!
//! A name is accepted exactly when it is `^[A-Za-z_][A-Za-z0-9_]*$`: a letter or an underscore,
//! then letters, digits and underscores. Unlike the regular expression in the PHP package, a final
//! newline is not a name.
#![no_main]

use laravel_rust_turnstile_core::{SiteKey, html};
use libfuzzer_sys::fuzz_target;

const CALLBACKS: &[&str] = &[
    "data-callback",
    "data-expired-callback",
    "data-error-callback",
    "data-timeout-callback",
    "data-before-interactive-callback",
    "data-after-interactive-callback",
    "data-unsupported-callback",
];

fn is_identifier(name: &str) -> bool {
    let mut chars = name.chars();
    matches!(chars.next(), Some(c) if c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

fuzz_target!(|input: &str| {
    let onload = html::Scripts::new().onload(input.to_owned()).is_ok();
    assert_eq!(onload, is_identifier(input), "onload accepted {input:?}");

    let site_key = SiteKey::new("1x00000000000000000000AA").expect("the published test site key");
    for attribute in CALLBACKS {
        let accepted = html::Widget::new(&site_key)
            .attr(*attribute, input.to_owned())
            .is_ok();
        assert_eq!(accepted, is_identifier(input), "{attribute} accepted {input:?}");
    }

    // Any other attribute takes any text: it is markup, not code, and it is escaped.
    assert!(
        html::Widget::new(&site_key).attr("data-theme", input.to_owned()).is_ok(),
        "data-theme refused {input:?}"
    );
    // The script tag has no callback attributes at all.
    for attribute in CALLBACKS {
        assert!(
            html::Scripts::new().attr(*attribute, input.to_owned()).is_err(),
            "the script tag took `{attribute}`"
        );
        assert!(
            html::Scripts::new().flag(*attribute).is_err(),
            "the script tag took a bare `{attribute}`"
        );
    }
});
