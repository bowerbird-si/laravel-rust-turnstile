# Security

What the package guarantees about a Turnstile token, what it never does with the secret key, and what it leaves to the application.

## What a pass means

A form passes the `Turnstile` rule only when the `siteverify` endpoint, Cloudflare's by default, answered `200` with a well-formed reply that says `success: true`, and every claim the rule expects matches that reply. With the default endpoint and no test fake installed, nothing else passes:

- Cloudflare cannot be reached, or the reply cannot be read. The form fails with "An internal error happened while validating the response." An outage never opens a form. A verdict read after the total time is not accepted either.
- The token is missing, blank, or not 1 to 2048 bytes of printable ASCII. It fails locally, and nothing is sent.
- The reply has a repeated key, at any depth, or a `success` that is not a boolean. It is not read.
- The token passed, but for another `action`, `hostname` or `cdata`. The form fails with "An unexpected error occurred."

[How it works](how-it-works.md) lists what counts as a verdict.

## The secret key

- The secret key has no `Display`, and `Debug` output leaves it out. It is zeroed when dropped.
- It never reaches a log line, an error message or markup. A secret that is set but is not a usable key stops the application at boot, with an error that names `TURNSTILE_SECRET_KEY` and never the key.
- A log line says why an attempt failed, and a rejection's kind with the codes Cloudflare documents. It never holds a byte of a reply, a token, a `cdata`, or the action a rule expected.
- The request goes to the `turnstile.endpoint` setting: Cloudflare's `https` address by default. An application may set another `https` address, or an `http` address on loopback for a local test server. Any other endpoint stops the application at boot. The secret key goes to whatever endpoint is configured, so leave it at Cloudflare's unless you verify elsewhere on purpose.
- The request goes on an HTTP client of the package's own. No hook, setting or fake of the application's client is on its path, and a redirect is never followed.

## What the application does

- **Rate limiting.** Turnstile is one gate in front of a form. It does not stop a flood of submissions that each carry a valid token.
- **One-time operations.** Cloudflare states that validations sent close together may both pass before word of the first has spread. Guard anything that must happen once, such as spending a balance, with your own idempotency.
- **The token field and old input.** The provider keeps `cf-turnstile-response` out of the old input a failed form flashes back. A form that reads the token from another field registers that path itself ([Validation](validation.md#old-input)).
- **`action` and `cdata` are public.** The page puts them into the widget, so the visitor can read them. Derive on the server what you expect, and put no credential into the widget: a `cdata` that carries a session id in clear hands that id to the visitor.
- **The Content Security Policy.** With no `nonce` argument, the script tag takes the request's nonce. A load callback goes into the script's address, so no inline event handler is written.
- **Test keys and the fake.** Cloudflare's test keys and the package's test fake answer tokens without proving anything about a visitor. The application refuses to start in production with a test key, and the fake installs only with `APP_ENV=testing`.
- **The rule is implicit.** A missing or blank token fails it, whether or not `required` is given. Put `required` first only to give a missing token its own message.
- **The visitor's address** is off by default. `TURNSTILE_SEND_REMOTE_IP=true` sends it. A rule's `send_remote_ip(true)` does the same for that rule whatever the setting says, and a `SiteverifyRequest` built by hand carries any address given to `with_remote_ip`. What the rule and the client read is the framework's `request.ip()`, after the trusted proxies, and never a raw header.

## Reporting a vulnerability

Report privately, as the [security policy](../SECURITY.md) says.
