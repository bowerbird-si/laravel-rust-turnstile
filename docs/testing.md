# Testing

The package's fake answers every token without a request to Cloudflare, so an application's tests can post forms that carry Turnstile.

## The fake

```rust
use laravel_rust_turnstile::{testing, DUMMY_TOKEN};

let fake = testing::fake().await?;             // every token passes
```

Then post your form with `DUMMY_TOKEN` in `cf-turnstile-response`. The fake replaces what the client would
send to Cloudflare. PHP: `Turnstile::fake()`.

The fake refuses to install in production (`APP_ENV=production`, the default when the variable is
unset). A fake passes every token, so a call left in a route would open the form to everyone. A test
suite sets `APP_ENV=testing`. PHP's fake can be installed anywhere.

It has one state at a time. Each of these replaces the previous one:

| Call | Every token… |
| --- | --- |
| `fake.pass()` | passes. A fresh fake does this. |
| `fake.fail()` | fails with `invalid-input-response`. |
| `fake.expired()` | fails with `timeout-or-duplicate`. |
| `fake.fail_with(["bad-request", "internal-error"])` | fails with these codes. |
| `fake.respond_with(response)` | gets this exact reply. |

`respond_with` takes a `SiteverifyResponse`, read from the JSON Cloudflare would send:

```rust
use laravel_rust_turnstile::{testing, SiteverifyResponse};

let response = SiteverifyResponse::parse(200, br#"{"success":true,"action":"login"}"#)
    .expect("a well-formed reply");
testing::fake().await?.respond_with(response);
```

To check what was verified:

```rust
fake.assert_verified_times(1);
fake.assert_nothing_verified();
let tokens: Vec<String> = fake.verified();
```

`testing::restore().await?` removes the fake, so requests go to Cloudflare again.

### What the fake does not change

- A pass from `pass()` carries no claims, so it satisfies a rule's `expect_action`, `expect_hostname` and
  `expect_cdata` whatever they ask for, as PHP's fake does. To test a pass with the wrong action, hostname
  or cdata, give that reply with `respond_with`: its claims are checked.
- A missing, blank or invalid token is checked before the fake is asked, so it fails even with a passing
  fake, and the fake does not count it.
- The fake is bound to the application. Each test's application has its own client, so a fake does not
  leak into another test.

## `DUMMY_TOKEN`

`DUMMY_TOKEN` is `"XXXX.DUMMY.TOKEN.XXXX"`, the token Cloudflare's test site keys produce. Post it in tests.
PHP: `Turnstile::dummy()`.

## The framework's HTTP fake

The request goes through the framework's HTTP client, so `laravel::http::client::fake()` works too. Use it
to test what your application does with a reply the package's fake cannot make:

```rust
laravel::http::client::fake()
    .with("challenges.cloudflare.com/*", serde_json::json!({ "success": true }));
```

Use made-up keys in such a test. That fake records the requests it answers, secret included.

## Cloudflare's test keys

Cloudflare publishes keys that always give the same answer, listed on
[Cloudflare's testing page](https://developers.cloudflare.com/turnstile/troubleshooting/testing/). They
are in `laravel_rust_turnstile::test_keys`:

| Constant | What it does |
| --- | --- |
| `SITE_KEY_PASSES` | A visible widget that always passes. |
| `SITE_KEY_BLOCKS` | A visible widget that always fails. |
| `SITE_KEY_PASSES_INVISIBLE` | An invisible widget that always passes. |
| `SITE_KEY_BLOCKS_INVISIBLE` | An invisible widget that always fails. |
| `SITE_KEY_INTERACTIVE` | A widget that always asks for an interaction. |
| `SECRET_KEY_PASSES` | A secret that accepts every token. |
| `SECRET_KEY_FAILS` | A secret that rejects every token. |
| `SECRET_KEY_SPENT` | A secret that reports every token as already spent. |

They are for local work and tests. They prove nothing about a visitor, so the application refuses to start
with one in production ([Configuration](configuration.md#production)).
