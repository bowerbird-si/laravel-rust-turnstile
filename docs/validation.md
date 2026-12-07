# Validation

The `Turnstile` rule sends a form's token to Cloudflare and fails validation unless Cloudflare passes it.

## The rule

Put it on the field the widget fills, `cf-turnstile-response`:

```rust
use laravel_rust_turnstile::Turnstile;

#[laravel::input]
#[validate(anyone)]
struct ContactForm {
    #[serde(rename = "cf-turnstile-response")]
    #[validate(Turnstile::new().expect_action("contact"))]
    turnstile: String,
}
```

In PHP this is `'cf-turnstile-response' => [new Turnstile]`.

## Builders

Each one takes the rule and returns it, so they chain:

| Builder | What it does |
| --- | --- |
| `Turnstile::new()` | The rule, with no expectations of its own. |
| `.expect_action("contact")` | The token's `action` must equal this, exactly. |
| `.expect_hostname("example.com")` | The token's `hostname` must be this one, or one added by another call. It replaces `TURNSTILE_HOSTNAMES` for this rule. |
| `.expect_cdata("…")` | The token's `cdata` must equal this. |
| `.with_messages(messages)` | Use these messages for this rule instead of the configured ones, for example `Messages::ar()`. |
| `.send_remote_ip(true)` | Send the visitor's address for this rule, in place of `TURNSTILE_SEND_REMOTE_IP`. |
| `.message("…")` | Replace the validation message. |

`.message(…)` comes last: it turns the `Turnstile` value into a plain framework rule.

## Expectations

Cloudflare's reply to a passing token carries claims: the `hostname` of the page, the widget's `action`
(`data-action`) and its `cdata` (`data-cdata`). An expectation compares one of them:

- An expectation that is set requires the claim to be present and equal. A pass with no `action` fails
  `expect_action("contact")`.
- `hostname` compares without regard to ASCII case. `action` and `cdata` compare exactly.
- `TURNSTILE_HOSTNAMES` applies to every rule that names no hostname of its own. The rule's `action` and
  `cdata` apply on top of it.

Checking the action stops a token made for one form (say, a login) from being used on another.

## The rule is implicit

A missing, blank or non-string token fails the rule whether or not `required` is given, and no request is
made. In PHP the rule is skipped for a missing value unless `required` is also there; here, leaving out
`required` does not let a form through without a token.

Put `required` first when a missing token should get the framework's own "required" message:

```rust
use laravel_rust_turnstile::Turnstile;

#[laravel::input]
#[validate(anyone)]
struct LoginForm {
    #[serde(rename = "cf-turnstile-response")]
    #[validate(required, Turnstile::new().expect_action("login"))]
    turnstile: String,
}
```

A field the type marks `sometimes` is absent by design, and is not validated.

## What is checked before a request

A token must be 1 to 2048 bytes of printable ASCII. Anything else fails with "The response parameter is
invalid or has expired." and nothing is sent. A value that is not a string, such as a number or an array,
fails too, and nothing is sent.

## Messages

The messages are the PHP package's. The field gets the message for Cloudflare's first error code:

| Error code | English message |
| --- | --- |
| `missing-input-secret` | The secret parameter was not passed. |
| `invalid-input-secret` | The secret parameter was invalid or did not exist. |
| `missing-input-response` | The response parameter was not passed. |
| `invalid-input-response` | The response parameter is invalid or has expired. |
| `bad-request` | The request was rejected because it was malformed. |
| `timeout-or-duplicate` | The response parameter has already been validated before. |
| `internal-error` | An internal error happened while validating the response. |
| none, or a claim that does not match | An unexpected error occurred. |

A failure always rejects, even when Cloudflare sends no error code. A code this crate does not know also
gets "An unexpected error occurred.".

`missing-input-secret` and `invalid-input-secret` mean the secret key is missing or wrong. The package logs
those at error level, since every form fails until the key is fixed.

### Arabic, and your own texts

`TURNSTILE_LOCALE=ar` switches to the PHP package's Arabic messages. To change the texts, build a
`Messages` value and set it on the rule (`.with_messages(…)`) or in the config
([Configuration](configuration.md#settings-in-code)):

```rust
use laravel_rust_turnstile::{Locale, Messages};

let mut messages = Messages::for_locale(Locale::En);
messages.invalid_input_response = "Please try the check again.".into();
```

`Messages` has one field per row of the table above: `missing_input_secret`, `invalid_input_secret`,
`missing_input_response`, `invalid_input_response`, `bad_request`, `timeout_or_duplicate`,
`internal_error` and `unexpected`.

## Calling the client directly

Outside a form, resolve `TurnstileClient` from the container:

```rust
use laravel_rust_turnstile::{Expectations, TurnstileClient};

let client = laravel::resolve::<TurnstileClient>().await?;

// The reply as it is. This never returns an error: a verification that could not
// complete is a failure with the `internal-error` code.
let response = client.siteverify(token).await;
if response.is_success() {
    // …
}

// The reply, checked against expectations.
match client.verify(token, &Expectations::new().action("login")).await {
    Ok(response) => { /* passed, with action "login" */ }
    Err(rejection) => { /* failed, or a claim did not match */ }
}
```

- `siteverify_with(request)` and `verify_with(request, &expectations)` take a `SiteverifyRequest` built by
  hand: `SiteverifyRequest::new(token)?`, then `.with_remote_ip(ip)` or `.with_idempotency_key(key)?`, where
  `key` is a UUID in its hyphenated form, as Cloudflare asks.
- `verify` and `verify_with` apply `TURNSTILE_HOSTNAMES` too, unless the expectations name a hostname.
- A `SiteverifyResponse` has `is_success()`, `error_codes()`, `hostname()`, `action()`, `cdata()`,
  `challenge_ts()` and `metadata()`.
- `ErrorCode` has the variants `MissingInputSecret`, `InvalidInputSecret`, `MissingInputResponse`,
  `InvalidInputResponse`, `BadRequest`, `TimeoutOrDuplicate`, `InternalError` and `Unknown(String)`.
  `as_str()` gives the code Cloudflare sends.

`laravel::resolve` needs an application: a request, a command or `Application::scope`. A `TurnstileClient`
you already hold does not: `siteverify` needs only an async runtime, so a command or a queue job can call
it. The validation rule always runs inside a request.

## Old input

A form that fails validation flashes its input back, for the next page to show again. The provider
registers `cf-turnstile-response`, the field the widget fills, with `dont_flash`, so the token is not among
it. A form that reads the token from another field, or from a nested path, registers that path too:

```rust
use laravel::Application;

let _builder = Application::configure().with_errors(|errors, _config| {
    errors.dont_flash(["contact.captcha"]);
});
```

Without it that field is flashed back like any other.
