//! Register the Turnstile widget and script tag with Oxblade.

use std::{fmt, sync::Arc};

use oxblade::{
    attributes::AttributeValue,
    engine::EnvironmentBuilder,
    error::{Error, ErrorKind, Result},
    extend::{ComponentContext, Output},
    loader::Loader,
    value::Value,
};

use crate::{SiteKey, html};

/// Registers the PHP equivalents `<x-turnstile />` and `<x-turnstile.scripts />`, the
/// `@turnstileScripts` directive, and `turnstile_widget`, `turnstile_scripts` and
/// `turnstile_site_key` helpers.
///
/// The markup helpers and directive accept one optional attribute map with literal HTML
/// attribute names. The site key helper returns text, or null when no key is configured.
/// The script tag validates CSP Level 3 nonce syntax and uses the current request's CSP nonce
/// unless an explicit `nonce` is supplied. Component attributes follow Oxblade's escaping rules
/// (including `double_encode(false)` on interpolated `{{ ... }}` expressions).
///
/// # Errors
///
/// Returns an error if the directive name is reserved as a block directive's closer.
///
/// ```
/// use laravel_rust_turnstile::{SiteKey, blade};
/// use oxblade::{engine::Environment, loader::MemoryLoader};
///
/// let key = SiteKey::new("1x00000000000000000000AA")?;
/// let env = blade::register(Environment::builder(MemoryLoader::new()), Some(&key))?.build();
/// let html = env.render_str(r#"<x-turnstile data-theme="dark" />"#, Default::default())?;
/// assert!(html.contains(r#"class="cf-turnstile" data-theme="dark""#));
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
pub fn register<L: Loader>(
    builder: EnvironmentBuilder<L>,
    site_key: Option<&SiteKey>,
) -> Result<EnvironmentBuilder<L>> {
    let site_key = site_key.cloned();
    let widget_key = site_key.clone();
    let helper_key = site_key.clone();
    builder
        .helper(
            "turnstile_widget",
            Arc::new(move |args| widget(widget_key.as_ref(), helper_attributes(args)?).map(Value::html)),
        )
        .helper(
            "turnstile_scripts",
            Arc::new(|args| scripts(helper_attributes(args)?).map(Value::html)),
        )
        .helper(
            "turnstile_site_key",
            Arc::new(move |args| {
                if !args.is_empty() {
                    return Err(render_error("turnstile_site_key takes no arguments"));
                }
                Ok(helper_key
                    .as_ref()
                    .map_or(Value::Null, |key| Value::string(key.as_str().to_owned())))
            }),
        )
        .component_service(WidgetKey(site_key))
        .component(Widget::OXBLADE_COMPONENT)
        .component(Scripts::OXBLADE_COMPONENT)
        .directive_fn("turnstileScripts", |args, out, _| {
            out.raw(&scripts(helper_attributes(args.values())?)?)
        })
}

#[derive(Clone)]
struct WidgetKey(Option<SiteKey>);

#[derive(serde::Deserialize, oxblade::Shape)]
struct Widget {}

#[oxblade::component("turnstile")]
impl Widget {
    fn render(&self, cx: &ComponentContext<'_, '_>, out: &mut Output) -> Result<()> {
        let key = cx.service::<WidgetKey>()?;
        out.raw(&widget(key.0.as_ref(), component_attributes(cx))?)
    }
}

#[derive(serde::Deserialize, oxblade::Shape)]
struct Scripts {}

#[oxblade::component("turnstile.scripts")]
impl Scripts {
    fn render(&self, cx: &ComponentContext<'_, '_>, out: &mut Output) -> Result<()> {
        out.raw(&scripts(component_attributes(cx))?)
    }
}

enum Attribute {
    Omit,
    Flag,
    Text(String),
}

impl Attribute {
    fn text(self, name: &str) -> Result<Option<String>> {
        match self {
            Self::Omit => Ok(None),
            Self::Flag => Err(render_error(format!("attribute {name:?} requires a value"))),
            Self::Text(value) => Ok(Some(value)),
        }
    }
}

fn widget(
    key: Option<&SiteKey>,
    attrs: impl IntoIterator<Item = Result<(String, Attribute)>>,
) -> Result<String> {
    let key = key.ok_or_else(|| render_error("turnstile_widget needs a site key: set TURNSTILE_SITE_KEY"))?;
    let mut has_language = false;
    let mut widget = html::Widget::new(key);
    for pair in attrs {
        let (name, value) = pair?;
        has_language |= name.eq_ignore_ascii_case("data-language");
        if name == "class" {
            if let Some(value) = value.text(&name)? {
                widget = widget.class(value);
            }
        } else {
            widget = match value {
                Attribute::Omit => widget,
                Attribute::Flag => widget.flag(name).map_err(render_error)?,
                Attribute::Text(value) => widget.attr(name, value).map_err(render_error)?,
            };
        }
    }
    if !has_language && let Some(language) = crate::widget_language() {
        widget = widget.attr("data-language", language).map_err(render_error)?;
    }
    Ok(widget.render())
}

fn scripts(attrs: impl IntoIterator<Item = Result<(String, Attribute)>>) -> Result<String> {
    let mut scripts = html::Scripts::new();
    let mut nonce_given = false;
    for pair in attrs {
        let (name, value) = pair?;
        match name.as_str() {
            "nonce" => {
                nonce_given = true;
                if let Some(value) = value.text(&name)? {
                    validate_csp_nonce(&value)?;
                    scripts = scripts.nonce(value);
                }
            }
            "onload" => {
                if let Some(value) = value.text(&name)? {
                    scripts = scripts.onload(value).map_err(render_error)?;
                }
            }
            _ => {
                scripts = match value {
                    Attribute::Omit => scripts,
                    Attribute::Flag => scripts.flag(name).map_err(render_error)?,
                    Attribute::Text(value) => scripts.attr(name, value).map_err(render_error)?,
                };
            }
        }
    }
    if !nonce_given
        && laravel::context::Context::current().is_some()
        && let Some(nonce) = laravel::view::csp_nonce()
    {
        validate_csp_nonce(&nonce)?;
        scripts = scripts.nonce(nonce);
    }
    Ok(scripts.render())
}

fn helper_attributes<'a>(
    args: &[Value<'a>],
) -> Result<impl Iterator<Item = Result<(String, Attribute)>> + use<'a>> {
    let entries = match args {
        [] => Vec::new(),
        [value] if value.is_null() => Vec::new(),
        [value] => value.entries(256)?,
        _ => return Err(render_error("expected at most one Turnstile attribute map")),
    };
    Ok(entries.into_iter().map(|(name, value)| {
        let name = name
            .as_str()
            .ok_or_else(|| render_error("Turnstile attribute names must be strings"))?;
        let attribute = match value.scalar() {
            Value::Null | Value::Bool(false) => Attribute::Omit,
            Value::Bool(true) => Attribute::Flag,
            Value::Str(text) => Attribute::Text(text.into_owned()),
            Value::Html(text) => Attribute::Text(unescape_html_entities(&text)),
            Value::Int(number) => Attribute::Text(number.to_string()),
            Value::Float(number) => Attribute::Text(number.to_string()),
            _ => return Err(scalar_required(name)),
        };
        Ok((name.to_owned(), attribute))
    }))
}

fn component_attributes<'a>(
    cx: &'a ComponentContext<'_, '_>,
) -> impl Iterator<Item = Result<(String, Attribute)>> + 'a {
    cx.attributes()
        .all()
        .iter()
        .map(|(name, value)| Ok((name.clone(), component_attribute(name, value)?)))
}

fn component_attribute(name: &str, value: &AttributeValue) -> Result<Attribute> {
    Ok(match value {
        AttributeValue::Null | AttributeValue::Bool(false) => Attribute::Omit,
        AttributeValue::Bool(true) => Attribute::Flag,
        AttributeValue::Text(text) => {
            // Oxblade stores pre-escaped text and preserved HTML in AttributeValue::Text.
            // Decode one layer of Oxblade's five HTML entities in a single left-to-right pass
            // so the core validates and escapes the logical value identically to the helpers.
            Attribute::Text(unescape_html_entities(text))
        }
        AttributeValue::Html(text) => Attribute::Text(unescape_html_entities(text)),
        AttributeValue::Stringable(text) | AttributeValue::Escapable { text, .. } => {
            Attribute::Text(text.clone())
        }
        AttributeValue::Integer(number) => Attribute::Text(number.to_string()),
        AttributeValue::Float(number) => Attribute::Text(number.to_string()),
        AttributeValue::Prepended(value) => return component_attribute(name, value),
        _ => return Err(scalar_required(name)),
    })
}

fn scalar_required(name: &str) -> Error {
    render_error(format!("attribute {name:?} must be a scalar"))
}

fn render_error(error: impl fmt::Display) -> Error {
    Error::new(ErrorKind::Render, error.to_string(), None)
}

/// Validates a CSP Level 3 `nonce-source` `base64-value` (`1*(ALPHA/DIGIT/"+"/"/"/"-"/"_")*2("=")`).
fn validate_csp_nonce(nonce: &str) -> Result<()> {
    let trimmed = nonce.trim_end_matches('=');
    let padding = nonce.len() - trimmed.len();
    let valid = !trimmed.is_empty()
        && padding <= 2
        && trimmed
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'+' | b'/' | b'-' | b'_'));
    if !valid {
        return Err(render_error(
            "CSP nonce must be a non-empty base64/base64url token (A-Z, a-z, 0-9, +, /, -, _, optional = or ==)",
        ));
    }
    Ok(())
}

/// Reverses one layer of Oxblade's HTML escaping (`&`, `<`, `>`, `"`, `'`) in a single pass.
fn unescape_html_entities(input: &str) -> String {
    if !input.contains('&') {
        return input.to_owned();
    }
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(index) = rest.find('&') {
        out.push_str(&rest[..index]);
        let tail = &rest[index..];
        let matched = [
            ("&quot;", '"'),
            ("&#039;", '\''),
            ("&#39;", '\''),
            ("&lt;", '<'),
            ("&gt;", '>'),
            ("&amp;", '&'),
        ]
        .into_iter()
        .find(|(entity, _)| tail.starts_with(entity));
        if let Some((entity, ch)) = matched {
            out.push(ch);
            rest = &tail[entity.len()..];
        } else {
            out.push('&');
            rest = &tail[1..];
        }
    }
    out.push_str(rest);
    out
}
