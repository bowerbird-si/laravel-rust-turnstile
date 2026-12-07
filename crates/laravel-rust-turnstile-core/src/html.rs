//! Markup for the widget. PHP: `resources/views/components/scripts.blade.php` and
//! `resources/views/components/turnstile.blade.php`.
//!
//! PHP renders every attribute a template passes. These builders allow a fixed set per element,
//! escape every value, and keep the attributes the package sets itself from being replaced.
//!
//! ```
//! use laravel_rust_turnstile_core::{html, SiteKey};
//!
//! let site_key = SiteKey::new("1x00000000000000000000AA").unwrap();
//! let widget = html::Widget::new(&site_key).attr("data-theme", "dark").unwrap();
//!
//! assert_eq!(
//!     widget.render(),
//!     "<div data-sitekey=\"1x00000000000000000000AA\" class=\"cf-turnstile\" data-theme=\"dark\"></div>"
//! );
//! ```

use crate::{Error, SCRIPT_URL, SiteKey};

/// The `<script>` tag that loads Cloudflare's widget script.
///
/// PHP: `<x-turnstile.scripts />`, which prints every attribute it is given onto the tag.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Scripts {
    nonce: Option<String>,
    onload: Option<String>,
    attrs: Vec<(String, Option<String>)>,
}

impl Scripts {
    /// `<script src="…" async defer></script>`, and nothing else.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// A Content Security Policy nonce for the tag. Giving it again replaces it.
    ///
    /// PHP passes a `nonce` attribute through to the tag.
    #[must_use]
    pub fn nonce(mut self, nonce: impl Into<String>) -> Self {
        self.nonce = Some(nonce.into());
        self
    }

    /// Name a function for the script to call once it has loaded. Giving it again replaces it.
    ///
    /// The name goes into the script's address, as Cloudflare's own load-callback parameter:
    /// `api.js?onload=name`. It is not an HTML event handler, so a Content Security Policy that
    /// forbids inline handlers does not block it.
    ///
    /// The address is read as JavaScript, so the name has to be a plain identifier.
    ///
    /// # Errors
    ///
    /// [`Error::InvalidCallbackName`] when `callback` is not `^[A-Za-z_][A-Za-z0-9_]*$`.
    pub fn onload(mut self, callback: impl Into<String>) -> Result<Self, Error> {
        let callback = callback.into();
        check_callback_name(&callback)?;
        self.onload = Some(callback);
        Ok(self)
    }

    /// One more attribute.
    ///
    /// # Errors
    ///
    /// [`Error::InvalidAttributeName`], [`Error::DuplicateAttribute`],
    /// [`Error::ReservedAttribute`] or [`Error::DisallowedAttribute`].
    pub fn attr(mut self, name: impl Into<String>, value: impl Into<String>) -> Result<Self, Error> {
        self.push(name.into(), Some(value.into()))?;
        Ok(self)
    }

    /// One more attribute with no value.
    ///
    /// Not in PHP: an attribute PHP is given without a value is printed as a name alone.
    ///
    /// ```
    /// use laravel_rust_turnstile_core::html;
    ///
    /// let scripts = html::Scripts::new().flag("crossorigin").unwrap();
    ///
    /// assert!(scripts.render().ends_with(" crossorigin></script>"));
    /// ```
    ///
    /// # Errors
    ///
    /// As [`attr`](Self::attr).
    pub fn flag(mut self, name: impl Into<String>) -> Result<Self, Error> {
        self.push(name.into(), None)?;
        Ok(self)
    }

    fn push(&mut self, name: String, value: Option<String>) -> Result<(), Error> {
        check_name(
            &name,
            SCRIPT_ATTRIBUTES,
            SCRIPT_RESERVED,
            false,
            self.attrs.iter().map(|(that, _)| that.as_str()),
        )?;
        self.attrs.push((name, value));
        Ok(())
    }

    /// The tag. With a load callback, the script's address ends in `?onload=<name>`.
    ///
    #[must_use]
    pub fn render(&self) -> String {
        let mut tag = format!("<script src=\"{SCRIPT_URL}");
        if let Some(onload) = &self.onload {
            // The name is a plain identifier, so this escapes nothing. It keeps one rule for
            // every value in the tag.
            tag.push_str("?onload=");
            tag.push_str(&escape(onload));
        }
        tag.push_str("\" async defer");
        if let Some(nonce) = &self.nonce {
            tag.push_str(" nonce=\"");
            tag.push_str(&escape(nonce));
            tag.push('"');
        }
        for (name, value) in &self.attrs {
            tag.push(' ');
            tag.push_str(name);
            if let Some(value) = value {
                tag.push_str("=\"");
                tag.push_str(&escape(value));
                tag.push('"');
            }
        }
        tag.push_str("></script>");
        tag
    }
}

/// The widget's `<div>`.
///
/// PHP: `<x-turnstile />`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Widget {
    site_key: String,
    classes: Vec<String>,
    attrs: Vec<(String, Option<String>)>,
}

impl Widget {
    /// The widget for `site_key`, with the class `cf-turnstile`.
    #[must_use]
    pub fn new(site_key: &SiteKey) -> Self {
        Self {
            site_key: site_key.as_str().to_owned(),
            classes: vec!["cf-turnstile".to_owned()],
            attrs: Vec::new(),
        }
    }

    /// Add a class after `cf-turnstile`. Each call adds one more.
    #[must_use]
    pub fn class(mut self, class: impl Into<String>) -> Self {
        for one in class.into().split_whitespace() {
            self.classes.push(one.to_owned());
        }
        self
    }

    /// One more attribute, such as `data-theme` or `data-callback`.
    ///
    /// # Errors
    ///
    /// [`Error::InvalidAttributeName`], [`Error::DuplicateAttribute`],
    /// [`Error::ReservedAttribute`] or [`Error::DisallowedAttribute`], and
    /// [`Error::InvalidCallbackName`] for a callback attribute whose value is not a plain
    /// identifier.
    pub fn attr(mut self, name: impl Into<String>, value: impl Into<String>) -> Result<Self, Error> {
        let name = name.into();
        let value = value.into();
        if CALLBACK_ATTRIBUTES.contains(&name.as_str()) {
            check_callback_name(&value)?;
        }
        // `class` is merged by `Widget::class`, so it is not an attribute here.
        check_name(
            &name,
            WIDGET_ATTRIBUTES,
            WIDGET_RESERVED,
            true,
            self.attrs.iter().map(|(that, _)| that.as_str()),
        )?;
        self.attrs.push((name, Some(value)));
        Ok(self)
    }

    /// One more attribute with no value, as HTML reads a boolean attribute.
    ///
    /// Not in PHP: an attribute PHP is given without a value is printed as a name alone.
    ///
    /// ```
    /// use laravel_rust_turnstile_core::{SiteKey, html};
    ///
    /// let site_key = SiteKey::new("1x00000000000000000000AA").unwrap();
    /// let widget = html::Widget::new(&site_key).flag("data-x").unwrap();
    ///
    /// assert!(widget.render().ends_with(" data-x></div>"));
    /// ```
    ///
    /// # Errors
    ///
    /// As [`attr`](Self::attr), and [`Error::CallbackNeedsName`] for a callback attribute: with
    /// no value it names no function.
    pub fn flag(mut self, name: impl Into<String>) -> Result<Self, Error> {
        let name = name.into();
        if CALLBACK_ATTRIBUTES.contains(&name.as_str()) {
            return Err(Error::CallbackNeedsName(name));
        }
        check_name(
            &name,
            WIDGET_ATTRIBUTES,
            WIDGET_RESERVED,
            true,
            self.attrs.iter().map(|(that, _)| that.as_str()),
        )?;
        self.attrs.push((name, None));
        Ok(self)
    }

    /// The markup.
    ///
    #[must_use]
    pub fn render(&self) -> String {
        let mut tag = format!("<div data-sitekey=\"{}\"", escape(&self.site_key));
        if !self.classes.is_empty() {
            tag.push_str(" class=\"");
            tag.push_str(&escape(&self.classes.join(" ")));
            tag.push('"');
        }
        for (name, value) in &self.attrs {
            tag.push(' ');
            tag.push_str(name);
            if let Some(value) = value {
                tag.push_str("=\"");
                tag.push_str(&escape(value));
                tag.push('"');
            }
        }
        tag.push_str("></div>");
        tag
    }
}

/// Checks a JavaScript function name, as the widget's callback attributes and the script tag's
/// `onload` take one.
///
/// PHP: `turnstile.blade.php` builds callback names from the widget's `id` after checking it with
/// `/^[a-zA-Z_][a-zA-Z0-9_]*$/`.
///
/// # Errors
///
/// [`Error::InvalidCallbackName`] when `name` is not `^[A-Za-z_][A-Za-z0-9_]*$`. Unlike PHP's
/// regular expression, a final newline is not accepted here.
fn check_callback_name(name: &str) -> Result<(), Error> {
    let mut chars = name.chars();
    let first = chars.next().ok_or(Error::InvalidCallbackName)?;
    let valid = |c: char| c.is_ascii_alphanumeric() || c == '_';
    if (first.is_ascii_alphabetic() || first == '_') && chars.all(valid) {
        Ok(())
    } else {
        Err(Error::InvalidCallbackName)
    }
}

/// Attributes `Scripts` accepts besides the ones it sets: the script tag's own, and `data-*`.
/// `nonce` and `onload` have their own methods, which check what they are given.
const SCRIPT_ATTRIBUTES: &[&str] = &["id", "crossorigin", "integrity", "referrerpolicy"];

/// The attributes `Scripts` sets itself. Giving one of these is an error, where PHP would print it
/// a second time.
const SCRIPT_RESERVED: &[&str] = &["src", "async", "defer", "nonce", "onload"];

/// Callback attributes whose value names a JavaScript function.
const CALLBACK_ATTRIBUTES: &[&str] = &[
    "data-callback",
    "data-expired-callback",
    "data-error-callback",
    "data-timeout-callback",
    "data-before-interactive-callback",
    "data-after-interactive-callback",
    "data-unsupported-callback",
];

/// Attributes `Widget` accepts besides `aria-*`, `data-*` and the callback attributes. `class` is
/// merged through [`Widget::class`], so it is reserved here.
const WIDGET_ATTRIBUTES: &[&str] = &["id", "dir", "lang", "title", "role", "tabindex"];

/// The attribute `Widget` sets itself. Giving it is an error, where PHP would print it a second time.
const WIDGET_RESERVED: &[&str] = &["data-sitekey", "class"];

/// Checks an attribute name against what one element accepts.
///
/// A name is plain lowercase ASCII with `-` and `_`, at most 64 bytes. The element's own attributes
/// are reserved, everything else has to be allowed by name or be a non-empty `data-*`. The widget
/// also takes `aria-*` and the callback attributes; the script tag takes neither.
fn check_name<'a>(
    name: &str,
    allowed: &[&str],
    reserved: &[&str],
    widget: bool,
    given: impl IntoIterator<Item = &'a str>,
) -> Result<(), Error> {
    let plain = (1..=64).contains(&name.len())
        && name
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-' || byte == b'_');
    if !plain {
        return Err(Error::InvalidAttributeName(name.to_owned()));
    }
    if reserved.contains(&name) {
        return Err(Error::ReservedAttribute(name.to_owned()));
    }
    let data = name.strip_prefix("data-").is_some_and(|rest| !rest.is_empty());
    // An accessibility attribute is text the browser reads aloud, so it cannot run anything.
    let aria = widget && name.strip_prefix("aria-").is_some_and(|rest| !rest.is_empty());
    // A callback attribute names a function Turnstile calls, so it belongs to the widget alone.
    let callback = CALLBACK_ATTRIBUTES.contains(&name);
    let listed = allowed.contains(&name) || data || (widget && (aria || callback));
    if !listed || (callback && !widget) {
        return Err(Error::DisallowedAttribute(name.to_owned()));
    }
    if given.into_iter().any(|that| that == name) {
        return Err(Error::DuplicateAttribute(name.to_owned()));
    }
    Ok(())
}

/// Escapes text for an HTML attribute value.
fn escape(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for c in value.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn site_key() -> SiteKey {
        SiteKey::new("1x00000000000000000000AA").unwrap()
    }

    #[test]
    fn the_script_tag_matches_php() {
        // view_scripts_default, view_scripts_nonce, view_scripts_data_attribute
        assert_eq!(
            Scripts::new().render(),
            r#"<script src="https://challenges.cloudflare.com/turnstile/v0/api.js" async defer></script>"#
        );
        assert_eq!(
            Scripts::new().nonce("abc123").render(),
            r#"<script src="https://challenges.cloudflare.com/turnstile/v0/api.js" async defer nonce="abc123"></script>"#
        );
        assert_eq!(
            Scripts::new().attr("data-foo", "bar").unwrap().render(),
            r#"<script src="https://challenges.cloudflare.com/turnstile/v0/api.js" async defer data-foo="bar"></script>"#
        );
    }

    #[test]
    fn the_script_tag_keeps_its_own_attributes() {
        // view_scripts_duplicate_src, view_scripts_event_handler: PHP prints both
        assert_eq!(
            Scripts::new().attr("src", "https://evil.example/api.js"),
            Err(Error::ReservedAttribute("src".into()))
        );
        for reserved in ["src", "async", "defer", "nonce", "onload"] {
            assert_eq!(
                Scripts::new().attr(reserved, "x"),
                Err(Error::ReservedAttribute(reserved.into())),
                "{reserved}"
            );
        }
        // An uppercase name is not a way around that.
        assert_eq!(
            Scripts::new().flag("DEFER"),
            Err(Error::InvalidAttributeName("DEFER".into()))
        );
        assert_eq!(
            Scripts::new().attr("style", "color:red"),
            Err(Error::DisallowedAttribute("style".into()))
        );
    }

    #[test]
    fn the_script_tag_escapes_values() {
        // view_scripts_escaping
        assert_eq!(
            Scripts::new().attr("data-x", "a\"b<c>&d'").unwrap().render(),
            r#"<script src="https://challenges.cloudflare.com/turnstile/v0/api.js" async defer data-x="a&quot;b&lt;c&gt;&amp;d&#39;"></script>"#
        );
    }

    #[test]
    fn the_widget_matches_php_for_the_documented_options() {
        // view_widget_default, view_widget_custom_class, view_widget_action, view_widget_cdata,
        // view_widget_callback, view_widget_theme, view_widget_tabindex,
        // view_widget_all_documented_options
        let base = r#"<div data-sitekey="1x00000000000000000000AA" class="cf-turnstile""#;
        assert_eq!(Widget::new(&site_key()).render(), format!("{base}></div>"));
        assert_eq!(
            Widget::new(&site_key()).class("extra-class").render(),
            r#"<div data-sitekey="1x00000000000000000000AA" class="cf-turnstile extra-class"></div>"#
        );
        let all = Widget::new(&site_key())
            .attr("data-action", "login")
            .unwrap()
            .attr("data-cdata", "sessionid-123456789")
            .unwrap()
            .attr("data-callback", "callback")
            .unwrap()
            .attr("data-expired-callback", "expiredCallback")
            .unwrap()
            .attr("data-error-callback", "errorCallback")
            .unwrap()
            .attr("data-theme", "dark")
            .unwrap()
            .attr("data-tabindex", "1")
            .unwrap()
            .render();
        assert_eq!(
            all,
            format!(
                "{base} data-action=\"login\" data-cdata=\"sessionid-123456789\" data-callback=\"callback\" data-expired-callback=\"expiredCallback\" data-error-callback=\"errorCallback\" data-theme=\"dark\" data-tabindex=\"1\"></div>"
            )
        );
    }

    #[test]
    fn the_widget_escapes_the_site_key_and_values() {
        // view_widget_site_key_escaping, view_widget_escaping
        assert_eq!(
            Widget::new(&SiteKey::new("1x0000<>\"&AA").unwrap()).render(),
            r#"<div data-sitekey="1x0000&lt;&gt;&quot;&amp;AA" class="cf-turnstile"></div>"#
        );
        assert_eq!(
            Widget::new(&site_key())
                .attr("data-action", "a\"b<c>&d")
                .unwrap()
                .render(),
            r#"<div data-sitekey="1x00000000000000000000AA" class="cf-turnstile" data-action="a&quot;b&lt;c&gt;&amp;d"></div>"#
        );
    }

    #[test]
    fn the_widget_keeps_its_site_key_and_refuses_handlers() {
        // view_widget_overrides_sitekey, view_widget_event_handler
        assert_eq!(
            Widget::new(&site_key()).attr("data-sitekey", "2x00000000000000000000AB"),
            Err(Error::ReservedAttribute("data-sitekey".into()))
        );
        assert_eq!(
            Widget::new(&site_key()).attr("onclick", "alert(1)"),
            Err(Error::DisallowedAttribute("onclick".into()))
        );
        assert_eq!(
            Widget::new(&site_key()).attr("ONCLICK", "alert(1)"),
            Err(Error::InvalidAttributeName("ONCLICK".into()))
        );
        assert_eq!(
            Widget::new(&site_key()).attr("class", "injected"),
            Err(Error::ReservedAttribute("class".into()))
        );
    }

    #[test]
    fn accessibility_attributes_are_accepted_on_the_widget() {
        // view_widget_custom_attr
        let widget = Widget::new(&site_key())
            .attr("data-size", "compact")
            .unwrap()
            .attr("aria-label", "Human check")
            .unwrap()
            .render();
        assert!(
            widget.ends_with(r#" data-size="compact" aria-label="Human check"></div>"#),
            "{widget}"
        );
        assert_eq!(
            Widget::new(&site_key()).attr("aria-", "x"),
            Err(Error::DisallowedAttribute("aria-".into())),
            "a bare `aria-` is not an attribute"
        );
        assert_eq!(
            Scripts::new().attr("aria-label", "x"),
            Err(Error::DisallowedAttribute("aria-label".into())),
            "the script tag has no accessibility attributes"
        );
    }

    #[test]
    fn id_is_an_ordinary_attribute() {
        // view_widget_custom_id: PHP drops it; the port renders it
        assert_eq!(
            Widget::new(&site_key()).attr("id", "my_widget").unwrap().render(),
            r#"<div data-sitekey="1x00000000000000000000AA" class="cf-turnstile" id="my_widget"></div>"#
        );
    }

    #[test]
    fn callback_names_have_to_be_identifiers() {
        for good in ["testCallback", "_cb", "a1_B"] {
            assert!(
                Widget::new(&site_key()).attr("data-callback", good).is_ok(),
                "{good}"
            );
        }
        // view_widget_invalid_id_*, view_widget_id_trailing_newline, view_widget_id_empty
        for bad in [
            "invalid id",
            "invalid-id",
            "custom_id\n",
            "1abc",
            "",
            "a.b",
            "a();x",
        ] {
            assert_eq!(
                Widget::new(&site_key()).attr("data-callback", bad),
                Err(Error::InvalidCallbackName),
                "{bad:?}"
            );
        }
    }

    #[test]
    fn a_duplicate_attribute_is_an_error() {
        assert_eq!(
            Widget::new(&site_key())
                .attr("data-theme", "dark")
                .unwrap()
                .attr("data-theme", "light"),
            Err(Error::DuplicateAttribute("data-theme".into()))
        );
        assert_eq!(
            Scripts::new().attr("data-x", "1").unwrap().attr("data-x", "2"),
            Err(Error::DuplicateAttribute("data-x".into()))
        );
    }

    #[test]
    fn a_load_callback_goes_into_the_scripts_address() {
        let scripts = Scripts::new()
            .nonce("abc123")
            .onload("widgetLoaded")
            .unwrap()
            .render();
        assert_eq!(
            scripts,
            r#"<script src="https://challenges.cloudflare.com/turnstile/v0/api.js?onload=widgetLoaded" async defer nonce="abc123"></script>"#
        );
        // Cloudflare's own parameter is all there is: no HTML event handler, which a Content
        // Security Policy that forbids inline handlers would block.
        assert!(!scripts.contains(" onload="), "{scripts}");
        // Giving the nonce again replaces it.
        let replaced = Scripts::new().nonce("a").nonce("b").render();
        assert_eq!(replaced.matches("nonce=").count(), 1);
        assert!(replaced.contains("nonce=\"b\""));
        assert_eq!(replaced.matches("onload=").count(), 0);
        // A load callback has to be a plain function name.
        for bad in ["alert(1)", "", "a.b", "a();x", "a b", "a\n"] {
            assert_eq!(
                Scripts::new().onload(bad),
                Err(Error::InvalidCallbackName),
                "{bad:?}"
            );
        }
        for good in ["initWidget", "_cb", "a1_B"] {
            assert!(Scripts::new().onload(good).is_ok(), "{good}");
        }
    }

    #[test]
    fn the_script_tag_takes_no_callback_attribute() {
        // A callback names a function Turnstile calls from the widget. On a script tag it would
        // be read as a function with no name, or with the attribute's own name.
        for attribute in CALLBACK_ATTRIBUTES {
            assert_eq!(
                Scripts::new().attr(*attribute, "fn"),
                Err(Error::DisallowedAttribute((*attribute).to_owned())),
                "{attribute}"
            );
            assert_eq!(
                Scripts::new().flag(*attribute),
                Err(Error::DisallowedAttribute((*attribute).to_owned())),
                "a bare {attribute}"
            );
            // On the widget it is taken, and its value has to be a plain function name.
            assert!(
                Widget::new(&site_key()).attr(*attribute, "fn").is_ok(),
                "{attribute}"
            );
            assert_eq!(
                Widget::new(&site_key()).attr(*attribute, "a b"),
                Err(Error::InvalidCallbackName),
                "{attribute}"
            );
            // With no value it names no function.
            assert_eq!(
                Widget::new(&site_key()).flag(*attribute),
                Err(Error::CallbackNeedsName((*attribute).to_owned())),
                "{attribute}"
            );
        }
    }

    #[test]
    fn a_valueless_attribute_renders_without_a_value() {
        assert_eq!(
            Scripts::new().flag("crossorigin").unwrap().render(),
            r#"<script src="https://challenges.cloudflare.com/turnstile/v0/api.js" async defer crossorigin></script>"#
        );
        // A boolean attribute on the widget is written the same way.
        assert_eq!(
            Widget::new(&site_key()).flag("data-x").unwrap().render(),
            r#"<div data-sitekey="1x00000000000000000000AA" class="cf-turnstile" data-x></div>"#
        );
        assert_eq!(
            Widget::new(&site_key()).flag("data-sitekey"),
            Err(Error::ReservedAttribute("data-sitekey".into())),
            "the same rules as an attribute with a value"
        );
        assert_eq!(
            Widget::new(&site_key())
                .flag("data-x")
                .unwrap()
                .attr("data-x", "1"),
            Err(Error::DuplicateAttribute("data-x".into()))
        );
    }

    #[test]
    fn odd_names_are_rejected() {
        for name in [
            "",
            "a=\"b\"",
            "x y",
            "data-x\n",
            "ónload",
            "DATA-X",
            &"a".repeat(65),
        ] {
            assert_eq!(
                Scripts::new().attr(name, "1"),
                Err(Error::InvalidAttributeName(name.to_owned())),
                "{name:?}"
            );
        }
    }
}
