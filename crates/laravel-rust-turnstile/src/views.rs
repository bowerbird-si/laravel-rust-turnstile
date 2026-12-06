//! Template functions: `turnstile_scripts`, `turnstile_widget` and `turnstile_site_key`.
//!
//! PHP: the Blade components `<x-turnstile.scripts />` and `<x-turnstile />`.
//!
//! A template's keyword argument cannot contain `-`, so `_` stands for it: `data_theme="dark"` is
//! the attribute `data-theme`. `attrs={..}` takes names as they are. `true` gives an attribute
//! with no value; `false` and `none` leave it out.

use laravel::view::minijinja::value::{Kwargs, Value};
use laravel::view::minijinja::{Environment, Error, ErrorKind};

use laravel_rust_turnstile_core::html;

use crate::TurnstileConfig;

/// Registers the functions with the application's settings.
///
/// - `turnstile_scripts(attrs={}, **attrs)`: the `<script>` tag that loads the widget script. With
///   no `nonce` attribute it uses the request's Content Security Policy nonce; `nonce=none` leaves
///   it out. `onload="initWidget"` names a function for the script to call once it has loaded.
/// - `turnstile_widget(attrs={}, **attrs)`: the widget's `<div>` with the configured site key.
///   `class` is added after `cf-turnstile`, as PHP merges it.
/// - `turnstile_site_key()`: the configured site key, or nothing when none is set.
///
/// An attribute a builder refuses, such as `onclick` or a second `src`, is a template error. PHP
/// prints it.
pub fn register(env: &mut Environment<'static>, config: &TurnstileConfig) {
    let site_key = config.site_key.clone();
    let for_widget = site_key.clone();

    env.add_function(
        "turnstile_scripts",
        move |attrs: Option<Value>, kwargs: Kwargs| -> Result<Value, Error> {
            let mut scripts = html::Scripts::new();
            let mut nonce_given = false;
            for (name, value) in attributes(attrs, kwargs)? {
                match (name.as_str(), value) {
                    // `nonce=none` leaves the nonce off this tag.
                    ("nonce", value) => {
                        nonce_given = true;
                        if !value.is_none() && !value.is_undefined() {
                            scripts = scripts.nonce(value.to_string());
                        }
                    }
                    // The name is written into JavaScript, so the builder checks that it is a
                    // plain function name.
                    ("onload", value) => {
                        if !value.is_none() && !value.is_undefined() && value != Value::from(false) {
                            scripts = scripts.onload(value.to_string()).map_err(message)?;
                        }
                    }
                    ("class", _) => return Err(refused("class", "the script tag takes no class")),
                    (name, value) => scripts = add(scripts, name.to_owned(), value)?,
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
            let mut widget = html::Widget::new(site_key);
            for (name, value) in attributes(attrs, kwargs)? {
                if name == "class" {
                    widget = widget.class(value.to_string());
                } else {
                    widget = add(widget, name, value)?;
                }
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

/// The attributes a template gave: those of `attrs`, then the keyword arguments.
fn attributes(attrs: Option<Value>, kwargs: Kwargs) -> Result<Vec<(String, Value)>, Error> {
    let mut out = Vec::new();
    if let Some(attrs) = attrs
        && !attrs.is_undefined()
        && !attrs.is_none()
    {
        // A template mapping deserializes as its pairs, in the order the template wrote them.
        let pairs: Vec<(String, Value)> = serde::Deserialize::deserialize(attrs)
            .map_err(|_| invalid("`attrs` has to be a mapping of attribute names to values"))?;
        out.extend(pairs);
    }
    for name in kwargs.args() {
        out.push((name.replace('_', "-"), kwargs.get(name)?));
    }
    kwargs.assert_all_used()?;
    Ok(out)
}

/// Puts one attribute on a builder. `true` gives an attribute with no value; `false` and `none`
/// leave it out.
fn add<B>(builder: B, name: String, value: Value) -> Result<B, Error>
where
    B: Builder,
{
    if value == Value::from(true) {
        builder.flag(name).map_err(message)
    } else if value == Value::from(false) || value.is_none() || value.is_undefined() {
        Ok(builder)
    } else {
        builder.attr(name, value.to_string()).map_err(message)
    }
}

/// What [`html::Scripts`] and [`html::Widget`] both do with an attribute.
trait Builder {
    fn attr(self, name: String, value: String) -> Result<Self, laravel_rust_turnstile_core::Error>
    where
        Self: Sized;

    fn flag(self, name: String) -> Result<Self, laravel_rust_turnstile_core::Error>
    where
        Self: Sized;
}

impl Builder for html::Scripts {
    fn attr(self, name: String, value: String) -> Result<Self, laravel_rust_turnstile_core::Error> {
        html::Scripts::attr(self, name, value)
    }

    fn flag(self, name: String) -> Result<Self, laravel_rust_turnstile_core::Error> {
        html::Scripts::flag(self, name)
    }
}

/// The widget has no attribute without a value, so `true` is its name, as HTML would read it.
impl Builder for html::Widget {
    fn attr(self, name: String, value: String) -> Result<Self, laravel_rust_turnstile_core::Error> {
        html::Widget::attr(self, name, value)
    }

    fn flag(self, name: String) -> Result<Self, laravel_rust_turnstile_core::Error> {
        html::Widget::attr(self, name.clone(), name)
    }
}

fn invalid(message: &str) -> Error {
    Error::new(ErrorKind::InvalidOperation, message.to_owned())
}

fn refused(name: &str, why: &str) -> Error {
    invalid(&format!("`{name}`: {why}"))
}

fn message(error: laravel_rust_turnstile_core::Error) -> Error {
    Error::new(ErrorKind::InvalidOperation, error.to_string())
}
