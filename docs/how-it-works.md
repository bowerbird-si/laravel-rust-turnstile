# How it works

This page describes what the package sends to Cloudflare, when it tries again, and which replies count as a verdict.

## The request

A verification is one form POST to Cloudflare's `siteverify` endpoint, with `Accept: application/json`.
The form has:

- `secret`: the configured secret key;
- `response`: the token;
- `remoteip`: the visitor's address, when `TURNSTILE_SEND_REMOTE_IP` or the rule asks for it;
- `idempotency_key`: when one is set, as below.

Nothing is sent when the token is not 1 to 2048 bytes of printable ASCII, or when no secret is configured.
The token fails in each case.

The request uses an HTTP client of its own, so the application's own client settings and hooks do not
apply to it. Redirects are not followed: a redirect is a failure.

## Attempts and deadlines

- Each attempt has `TURNSTILE_CONNECT_TIMEOUT` to connect and `TURNSTILE_TIMEOUT` in all.
- The whole verification, attempts and waits included, ends within `TURNSTILE_TOTAL_TIMEOUT`. An attempt
  that starts near the end gets only the time left.
- Another attempt is made only after a transport failure (no connection, a TLS error, a timeout) or HTTP
  408, 429 or a 5xx, and only when its wait fits in the time left. A permanent 4xx is not retried.
- The wait is `retry_delay`, 100 milliseconds by default. A `Retry-After` header with a number of seconds
  is honoured instead, when it fits in the time left.
- `TURNSTILE_ATTEMPTS` sets the number of attempts, 3 by default.

When more than one attempt is allowed, the verification gets one `idempotency_key` (a UUID), and its
retries send the same one. Cloudflare can then tell a repeated request from a reused token. A
`SiteverifyRequest` built with `with_idempotency_key` keeps its own key.

## What counts as a verdict

A reply is read only when it is:

- HTTP 200;
- at most 64 KiB;
- one JSON object, with nothing after it and no key twice;
- with `success` present and a boolean;
- with `error-codes`, when present, an array of strings;
- not `success: true` next to a non-empty `error-codes`.

A key the package does not know is ignored, so a field Cloudflare adds later does not break verification.

## Fail closed

Anything else is a failure with the `internal-error` code: a timeout, a refused connection, a redirect,
another status, a body that is too large or is not such an object. A reply that cannot be read is never a
pass.

In validation, a failure always rejects. A failure with no error code rejects with "An unexpected error
occurred.", and so does a pass whose `hostname`, `action` or `cdata` does not match what the rule expects.

`TurnstileClient::siteverify` never returns an error, so `?` cannot turn an outage into a pass.

## Security

What the package does:

- The secret key is not shown in `Debug` output and has no `Display`. It never appears in the package's
  log output or in markup.
- The package logs why an attempt failed, and never a byte of the reply. It logs no token and no `cdata`.
- The `cf-turnstile-response` field is not flashed back with old input when a form fails.
- The endpoint must be `https`, or `http` on a loopback address for a local test server.
- In production the application does not start without both keys, or with one of Cloudflare's test
  keys, which pass every token.
- The rule is implicit, so leaving out `required` does not let a form through without a token.
- The visitor's address comes from the framework's `request.ip()`, after the trusted proxies, and is
  never read from a raw header.
- In the template functions, a fixed set of attributes is allowed, every value is escaped, and callback
  names must be plain function names ([The widget](the-widget.md)).

Turnstile is one gate in front of a form. It does not replace rate limiting.

The threat model is in the repository, in
[`design/threat-model.md`](https://github.com/bowerbird-si/laravel-rust-turnstile/blob/main/design/threat-model.md).
Report a vulnerability privately, as the repository's security policy says.
