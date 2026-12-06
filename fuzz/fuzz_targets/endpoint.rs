//! The endpoint rule: `https` anywhere, or `http` on a loopback address.
//!
//! An accepted endpoint is checked again: it has to be a URL whose scheme is `https`, or `http`
//! with a loopback host. Nothing that is not a URL is accepted. The oracle shares the URL parser
//! with the rule, so it checks the rule and guards against crashes, not the parser itself.
#![no_main]

use laravel_rust_turnstile_core::is_allowed_endpoint;
use libfuzzer_sys::fuzz_target;

fuzz_target!(|input: &str| {
    let accepted = is_allowed_endpoint(input);
    let Ok(url) = url::Url::parse(input) else {
        assert!(!accepted, "accepted what is not a URL: {input:?}");
        return;
    };
    if !accepted {
        return;
    }
    match url.scheme() {
        "https" => assert!(url.host_str().is_some(), "https without a host: {input:?}"),
        "http" => {
            let loopback = match url.host() {
                Some(url::Host::Domain(host)) => host == "localhost",
                Some(url::Host::Ipv4(ip)) => ip.is_loopback(),
                Some(url::Host::Ipv6(ip)) => ip.is_loopback(),
                None => false,
            };
            assert!(
                loopback,
                "accepted http to a host that is not loopback: {input:?} ({})",
                url.host_str().unwrap_or("")
            );
        }
        other => panic!("accepted a {other} endpoint: {input:?}"),
    }
});
