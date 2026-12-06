//! The widget markup, whatever attributes a template hands it.
//!
//! The input's first line picks a builder: `s` for the script tag, anything else for the widget.
//! Then it gives attributes one per line: `name=value`, or `name` alone for one with no value.
//!
//! The rendered tag is read back with a tokenizer written here, and checked: it is one tag; every
//! attribute is on the builder's list for that tag; no name appears twice; an attribute the builder
//! accepted is on the tag with exactly the value given; a value never holds a quote or an angle
//! bracket; and a callback name is a plain identifier.
#![no_main]

use laravel_rust_turnstile_core::{SiteKey, html};
use libfuzzer_sys::fuzz_target;

/// Attributes that name a JavaScript function, so their value has to be an identifier.
const CALLBACKS: &[&str] = &[
    "data-callback",
    "data-expired-callback",
    "data-error-callback",
    "data-timeout-callback",
    "data-before-interactive-callback",
    "data-after-interactive-callback",
    "data-unsupported-callback",
];

const SITE_KEY: &str = "1x00000000000000000000AA";
const SCRIPT_URL: &str = "https://challenges.cloudflare.com/turnstile/v0/api.js";

fn is_identifier(name: &str) -> bool {
    let mut chars = name.chars();
    matches!(chars.next(), Some(c) if c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

fn is_callback(tag: &str, name: &str) -> bool {
    (tag == "script" && name == "onload") || CALLBACKS.contains(&name)
}

/// Whether the builder may put `name` on this tag.
fn allowed(tag: &str, name: &str) -> bool {
    if name == "onload" {
        return tag == "script";
    }
    if name.starts_with("on") {
        return false;
    }
    let plain: &[&str] = match tag {
        "script" => &["src", "async", "defer", "nonce", "id", "crossorigin", "integrity", "referrerpolicy"],
        _ => &["data-sitekey", "class", "id", "dir", "lang", "title", "role", "tabindex"],
    };
    plain.contains(&name)
        || (tag == "div" && CALLBACKS.contains(&name))
        || name.strip_prefix("data-").is_some_and(|rest| !rest.is_empty())
        || (tag == "div" && name.strip_prefix("aria-").is_some_and(|rest| !rest.is_empty()))
}

/// Whether the builder takes `name` as an attribute with no value.
fn allowed_bare(tag: &str, name: &str) -> bool {
    matches!(name, "async" | "defer")
        || (tag == "script" && matches!(name, "id" | "crossorigin" | "integrity" | "referrerpolicy"))
        || (tag == "script" && name.starts_with("data-") && name != "data-")
}

/// The index of the `>` that ends the start tag, outside any quoted value.
fn tag_end(tag: &str) -> usize {
    let mut quoted = false;
    for (index, byte) in tag.bytes().enumerate() {
        match byte {
            b'"' => quoted = !quoted,
            b'>' if !quoted => return index,
            _ => {}
        }
    }
    panic!("the markup is one tag: {tag}");
}

/// Reads the start tag: its name, and its attributes in order, each with its raw value and
/// that value decoded.
fn read_tag(tag: &str) -> (&str, Vec<(&str, Option<(String, String)>)>) {
    let body = tag.strip_prefix('<').expect("the markup is one tag");
    let inner = &body[..tag_end(body)];
    let (name, rest) = inner.split_once(' ').unwrap_or((inner, ""));
    let mut attributes = Vec::new();
    let mut rest = rest.trim_start();
    while !rest.is_empty() {
        let end = rest
            .find(|c: char| c.is_whitespace() || c == '=')
            .unwrap_or(rest.len());
        let name = &rest[..end];
        rest = &rest[end..];
        let value = if let Some(after) = rest.strip_prefix('=') {
            let quoted = after.strip_prefix('"').expect("a value is quoted");
            let close = quoted.find('"').expect("a value is closed");
            let raw = &quoted[..close];
            rest = &quoted[close + 1..];
            Some((
                raw.to_owned(),
                raw.replace("&quot;", "\"")
                    .replace("&#39;", "'")
                    .replace("&lt;", "<")
                    .replace("&gt;", ">")
                    .replace("&amp;", "&"),
            ))
        } else {
            None
        };
        attributes.push((name, value));
        rest = rest.trim_start();
    }
    (name, attributes)
}

fuzz_target!(|input: &str| {
    let Some((first, lines)) = input.split_once('\n') else {
        return;
    };
    let script = first == "s";
    let tag = if script { "script" } else { "div" };

    let site_key = SiteKey::new(SITE_KEY).expect("the published test site key");
    let mut scripts = html::Scripts::new();
    let mut widget = html::Widget::new(&site_key);
    // The attributes the builders accepted, and the classes given to the widget.
    let mut accepted: Vec<(String, String)> = Vec::new();
    let mut classes: Vec<String> = Vec::new();

    for line in lines.lines().filter(|line| !line.is_empty()) {
        let (name, value) = line.split_once('=').unwrap_or((line, ""));
        // A builder is moved by the call that may refuse it, so each call works on a clone.
        if script {
            match (name, value.is_empty()) {
                ("nonce", false) => scripts = scripts.nonce(value.to_owned()),
                ("onload", false) => {
                    if let Ok(built) = scripts.clone().onload(value.to_owned()) {
                        scripts = built;
                    }
                }
                (_, true) => {
                    if let Ok(built) = scripts.clone().flag(name.to_owned()) {
                        scripts = built;
                    }
                }
                (_, false) => {
                    if let Ok(built) = scripts.clone().attr(name.to_owned(), value.to_owned()) {
                        scripts = built;
                        accepted.push((name.to_owned(), value.to_owned()));
                    }
                }
            }
        } else if name == "class" && !value.is_empty() {
            widget = widget.class(value.to_owned());
            classes.push(value.to_owned());
        } else if let Ok(built) = widget.clone().attr(name.to_owned(), value.to_owned()) {
            widget = built;
            accepted.push((name.to_owned(), value.to_owned()));
        }
    }

    let rendered = if script { scripts.render() } else { widget.render() };
    let (name, attributes) = read_tag(&rendered);
    assert_eq!(name, tag, "{rendered}");
    // One start tag, then its end tag, and nothing else.
    let end = tag_end(&rendered);
    assert_eq!(
        &rendered[end + 1..],
        if script { "</script>" } else { "</div>" },
        "{rendered}"
    );

    let mut names: Vec<&str> = Vec::new();
    for (name, value) in &attributes {
        assert!(allowed(tag, name), "`{name}` is on the <{tag}>: {rendered}");
        assert!(!names.contains(name), "`{name}` is on the <{tag}> twice: {rendered}");
        names.push(name);
        match value {
            // As written in the tag, a value holds no quote, which would end it, and no angle
            // bracket: both are escaped.
            Some((raw, decoded)) => {
                assert!(!raw.contains(['"', '<', '>']), "`{name}` is not escaped: {rendered}");
                if is_callback(tag, name) {
                    assert!(is_identifier(decoded), "`{name}` is not an identifier: {rendered}");
                }
            }
            // Only the script tag's own attributes and ones added with no value are bare.
            None => assert!(
                script && allowed_bare(tag, name),
                "`{name}` has no value on the <{tag}>: {rendered}"
            ),
        }
    }

    // An accepted attribute is on the tag, and reads back as exactly the value that was given.
    for (name, value) in &accepted {
        let decoded = attributes
            .iter()
            .find(|(attribute, _)| attribute == name)
            .map(|(_, value)| value.as_ref().map(|(_, decoded)| decoded.as_str()))
            .expect("an accepted attribute is on the tag");
        assert_eq!(
            decoded.as_deref(),
            Some(value.as_str()),
            "`{name}` came back changed: {rendered}"
        );
    }

    if script {
        assert!(rendered.starts_with(&format!("<script src=\"{SCRIPT_URL}\" async defer")), "{rendered}");
    } else {
        let site_key = attributes
            .iter()
            .find(|(name, _)| *name == "data-sitekey")
            .map(|(_, value)| value.as_ref().map(|(_, decoded)| decoded.as_str()))
            .expect("the widget has its site key");
        assert_eq!(site_key.as_deref(), Some(SITE_KEY));
        let mut expected = String::from("cf-turnstile");
        for class in &classes {
            for one in class.split_whitespace() {
                expected.push(' ');
                expected.push_str(one);
            }
        }
        let class = attributes
            .iter()
            .find(|(name, _)| *name == "class")
            .map(|(_, value)| value.as_ref().map(|(_, decoded)| decoded.as_str()))
            .expect("the widget has its class");
        assert_eq!(class.as_deref(), Some(expected.as_str()), "{rendered}");
    }
});
