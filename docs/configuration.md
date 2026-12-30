# Configuration

The `TurnstileConfig` section reads the keys and the request settings from the environment, and checks them at boot.

## Widget and message languages

The widget uses the current [supported language](https://developers.cloudflare.com/turnstile/reference/supported-languages/).
An explicit `data-language` wins. For unsupported languages, Cloudflare chooses the language.
For validation, put the English message in Laravel’s language JSON file as the key.
Without a translation, Arabic requests use the bundled Arabic text and other requests use English.
Explicit messages and `TURNSTILE_LOCALE` take priority.

## Environment variables

| Variable | Default | Meaning |
| --- | --- | --- |
| `TURNSTILE_SITE_KEY` | unset | The public site key: the widget's `data-sitekey`. |
| `TURNSTILE_SECRET_KEY` | unset | The secret key sent to Cloudflare. It has to be 1 to 256 bytes of printable ASCII, without spaces. |
| `TURNSTILE_HOSTNAMES` | empty | Comma-separated hostnames the token must come from. Empty accepts any. Compared without regard to ASCII case. |
| `TURNSTILE_SEND_REMOTE_IP` | `false` | Send the visitor's address to Cloudflare as `remoteip`. |
| `TURNSTILE_LOCALE` | Request language | Language of the validation messages: `en` or `ar`. Any other value falls back to English. |
| `TURNSTILE_TIMEOUT` | 5 seconds | How long one attempt may take. |
| `TURNSTILE_CONNECT_TIMEOUT` | 3 seconds | How long connecting may take. |
| `TURNSTILE_TOTAL_TIMEOUT` | 10 seconds | How long the attempts and waits of one verification may take in all. |
| `TURNSTILE_ATTEMPTS` | 3 | Attempts in total, from 1 to 5. PHP also makes three. |

The timeouts are whole seconds.

### The secret key

A secret that is set but is not a usable key, because it has a space in it, a line break or a character
outside printable ASCII, stops the application at boot. The error names the variable and says the key is
not usable. It never prints the key, nor does any other error or the `Debug` output of the configuration.

### Hostnames

With `TURNSTILE_HOSTNAMES=example.com,www.example.com`, a token whose `hostname` is neither is rejected,
and so is a pass that carries no `hostname`. A rule that names a hostname with `expect_hostname` uses its
own list instead ([Validation](validation.md#expectations)).

Leave the variable unset to accept any hostname. A value that is set but gives no hostname stops the
application: it would read as "any hostname", which is not what a set value means to say. That goes for
commas and whitespace alone, such as `,` or a comma and a line break, as much as for a blank value.
Unsetting the variable removes the check on purpose.
A value that is not UTF-8 never arrives: the framework's environment reader leaves such a variable
out, so it reads as unset.

### The visitor's address

With `TURNSTILE_SEND_REMOTE_IP=true`, the address comes from the framework's `request.ip()`, which has
applied the trusted proxies. It is left out when the server does not know the peer, and when there is no
request. It is never read from a raw header. The default is not to send it: Cloudflare uses it only as a
hint, and it is personal data in some places. A rule can change this for itself with `send_remote_ip`.

## Settings in code

Three settings have no environment variable. Set them in `with_config`:

```rust
use laravel::Application;
use laravel_rust_turnstile::{Messages, TurnstileConfig};

let _builder = Application::configure().with_config(|config, _env| {
    let turnstile = config.section_mut::<TurnstileConfig>();
    turnstile.retry_delay = std::time::Duration::from_millis(250).into();
    turnstile.messages = Some(Messages::ar());
});
```

- `retry_delay`: how long to wait before another attempt. Default 100 milliseconds, as PHP.
- `endpoint`: where the request goes. Default `https://challenges.cloudflare.com/turnstile/v0/siteverify`.
  It must be `https`, or `http` on a loopback address written as an address, `127.0.0.1` or `[::1]`, so a
  local test server can stand in for Cloudflare. `localhost` is a name, and is not accepted for `http`:
  the system says which machine a name stands for. An `http` loopback endpoint ignores the proxy settings
  of the environment.
- `messages`: replaces the validation messages. `None`, the default, uses the locale's.

## Checks at boot

When the application boots, the section is checked:

- `endpoint` is `https`, or `http` on a loopback IP address.
- The timeouts are above zero, `connect_timeout <= timeout <= total_timeout`, and no longer than a clock
  can count to.
- `attempts` is between 1 and 5.
- Each entry of `TURNSTILE_HOSTNAMES` is a hostname with no spaces.
- `TURNSTILE_SECRET_KEY`, when it is set, is a usable key.
- `TURNSTILE_SITE_KEY` and `TURNSTILE_SECRET_KEY` do not hold the same key. The site key is public.
- `TURNSTILE_HOSTNAMES`, when it is set, gives at least one hostname.

An application that fails a check does not start, and the error names the setting. It never contains a
key. `TurnstileClient::new` makes the same checks, so a client built by hand cannot send the secret to an
endpoint these refuse.

## Production

In production (`APP_ENV=production`) two more checks apply:

- `TURNSTILE_SITE_KEY` and `TURNSTILE_SECRET_KEY` are both set.
- Neither is one of Cloudflare's published test keys. A test key passes every token, so it would protect
  nothing.

Outside production, missing keys are allowed so an application can start without them. Every token then
fails with `missing-input-secret`, and no request is made.
