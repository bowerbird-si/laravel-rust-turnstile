# The widget

Three template functions render Cloudflare's script tag and the widget, in place of PHP's Blade components.

They are registered in the framework's MiniJinja engine, for `.html` views, by `TurnstileServiceProvider`.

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

### Load callback

To run a function once the script has loaded, name it. The name has to be a plain function name,
as for the widget's callback attributes below:

```html
{{ turnstile_scripts(onload="initWidget") }}
```

## The widget

Put it inside the form:

```html
{{ turnstile_widget() }}
```

It renders the widget with the configured site key:

```html
<div data-sitekey="…" class="cf-turnstile"></div>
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

More of them, in one call:

```html
{{ turnstile_widget(data_action="login", data_cdata="…", data_callback="onSolved", data_expired_callback="onExpired", data_error_callback="onError", id="my_widget", aria_label="Human check") }}
```

- `class` is added after `cf-turnstile`.
- A name a keyword cannot spell goes in a mapping: `{{ turnstile_widget(attrs={"data-x": "value"}) }}`.
  Names in `attrs` are used as they are, so `_` stays `_` there.
- `true` gives an attribute with no value; `false` and `none` leave it out.
- Every value is escaped.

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
- the same attribute twice;
- a name with uppercase letters or anything other than lowercase ASCII letters, digits, `-` and `_`.

PHP prints every attribute it is given. The README's
[differences from PHP](https://github.com/bowerbird-si/laravel-rust-turnstile#differences-from-php) list
what changed.

## Other markup

The markup cannot be published and edited as PHP's Blade views can. An application that wants other markup
writes its own `<script>` and `<div class="cf-turnstile">` in its template, with `{{ turnstile_site_key() }}`
for the key. The token still arrives in `cf-turnstile-response`, and the rule checks it the same way.

## Livewire

There is no Livewire support. PHP's `<x-turnstile wire:model="…" />` and the inline `<script>` that goes with
it have no equivalent here.
