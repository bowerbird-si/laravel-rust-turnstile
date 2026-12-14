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

Every one of these makes an attempt fail. When no attempt has produced a verdict, the verification
ends in a failure with the `internal-error` code, never a pass:

- a transport failure or a timeout;
- a status other than 200, a redirect included, since a redirect is not followed;
- a body whose bytes, as this crate reads them, pass 64 KiB: the read stops at the cap, without
  waiting for the rest;
- a body that is not UTF-8, not one JSON object with nothing after it, or that has a repeated key at
  any depth, an escaped spelling of a repeated key included;
- a body nested deeper than the JSON parser's limit of 128 levels: it comes back as an error, and
  does not grow the stack with its depth. `a_deeply_nested_body_is_refused_without_exhausting_the_stack`
  sends three such bodies under the size cap, the two shapes of RUSTSEC-2026-0650 among them;
- `success` missing or not a boolean; `success: true` next to a non-empty `error-codes`;
- `error-codes` that is not an array of strings; a known optional field of the wrong type.

A key this crate does not know is ignored. It cannot change the verdict, which comes from
`success` alone, and refusing it would block verification the day Cloudflare adds a field.

In validation, a failure that names no code rejects with the `unexpected` message. A reply that
could not be read is never a pass by default.

### Bounded requests

- One HTTP client per `TurnstileClient`, built once from its settings. It is the package's own:
  no hook, no setting and no fake of the application's client applies to it, and the framework's
  HTTP fake cannot answer a verification. Redirects are off, and so are the HTTP library's own
  retries of a refused connection, so one attempt puts at most one request on the wire and this
  crate alone decides what is tried again.
- The client is built with the framework's TLS provider, installed when the process has none. The
  framework installs the same one when it creates an application; this covers a client built by
  hand, before or without one.
- `connect_timeout`, `timeout` for one attempt, and `total_timeout` for the whole verification,
  with `connect_timeout <= timeout <= total_timeout` checked when the application boots, and each
  short enough for a clock to count to. `TurnstileClient::new` makes the same checks.
- An attempt gets the shorter of `timeout` and the time left before `total_timeout`, so no attempt
  waits past `total_timeout`, attempts and waits included. A pass counts only when it was read by
  the end of its attempt or by `total_timeout`, whichever came first:
  `a_pass_read_out_of_time_is_not_a_pass`. The deadlines bound the waiting: the reply is parsed
  after the last byte, and the clock is read after that, so the call returns a moment later.
- Another attempt is made only after a transport failure or HTTP 408, 429 or a 5xx, and only when
  its wait fits in the time left. A permanent 4xx is not retried.
- A `Retry-After` header that gives a number of seconds is honoured when it fits.
- When more than one attempt is allowed and the caller gave no key, one `idempotency_key` per
  verification, a UUID made from the operating system's randomness by a call that can fail. When
  it fails the token fails, and nothing panics. A key the caller gave is sent as it is, on every
  attempt; it has to be a UUID.
- The endpoint has to be `https`, or `http` on a loopback address written as an address for a
  local test server. It is read with the same URL parser the HTTP client uses, so a host written
  in an unusual form is judged by where it points. A name is not accepted for `http`: which
  machine it stands for is the system's to say, and a wrong answer would send the secret there in
  clear. An `http` loopback endpoint ignores the proxy settings of the environment.

A verification needs no application, only an async runtime, so there is no context a caller can be
missing.

### Secret and token hygiene

- `SecretKey` shows `SecretKey(<redacted>)` in `Debug` output, has no `Display` or `Serialize`, and
  is zeroed when dropped, a candidate that was refused included. Copies in the environment, the
  encoded form and the HTTP transport have their own lifetimes.
- A secret that is set but is not a usable key stops the application at boot. The error names the
  variable and never the key, and the configuration's `Debug` output leaves it out too. The
  variable is read as text for that reason: the framework's typed reader reports a value it cannot
  parse by printing it.
- The package logs why an attempt failed, as a fixed word or number, and never a byte of the reply.
  A rejection is logged with its kind and the codes Cloudflare documents; an unknown code is shown
  as `Unknown(..)`, and the action a rule expected is not shown. On a pass the package logs
  nothing. `tests/redaction.rs` records the package's events on a pass, a rejection from a reply,
  a network failure and a missing secret, event fields and not span fields, and asserts that the
  secret, a token, a `cdata`, a reply's unknown code and a rule's expected action appear in none
  of them. What the HTTP library underneath may log on its own was not measured.
- The local server the package's tests use records what it is sent, secret included, because the
  tests assert on it. It exists only in tests, which is why the package's tests use made-up keys.
- `cf-turnstile-response` is registered with `dont_flash`, so a rejected form does not echo the
  token back. The guarantee covers the paths that are registered: a form that reads the token from
  another field registers that path itself, as the validation guide shows, and
  `tests/quickstart.rs` checks both that an unregistered field is flashed back and that a
  registered one is not.
- Cloudflare's published test keys answer tokens without a visitor solving anything. In
  production (`APP_ENV=production`) the application refuses to boot with one, or without both
  keys. The site key is public, so an application with the same key in both settings refuses to
  boot too.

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
- `action` and `cdata` are values the page puts into the widget, so the visitor can read them. An
  application derives the values it expects on the server, and puts no credential into the widget:
  a `cdata` that carries a session id in clear is a value the visitor was handed first.
- A `Rejection` carries no `cdata` value, so none can reach a log through it, and its `Debug`
  output names neither an unknown code nor the expected action. A `SiteverifyResponse` does carry
  the reply's fields: an application that logs one logs what Cloudflare sent.
- A pass made by the test fake carries no claims and is not checked against expectations. A reply
  given to the fake with `respond_with` is returned as it was made, and is checked against the
  expectations, unless it was made as an unclaimed pass.
- The fake installs only in the testing environment, `APP_ENV=testing`. A name that is merely not
  `production`, such as a misspelt one, does not take one. A fake that passes every token must not
  be one forgotten call away from an open form. Removing it is allowed anywhere.

### Markup

`html::Scripts` and `html::Widget` put one attribute set each on one tag.

- A name is lowercase ASCII letters, digits, `-` and `_`, at most 64 bytes. Anything else is
  refused, so there is no case folding to get wrong.
- The script tag takes `nonce`, a load callback, `id`, `crossorigin`, `integrity`, `referrerpolicy`
  and `data-*`. The widget takes `id`, `dir`, `lang`, `title`, `role`, `tabindex`, a merged `class`,
  `aria-*`, `data-*` and the callback attributes, whose values have to be plain identifiers and
  which take no valueless form. The script tag takes no callback attribute.
- The load callback is not an attribute. Its name, a plain identifier, goes into the script's
  address as Cloudflare's own `onload` parameter, so no inline event handler is written.
- The attributes the package sets itself cannot be given as attributes: `src`, `async`, `defer`,
  `nonce` and `onload` on the script tag; `data-sitekey` and `class` on the widget. `nonce` and
  `onload` have their own arguments, and a later one replaces an earlier one. The widget's `class`
  keeps every class it is given. In the template functions no name can be given twice, and a
  number is a value: `0` and `1` are printed, not read as `false` and `true`.
- Every value is escaped. The widget's site key comes from the configuration.
- No Livewire `<script>` is generated.
- Both template engines read the Content Security Policy nonce from the active request when the
  script tag renders. An explicit `nonce`, including a null value, suppresses the fallback.
- The Blade helpers mark only completed core output as `Value::Html`. Components and the
  directive write the same output through Oxblade's raw writer. Component bags can contain
  text Oxblade has already escaped. The adapter reverses one layer of Oxblade's five escapes
  before the core validates names and callback identifiers and escapes attribute values.
  HTML-marked input passes through those same core checks and is never emitted directly.
  The public site key helper returns plain text.

### What this package does not do

Turnstile checks that a visitor solved a challenge. It does not make a submission one-time. Cloudflare
states that validations sent close together may both pass before word of the first has spread, and
that a retry with the same `idempotency_key` is not counted as a repeat. An application that must
do a thing once, such as spending a balance, keeps its own guard.

## Release evidence

- `crates/laravel-rust-turnstile/tests/http_server.rs` runs the client against a real local server:
  a stalled body ends within 1 s of a 400 ms budget while the server holds the connection for 8 s;
  three attempts of 500 ms end between 550 ms and 900 ms with a 600 ms total, with one or two
  requests reaching the server; a truncated reply, a
  redirect to a server that would pass, and a reply past the cap each fail. The same file shows the
  framework's HTTP fake answering the application's own client and not the verification, and, in a
  child process, a loopback endpoint reached through a proxy setting that stops an ordinary client,
  in a child that clears the machine's own proxy exemptions. The control's request has a reply
  waiting on the server, and never takes it.
- Three of those controls were checked by breaking them: with redirects on, the proxy exemption
  off, or the per-attempt deadline removed, their tests fail, each for its own reason. They were
  restored, and the file's contents are as before.
- `crates/laravel-rust-turnstile/tests/redaction.rs` is the log evidence above.
- `crates/laravel-rust-turnstile/tests/quickstart.rs` runs the getting-started guide's template,
  read from the guide, through the README's program: the page, a submission with a token made for
  the widget's action, one made for another action, and the old input of the token field.
- `tests/conformance.rs` and `tests/conformance_more.rs` replay the PHP fixtures through the
  provider, the rule, the fake and the templates: the client cases against a local server, the fake
  and template cases without one.
- The fuzz targets in `fuzz/` cover the core crate's parsers of untrusted input, including the
  transport's `Retry-After` reader. [Fuzzing](fuzzing.md) records the targets and runs.
- An independent `review-port` audit and a security review are recorded on the release pull
  request.
