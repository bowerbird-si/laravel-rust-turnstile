# Turnstile threat model

## Trust boundaries

Browsers and HTTP clients submit arbitrary `cf-turnstile-response` values, forge tokens, replay spent
tokens, omit fields, send non-string payloads, spoof `X-Forwarded-For` headers, and submit oversized
bodies. The Cloudflare Turnstile secret key (`TURNSTILE_SECRET_KEY`) and verification policy are
server-side assets. The Cloudflare `siteverify` endpoint is an external network dependency subject to
timeouts, transient 5xx/429 failures, network errors, redirects, or malformed responses.

The client-side Turnstile widget is a browser gate only; security rests on server-side token
verification paired with application rate limiting.

## Controls

- **Fail-closed verification.** Any transport failure, timeout, HTTP redirect, non-200 status,
  response body exceeding 64 KiB, invalid UTF-8, malformed JSON, trailing JSON data, duplicate JSON
  keys (including duplicate `success`), non-boolean `success`, or non-array `error-codes` fails
  closed with `internal-error`. In validation, `success: false` with empty `error-codes` always
  rejects with the `unexpected` error message rather than passing.
- **Bounded HTTP and safe retries.** Outgoing `siteverify` calls use a dedicated client with
  redirects disabled (`Policy::none()`), explicit `connect_timeout`, per-attempt deadline covering
  both headers and full body streaming, an outer monotonic `total_timeout` covering all attempts and
  backoffs, and a hard 64 KiB cap on accumulated decoded response bytes. Retries run only on
  transport errors and HTTP 408, 429, or 5xx (never permanent 4xx), honor `Retry-After` capped by
  the remaining total budget, and reuse one server-generated UUID `idempotency_key` across retries
  so transient failures do not trigger false `timeout-or-duplicate` errors. Endpoint overrides require
  HTTPS, permitting cleartext HTTP only to loopback hosts for local testing.
- **Secret and token hygiene.** `SecretKey` stores the secret in `zeroize::Zeroizing<String>`,
  redacts `Debug`, and omits `Display`, `Serialize`, `Deserialize`, and `PartialEq` (note that copies
  in environment variables, encoded form buffers, and HTTP transport internals have their own
  lifetimes). Secrets are never rendered to HTML, logged, or included in error text. Laravel's
  automatic HTTP status errors are bypassed so upstream response snippets are not formatted into
  error strings. `cf-turnstile-response` (and any configured alternate token fields) are registered
  with `dont_flash`. Cloudflare's documented test keys are rejected in production configuration
  validation to prevent silent fail-open deployments.
- **Input bounds and implicit validation.** `Turnstile` is an implicit validation rule so omitting
  `required` cannot bypass verification (note that `sometimes` still skips absent fields by
  framework design). Missing, blank, non-string, non-printable-ASCII, or >2048-byte tokens fail
  validation locally without a network call.
- **Remote IP and claim binding.** Optional `remoteip` comes only from Laravel's trusted-proxy
  `request.ip()` (omitted when requestless or unspecified), never from raw untrusted headers.
  Optional `hostname` (ASCII case-insensitive), `action` (exact), and `cdata` (exact, value redacted
  from errors and logs) expectations require the claim to be present and match.
- **XSS-safe HTML rendering.** `html::Scripts` and `html::Widget` enforce per-element attribute
  allowlists (rejecting `on*` event handlers, `style`, and case-insensitive duplicates or overrides
  of reserved attributes such as `src`, `async`, `defer`, `data-sitekey`), HTML-escape all attribute
  values, validate callback names against strict `^[A-Za-z_][A-Za-z0-9_]*$`, inherit the per-request
  CSP nonce at render time in MiniJinja, and omit Livewire inline `<script>` generation in v0.1.

## Release evidence

The test suite verifies strict wire parsing, duplicate-key rejection, 2048/2049-byte token bounds,
64 KiB/64 KiB+1 body caps, redirects, stalled and truncated streams against a local HTTP server,
timeout and retry budgets, idempotency-key reuse, claim enforcement, redaction across `Debug`,
errors, and logs, production test-key rejection, and HTML rendering safety. Fuzz targets under
`fuzz/` exercise the wire parser, request validator, and HTML renderers against an HTML tokenizer.
An independent `review-port` audit and dedicated security review are recorded on the release PR.
