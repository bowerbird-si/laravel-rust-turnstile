# Troubleshooting

Failures this package can give, with what causes each and how to fix it: a message on a form, an application that does not start, or a template error.

## A message on the form

### "The secret parameter was not passed." on every submission

**Cause:** `TURNSTILE_SECRET_KEY` is not set, or is empty. The package sends nothing and fails every token.

**Fix:** set the variable. Outside production an application starts without a secret key, so a local build can run with none.

### "The secret parameter was invalid or did not exist."

**Cause:** Cloudflare rejected the secret key. It belongs to another account, or to another widget than the site key the page shows.

**Fix:** copy the secret key of the widget whose site key you render. The package logs this at error level, since every form fails until the key is right.

### "The response parameter was not passed."

**Cause:** no token reached the rule. The field is missing or blank: the widget did not run, or the template reads a field the widget does not write.

**Fix:** check that the widget is on the page, with your site key, and that the script tag is in the page. With a field of your own, set `data_response_field_name` to it.

### "The response parameter is invalid or has expired."

**Cause:** the token is not 1 to 2048 bytes of printable ASCII, and nothing was sent. Or Cloudflare found it invalid, malformed or expired.

**Fix:** for the first, look at what the client sends. For the second, the visitor should take the challenge again.

### "The response parameter has already been validated before."

**Cause:** Cloudflare sends this code as `timeout-or-duplicate` when the token has expired, which it does five minutes after it was made, or when it was validated before. The visitor submitted twice, or the browser restored the page from its cache with the old token in it.

**Fix:** give the form a fresh token after a failed submission, with the widget's reset.

### "An internal error happened while validating the response."

**Cause:** Cloudflare could not be reached in time, or its reply could not be read, or a pass came back after its attempt's time or after the total time.

**Fix:** the package logs each failed attempt at debug level, as `turnstile: attempt failed`, and the final failure at warn level, as `turnstile: no verdict could be read`. A pass read out of time is refused with a warning of its own, `turnstile: a pass was read after its attempt's time or the total time; failing closed`. Check that the server can reach `challenges.cloudflare.com` over HTTPS, also through a proxy, and that `TURNSTILE_CONNECT_TIMEOUT`, `TURNSTILE_TIMEOUT` and `TURNSTILE_TOTAL_TIMEOUT` are long enough for the network it is on.

### "An unexpected error occurred."

**Cause:** the token passed, but not as the rule expects. The widget sets no `data-action`, or another one, where the rule has `expect_action`. Or the token's hostname is not in `TURNSTILE_HOSTNAMES`. Or its `cdata` differs from the rule's `expect_cdata`. Or Cloudflare failed the token without naming a code.

**Fix:** make the widget and the rule agree. A rejection is logged at debug level as `turnstile: token rejected`, with its kind: `Action { expected: .. }`, `Hostname` or `Cdata`. [Validation](validation.md#expectations) lists the expectations.

## The application does not start

The provider checks the settings when the application boots, and the error names the setting.

| Error | Cause | Fix |
| --- | --- | --- |
| `TURNSTILE_SECRET_KEY is set, but it is not a usable key.` | The value has a space, a line break or a character outside printable ASCII, as quotes or a trailing newline from an `.env` file do. | Copy the key again, exactly as Cloudflare gives it. The error never shows the key. |
| `TURNSTILE_HOSTNAMES gives no hostname.` | The variable is set but holds no hostname: commas and spaces alone, or a blank value. Either would read as "any hostname". | List the hostnames, or unset the variable to accept any. Unsetting it removes the check on purpose: a token made for another site with the same site key then passes. |
| `TURNSTILE_SITE_KEY and TURNSTILE_SECRET_KEY hold the same key.` | The secret key was pasted into the site key's variable. The site key is public, and every widget would print it. | Put each key in its own variable. |
| `TURNSTILE_SITE_KEY and TURNSTILE_SECRET_KEY have to be set in production` | Production, `APP_ENV=production`, needs both keys. | Set both. |
| `uses one of Cloudflare's test keys in production` | A test key passes every token. | Use the keys of a real widget. |
| `turnstile.endpoint has to be an https URL, or http on a loopback address` | The `endpoint` setting points somewhere the secret must not go. | Use `https`, or `http` on a loopback address written as an address, such as `http://127.0.0.1:8080`, for a local test server. `localhost` is a name, and is not accepted. |
| `connect_timeout <= timeout <= total_timeout`, `above zero`, or `lengths of time the clock can count to` | The three timeouts are out of order, zero, or too large. | Keep `TURNSTILE_CONNECT_TIMEOUT` at most `TURNSTILE_TIMEOUT`, and that at most `TURNSTILE_TOTAL_TIMEOUT`, all above zero. |
| `turnstile.attempts has to be between 1 and 5` | `TURNSTILE_ATTEMPTS` is out of range. | Set it from 1 to 5. |

## The page

| Error or symptom | Cause | Fix |
| --- | --- | --- |
| `turnstile_widget needs a site key: set TURNSTILE_SITE_KEY` | `TURNSTILE_SITE_KEY` is not set. | Set it. |
| `the attribute X was given twice` | One attribute came in both spellings, as `attrs={"data-theme": "a"}, data_theme="b"`. | Give each attribute once. |
| `the attribute X is not allowed on this element` or `is set by the package and cannot be overridden` | The attribute is not on the element's list. | See [Which attributes are allowed](the-widget.md#which-attributes-are-allowed). |
| `X: it takes a value or a name, not true` | `nonce`, `onload`, `class` or a callback attribute was given as `true`. | Give a value, or leave it out. |
| `a callback name must match ^[A-Za-z_][A-Za-z0-9_]*$` | A callback's value is not a plain function name. | Name a function you defined, such as `onSolved`. |
| The widget does not appear, and the server logs nothing | The script did not load or did not run. A Content Security Policy can block it, and a load callback defined after the tag can come too late. | The tag takes the request's nonce by default: check the page sends the same nonce. Define a load callback before the tag. |
| The POST is rejected before the rule runs | The framework's CSRF check found no token in the form. | Put `{{ csrf_field() }}` in the form. |

## Tests

| Error or symptom | Cause | Fix |
| --- | --- | --- |
| `the Turnstile fake can only be installed in the testing environment (APP_ENV=testing)` | `APP_ENV` is not `testing` in the test suite. | Set `APP_ENV=testing` for the suite. |
| `laravel::http::client::fake()` does not answer a verification | The request goes on the package's own client, which that fake cannot see. | Use the package's fake, or a local server with the `endpoint` setting. [Testing](testing.md) shows both. |
