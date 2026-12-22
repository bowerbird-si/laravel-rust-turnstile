# The widget

Render Cloudflare's Turnstile script and widget with MiniJinja helpers or with the optional Oxblade integration.

`TurnstileServiceProvider` registers the MiniJinja helpers by default for `.html` views. For Blade, see
[Blade with Oxblade](#blade-with-oxblade).

## The script tag

Put it in the page's `<head>`:

```html
{{ turnstile_scripts() }}
```

It renders:

```html
<script src="https://challenges.cloudflare.com/turnstile/v0/api.js" async defer></script>
```

PHP: `<x-turnstile.scripts />`.

### Content Security Policy nonce

With no `nonce` argument, the tag gets the request's nonce, the one set with `laravel::view::use_csp_nonce`.
It is read when the template renders, so each request gets its own. To give one yourself, or to leave it
out:

```html
{{ turnstile_scripts(nonce="r4nd0m") }}
{{ turnstile_scripts(nonce=none) }}
```

Giving `nonce` at all, even as `none`, keeps the request's nonce off the tag.

### Load callback

To run a function once the script has loaded, name it:

```html
{{ turnstile_scripts(onload="initWidget") }}
```

It renders:

```html
<script src="https://challenges.cloudflare.com/turnstile/v0/api.js?onload=initWidget" async defer></script>
```

The name goes into the script's address, as Cloudflare's own load-callback parameter. Nothing is put on the
tag itself, so a Content Security Policy that forbids inline event handlers does not block it. The address
is read as JavaScript, so the name has to be a plain function name, matching `^[A-Za-z_][A-Za-z0-9_]*$`;
anything else is a template error. Define the function in a script that comes before the tag: the tag is
`async`, so it runs as soon as it has loaded.

## The widget

Put it inside the form, with the action the rule expects:

```html
{{ turnstile_widget(data_action="contact") }}
```

It renders the widget with the configured site key and the attribute:

```html
<div data-sitekey="…" class="cf-turnstile" data-action="contact"></div>
```

It is a template error when no site key is configured (`TURNSTILE_SITE_KEY`). PHP: `<x-turnstile />`.

### Attributes

Attributes are keyword arguments, with `_` where the HTML name has `-`:

```html
{{ turnstile_widget(class="extra-class", data_theme="dark", data_tabindex="1") }}
```

renders

```html
<div data-sitekey="…" class="cf-turnstile extra-class" data-theme="dark" data-tabindex="1"></div>
```

A name a keyword cannot spell goes in a mapping, `attrs={..}`, whose names are used exactly as they are
written:

```html
{{ turnstile_widget(attrs={"data-theme": "dark", "aria-label": "Human check"}, data_size="compact") }}
```

renders

```html
<div data-sitekey="…" class="cf-turnstile" data-theme="dark" aria-label="Human check" data-size="compact"></div>
```

The mapping can also be the one positional argument: `{{ turnstile_widget({"data-theme": "dark"}) }}`. It is
a template error to give it in both ways, to give something that is not a mapping, or to give one attribute
twice, as in `attrs={"data-theme": "a"}, data_theme="b"`. A keyword argument set to `none`, as in
`attrs=none`, is dropped by the template engine before the function is called, so it counts as not given.

One rule for the values, on both tags:

- `true` gives an attribute with no value: `{{ turnstile_scripts(crossorigin=true) }}` renders `crossorigin`
  on its own.
- `false`, `none` and undefined leave the attribute out.
- `nonce`, `onload`, `class` and the callback attributes take a value or a name, so `true` is a template
  error on them.
- Every value is escaped.

More attributes, in one call:

```html
{{ turnstile_widget(data_action="login", data_cdata="…", data_callback="onSolved", data_expired_callback="onExpired", data_error_callback="onError", id="my_widget", aria_label="Human check") }}
```

`class` is added after `cf-turnstile`.

The `data-*` attributes are Cloudflare's widget settings: `data-theme`, `data-action`, `data-cdata`,
`data-size`, `data-language` and the others in
[Cloudflare's widget configuration](https://developers.cloudflare.com/turnstile/get-started/client-side-rendering/widget-configurations/).
`data-action` and `data-cdata` come back in Cloudflare's reply, where the rule can check them
([Validation](validation.md#expectations)).

### The site key on its own

```html
{{ turnstile_site_key() }}
```

prints the configured site key, for a page that renders the widget itself with JavaScript. It prints
nothing when none is set.

## Which attributes are allowed

| Element | Allowed |
| --- | --- |
| Script tag | `nonce`, `onload` (a plain function name), `id`, `crossorigin`, `integrity`, `referrerpolicy`, `data-*` |
| Widget | `id`, `class`, `dir`, `lang`, `title`, `role`, `tabindex`, `aria-*`, `data-*`, and the callback attributes below |

The callback attributes are `data-callback`, `data-expired-callback`, `data-error-callback`,
`data-timeout-callback`, `data-before-interactive-callback`, `data-after-interactive-callback` and
`data-unsupported-callback`. Their values must be plain function names, matching
`^[A-Za-z_][A-Za-z0-9_]*$`, such as `onSolved`. They belong to the widget; the script tag refuses them.

Anything else is a template error:

- event handlers such as `onclick`, and `style`;
- `src`, `async` or `defer` on the script tag, which the package sets itself;
- an `onload` on the script tag whose value is not a plain function name;
- `class` on the script tag;
- `data-sitekey` on the widget, which would replace the configured one;
- a callback attribute with no value, as it would name no function;
- the same attribute twice;
- a name with uppercase letters or anything other than lowercase ASCII letters, digits, `-` and `_`.

## Other markup

For custom markup, write your own `<script>` and `<div class="cf-turnstile">` in the view. Use
`{{ turnstile_site_key() }}` for the public key. The token still arrives in `cf-turnstile-response`, and the rule checks it the same way.

## Blade with Oxblade

Enable `oxblade` for Blade views. If your application uses both engines, omit
`default-features = false` to keep the MiniJinja helpers.

```toml
[dependencies]
laravel-rust = "0.5"
laravel-rust-turnstile = { version = "0.5", default-features = false, features = ["oxblade"] }
oxblade-laravel = "0.8"
```

Register both providers.

```rust
use laravel::Application;
use laravel_rust_turnstile::TurnstileServiceProvider;
use oxblade_laravel::{BladeEngine, BladeServiceProvider};

let _builder = Application::configure().with_providers(|providers| {
    providers.add(TurnstileServiceProvider::new());
    providers.add(BladeServiceProvider::new(|_| BladeEngine::new()));
});
```

In a `.blade.html` view, place `<x-turnstile.scripts />` in the head and
`<x-turnstile data-theme="dark" data-size="compact" data-action="contact" />` inside the form.
Use `@turnstileScripts` in the head if you prefer a directive.

The Blade helpers accept an optional attribute map. Use HTML names as written, with hyphens.
`true` emits a valueless attribute, and `false` and `None` omit it. The same rules apply to
bound component attributes.

```blade
{{ turnstile_scripts({'onload': 'initWidget', 'crossorigin': true}) }}
{{ turnstile_widget({'data-action': 'contact'}) }}
{{ turnstile_site_key() }}
```

Each script entry point uses the active request's CSP nonce. Give a `nonce` to override it,
or pass `None` to omit the nonce from the rendered tag.

```blade
<x-turnstile.scripts nonce="explicit" />
{{ turnstile_scripts({'nonce': None}) }}
```

A standalone Oxblade engine can register the same extensions with
[`laravel_rust_turnstile::blade::register`](../crates/laravel-rust-turnstile/src/blade.rs).
