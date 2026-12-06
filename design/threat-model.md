# Turnstile threat model

## Trust boundaries

Browsers and HTTP clients submit arbitrary `cf-turnstile-response` values, forge tokens, replay
spent tokens, omit fields, send non-string payloads, spoof `X-Forwarded-For` headers, and submit
oversized bodies. The Cloudflare Turnstile secret key (`TURNSTILE_SECRET_KEY`) and the verification
policy are server-side assets. The Cloudflare `siteverify` endpoint is an external network
dependency that can time out, fail transiently, redirect, or answer with something that is not a
verdict.

The client-side Turnstile widget is a browser gate only. Security rests on server-side token
verification together with the application's own rate limiting.

## Controls

### Fail-closed verification

Every one of these ends in a failure with the `internal-error` code, never a pass:

- a transport failure or a timeout;
- a status other than 200, a redirect included, since a redirect is not followed;
- a body over 64 KiB: the read stops at the cap;
- a body that is not UTF-8, not one JSON object with nothing after it, or that has a repeated key;
- `success` missing or not a boolean; `success: true` next to a non-empty `error-codes`;
- `error-codes` that is not an array of strings; a known optional field of the wrong type.

A key this crate does not know is ignored. It cannot change the verdict, which comes from
`success` alone, and refusing it would block verification the day Cloudflare adds a field.

In validation, a failure that names no code rejects with the `unexpected` message. A reply that
could not be read is never a pass by default.

### Bounded requests

- One dedicated HTTP client, with redirects disabled. The application's own client, its redirects
  and its hooks do not apply to this request.
- `connect_timeout`, `timeout` for one attempt, and `total_timeout` for the whole verification,
  with `connect_timeout <= timeout <= total_timeout` checked when the application boots.
- An attempt gets the shorter of `timeout` and the time left before `total_timeout`, so the whole
  verification ends within `total_timeout`, attempts and waits included.
- Another attempt is made only after a transport failure or HTTP 408, 429 or a 5xx, and only when
  its wait fits in the time left. A permanent 4xx is not retried.
- A `Retry-After` header that gives a number of seconds is honoured when it fits.
- When more than one attempt is allowed, one `idempotency_key` per verification, made here, so
  Cloudflare can tell a repeated request from a reused token.
- The endpoint has to be `https`, or `http` on a loopback address for a local test server. It is
  read with the same URL parser the HTTP client uses, so a host written in an unusual form is
  judged by where it points.

`laravel::http::client` works only inside an application: a request, a command or
`Application::scope`. Outside one it panics instead of returning a verdict. There is no request to
protect there, and a panic inside a request is a 500, so nothing passes; but it is a requirement on
callers of `TurnstileClient::siteverify`.

### Secret and token hygiene

- `SecretKey` shows `SecretKey(<redacted>)` in `Debug` output, has no `Display` or `Serialize`, and
  is zeroed when dropped. Copies in the environment, the encoded form and the HTTP transport have
  their own lifetimes.
- The package logs the reason an attempt failed and never a byte of the reply. On a pass it logs
  nothing; the framework's HTTP client logs one line per request with the method, URL, status and
  duration. `tests/redaction.rs` records what is logged on a pass, a rejection, a network failure
  and a missing secret, and asserts that the secret, a token and a `cdata` appear in none of it.
- The framework's HTTP fake records the requests it answers, secret included, because tests assert
  on them. It exists only in tests, which is why the package's tests use made-up keys.
- `cf-turnstile-response` is registered with `dont_flash`, so a rejected form does not echo the
  token back.
- Cloudflare's published test keys pass every token. In production (`APP_ENV=production`) the
  application refuses to boot with one, or without both keys.

### Input bounds and an implicit rule

The `Turnstile` rule is implicit, so a missing, blank or non-string token fails it whether or not
`required` is given, and no request is made. A field the type marks `sometimes` is absent by
design and is not validated. A token has to be 1 to 2048 bytes of printable ASCII; anything else
fails locally with `invalid-input-response`.

### Remote address and claim binding

- `remoteip` comes from the framework's `request.ip()`, which has applied the trusted proxies.
  It is omitted when the server does not know the peer (the unspecified address) and when there is
  no request. It is never read from a raw header.
- An expectation of `hostname` (ASCII case-insensitive), `action` and `cdata` requires the claim to
  be present and equal. The hostnames from `TURNSTILE_HOSTNAMES` apply unless the rule names a
  hostname of its own; a rule's action and cdata always apply.
- A rejection names no `cdata` value: the variant has none, so the value, often a session id,
  cannot reach a log.
- A pass made by the test fake carries no claims and is not checked against expectations. A reply
  given to the fake with `respond_with` is read from the wire and is checked.
- The fake refuses to install in production, which is also the environment when `APP_ENV` is unset.
  A fake that passes every token must not be one forgotten call away from an open form. Removing it
  is allowed anywhere.

### Markup

`html::Scripts` and `html::Widget` put one attribute set each on one tag.

- A name is lowercase ASCII with `-` and `_`, at most 64 bytes. Anything else is refused, so
  there is no case folding to get wrong.
- The script tag takes `nonce`, an `onload` whose value is a plain identifier, `id`,
  `crossorigin`, `integrity`, `referrerpolicy` and `data-*`. The widget takes `id`, `dir`, `lang`,
  `title`, `role`, `tabindex`, a merged `class`, `aria-*`, `data-*` and the callback attributes,
  whose values have to be plain identifiers. The script tag takes no callback attribute.
- The attributes the package sets itself cannot be given or replaced: `src`, `async`, `defer`,
  `nonce` and `onload` on the script tag; `data-sitekey` and `class` on the widget. No name can
  appear twice.
- Every value is escaped. The widget's site key comes from the configuration.
- No Livewire `<script>` is generated.
- The Content Security Policy nonce is read when the template renders.

## Release evidence

- `crates/laravel-rust-turnstile/tests/http_server.rs` runs the client against a real local server
  that stalls, truncates, redirects and oversends: each ends in a failure within the configured
  time, and three attempts of 500 ms end within a 600 ms total.
- `crates/laravel-rust-turnstile/tests/redaction.rs` is the log evidence above.
- `tests/conformance.rs` and `tests/conformance_more.rs` replay the PHP fixtures through the
  provider, the rule, the fake and the templates.
- Two main-path fixes have regression tests that were checked by breaking the fix: a fake pass
  with an expected action, and a rule's action next to configured hostnames.
- The fuzz targets are in `fuzz/`, one per parser of untrusted input. [Fuzzing](fuzzing.md) has
  the targets and the runs.
- An independent `review-port` audit and a security review are recorded on the release pull
  request.
