//! Template functions: `turnstile_scripts`, `turnstile_widget` and `turnstile_site_key`.
//!
//! PHP: the Blade components `<x-turnstile.scripts />` and `<x-turnstile />`.
//!
//! A template's keyword argument cannot contain `-`, so `_` stands for it: `data_theme="dark"` is
//! the attribute `data-theme`. `attrs={..}` takes names as they are. `true` gives an attribute
//! with no value; `false`, `none` and undefined leave it out.

use std::fmt;

use laravel::view::minijinja::value::{Kwargs, Value, ValueKind};
use laravel::view::minijinja::{Environment, Error, ErrorKind};

use laravel_rust_turnstile_core::{Error as MarkupError, SiteKey, html};

/// Registers the functions with the application's site key.
///
/// - `turnstile_scripts(attrs={..}, **attrs)`: the `<script>` tag that loads the widget script.
///   With no `nonce` attribute it uses the request's Content Security Policy nonce; giving
///   `nonce` at all, even as `none`, keeps that nonce off the tag. `onload="initWidget"` names a
///   function for the script to call once it has loaded.
/// - `turnstile_widget(attrs={..}, **attrs)`: the widget's `<div>` with the configured site key.
///   `class` is added after `cf-turnstile`, as PHP merges it.
/// - `turnstile_site_key()`: the configured site key, or nothing when none is set.
///
/// The signatures `f(attrs={..}, **attrs)` mean: attributes are keyword arguments, as in
/// `data_theme="dark"`, or one mapping, as in `attrs={"data-theme": "dark"}`, whose names are
/// taken as they are written. `true` gives an attribute with no value; `false`, `none` and
/// undefined leave it out. `nonce`, `onload`, `class` and the callback attributes take a value or
/// a name, so `true` is an error on them.
///
/// An attribute given twice is a template error, and so is one a builder refuses, such as
/// `onclick` or a second `src`. PHP prints those.
pub fn register(env: &mut Environment<'static>, site_key: Option<&SiteKey>) {
    let site_key = site_key.cloned();
    let for_widget = site_key.clone();

    env.add_function(
        "turnstile_scripts",
        move |attrs: Option<Value>, kwargs: Kwargs| -> Result<Value, Error> {
            let mut scripts = html::Scripts::new();
            let mut nonce_given = false;
            for (name, value) in attributes(attrs, &kwargs)? {
                match name.as_str() {
                    // Giving `nonce` at all, even as `none`, keeps the request's nonce off.
                    "nonce" => {
                        nonce_given = true;
                        if let Some(nonce) = text(&name, value)? {
                            scripts = scripts.nonce(nonce);
                        }
                    }
                    // The name is written into the script's address, which Cloudflare reads as
                    // JavaScript, so the builder checks that it is a plain function name.
                    "onload" => {
                        if let Some(callback) = text(&name, value)? {
                            scripts = scripts.onload(callback).map_err(message)?;
                        }
                    }
                    "class" => return Err(refused("class", "the script tag takes no class")),
                    name => scripts = add(scripts, name.to_owned(), value)?,
                }
            }
            // Read when the template renders, so a per-request nonce is the right one.
            if !nonce_given && let Some(nonce) = laravel::view::csp_nonce() {
                scripts = scripts.nonce(nonce);
            }
            Ok(Value::from_safe_string(scripts.render()))
        },
    );

    env.add_function(
        "turnstile_widget",
        move |attrs: Option<Value>, kwargs: Kwargs| -> Result<Value, Error> {
            let Some(site_key) = for_widget.as_ref() else {
                return Err(invalid(
                    "turnstile_widget needs a site key: set TURNSTILE_SITE_KEY",
                ));
            };
            let mut has_language = false;
            let mut widget = html::Widget::new(site_key);
            for (name, value) in attributes(attrs, &kwargs)? {
                has_language |= name.eq_ignore_ascii_case("data-language");
                if name == "class" {
                    if let Some(classes) = text(&name, value)? {
                        widget = widget.class(classes);
                    }
                } else {
                    widget = add(widget, name, value)?;
                }
            }
            if !has_language && let Some(language) = crate::widget_language() {
                widget = widget.attr("data-language", language).map_err(message)?;
            }
            Ok(Value::from_safe_string(widget.render()))
        },
    );

    env.add_function("turnstile_site_key", move || {
        site_key
            .as_ref()
            .map(|key| Value::from(key.as_str()))
            .unwrap_or(Value::UNDEFINED)
    });
}

/// The attributes a template gave, each once.
///
/// `attrs` is the positional argument, or the keyword `attrs={..}`: a mapping whose names are
/// taken as they are written. Then come the other keyword arguments, where `_` stands for `-`.
fn attributes(attrs: Option<Value>, kwargs: &Kwargs) -> Result<Vec<(String, Value)>, Error> {
    let mut out = Vec::new();
    let keyword: Option<Value> = kwargs.get("attrs")?;
    // Given in both ways is an error, whatever the positional argument holds. A keyword set to
    // `none` never arrives: the template engine drops it before the call.
    if attrs.is_some() && keyword.is_some() {
        return Err(invalid(
            "`attrs` is given twice: as the argument and as `attrs={..}`",
        ));
    }
    let positional = mapping(attrs)?;
    let keyword = mapping(keyword)?;
    if let Some(pairs) = positional.or(keyword) {
        out.extend(pairs);
    }
    for name in kwargs.args() {
        if name == "attrs" {
            continue;
        }
        out.push((name.replace('_', "-"), kwargs.get(name)?));
    }
    kwargs.assert_all_used()?;
    for (index, (name, _)) in out.iter().enumerate() {
        if out[..index].iter().any(|(seen, _)| seen == name) {
            // The rule the builders have, with the names as this template wrote them.
            return Err(message(MarkupError::DuplicateAttribute(name.clone())));
        }
    }
    Ok(out)
}

/// The pairs of an `attrs` argument. `None` when it was not given.
fn mapping(attrs: Option<Value>) -> Result<Option<Vec<(String, Value)>>, Error> {
    match attrs {
        None => Ok(None),
        Some(attrs) if attrs.is_undefined() || attrs.is_none() => Ok(None),
        Some(attrs) => serde::Deserialize::deserialize(attrs)
            .map(|Pairs(pairs)| Some(pairs))
            .map_err(|_| invalid("`attrs` has to be a mapping of attribute names to values")),
    }
}

/// A template mapping, read as its pairs in the order the template wrote them.
struct Pairs(Vec<(String, Value)>);

impl<'de> serde::Deserialize<'de> for Pairs {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        struct InOrder;

        impl<'de> serde::de::Visitor<'de> for InOrder {
            type Value = Pairs;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("a mapping of attribute names to values")
            }

            fn visit_map<A: serde::de::MapAccess<'de>>(self, mut map: A) -> Result<Pairs, A::Error> {
                let mut pairs = Vec::new();
                while let Some(pair) = map.next_entry()? {
                    pairs.push(pair);
                }
                Ok(Pairs(pairs))
            }
        }

        deserializer.deserialize_map(InOrder)
    }
}

/// Whether the value is the boolean `boolean`. It has to be the boolean itself: in a template a
/// number compares equal to a boolean, and `0` and `1` are values.
fn is_bool(value: &Value, boolean: bool) -> bool {
    value.kind() == ValueKind::Bool && value.is_true() == boolean
}

/// Whether `false`, `none` or undefined: the values that leave an attribute out.
fn left_out(value: &Value) -> bool {
    value.is_none() || value.is_undefined() || is_bool(value, false)
}

/// The value of an attribute that cannot go without one, such as `nonce`. `None` leaves it out.
fn text(name: &str, value: Value) -> Result<Option<String>, Error> {
    if left_out(&value) {
        Ok(None)
    } else if is_bool(&value, true) {
        Err(refused(name, "it takes a value or a name, not `true`"))
    } else {
        Ok(Some(value.to_string()))
    }
}

/// Puts one attribute on a builder. `true` gives an attribute with no value; `false`, `none` and
/// undefined leave it out. Any other value, a number included, is printed.
fn add<B>(builder: B, name: String, value: Value) -> Result<B, Error>
where
    B: Builder,
{
    if is_bool(&value, true) {
        builder.flag(name).map_err(message)
    } else if left_out(&value) {
        Ok(builder)
    } else {
        builder.attr(name, value.to_string()).map_err(message)
    }
}

/// What [`html::Scripts`] and [`html::Widget`] both do with an attribute.
trait Builder {
    fn attr(self, name: String, value: String) -> Result<Self, MarkupError>
    where
        Self: Sized;

    fn flag(self, name: String) -> Result<Self, MarkupError>
    where
        Self: Sized;
}

impl Builder for html::Scripts {
    fn attr(self, name: String, value: String) -> Result<Self, MarkupError> {
        html::Scripts::attr(self, name, value)
    }

    fn flag(self, name: String) -> Result<Self, MarkupError> {
        html::Scripts::flag(self, name)
    }
}

impl Builder for html::Widget {
    fn attr(self, name: String, value: String) -> Result<Self, MarkupError> {
        html::Widget::attr(self, name, value)
    }

    fn flag(self, name: String) -> Result<Self, MarkupError> {
        html::Widget::flag(self, name)
    }
}

fn invalid(message: &str) -> Error {
    Error::new(ErrorKind::InvalidOperation, message.to_owned())
}

fn refused(name: &str, why: &str) -> Error {
    invalid(&format!("`{name}`: {why}"))
}

fn message(error: MarkupError) -> Error {
    Error::new(ErrorKind::InvalidOperation, error.to_string())
}
