# The load callback is Cloudflare's own parameter

Date: 2026-12-06

## Context

PHP prints an `onload` attribute on the script tag. The first version of the port did the same,
with a validated name. The attribute is an inline event handler: a bare function name as its value
calls nothing, and a Content Security Policy that forbids inline handlers blocks it.

## Decision

`Scripts::onload(name)` puts the name into the script's address, as Cloudflare's own `onload`
parameter: `api.js?onload=name`. The tag carries no handler.

## Consequences

- The callback is called. On 6 December 2026, in a headless browser against Cloudflare's script, a
  page with the parameter and no `render=explicit` had its function called in one run each with the
  function defined before the tag, after it, and with no widget on the page.
- Cloudflare documents the parameter with explicit rendering only, and under `async` a function
  defined later is a race. The guide says to define the function before the tag.
- PHP's attribute is a difference, listed in the README.
