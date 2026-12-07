# A client of the package's own

Date: 2026-12-06

## Context

The verification used to go through the framework's HTTP client, inside the application's context.
That client's fake could answer a verification, its settings and hooks applied to the request, the
HTTP library retried a refused connection twice under the package's own attempts, and building it
needed an application.

## Decision

`TurnstileClient` builds one HTTP client from its settings when it is made. Redirects are off, and
so are the library's own retries. A loopback endpoint ignores the proxy settings of the
environment. The framework's TLS provider is installed when the process has none, as the framework
does when it creates an application.

## Consequences

- Nothing in the application can answer a verification in Cloudflare's place.
  `the_framework_s_http_fake_cannot_answer_the_verification` installs the fake, shows it answering
  the application's own client, and reads the server's reply for the verification.
- `attempts` is the number of requests on the wire.
- A verification needs no application, so a command or a queue job can make one.
- The package names two dependencies that were already in its tree: `serde_urlencoded`, to encode
  the form, and `rustls`, to install the provider.
- A test that needs Cloudflare's answer runs a local server: `tests/support/server.rs`.
- A proxy setting stops an ordinary client on loopback and not the package's.
  `a_loopback_endpoint_ignores_a_proxy_the_environment_names` checks both, in a child process, as
  the setting is the whole process's.
