# The endpoint rule reads the URL

Date: 2026-12-05

## Context

The endpoint may be `https`, or `http` on a loopback address, so a local test server can stand in
for Cloudflare. The first version split the string by hand to find the host.

## Decision

The rule uses the `url` crate, the parser the framework's HTTP client already depends on. The
endpoint is accepted when it parses as a URL whose scheme is `https`, or `http` with host `localhost`
or a loopback IP address.

## Consequences

- A host written in an unusual form is judged by where it points, because the parser normalises it.
  `http://127.0.0.1@evil.example/` is refused.
- No new crate in an application's build: `laravel-rust` and its client already depend on `url`.
- `https:///x` is accepted. The URL parser reads it as `https://x/`, so it is an https endpoint; the
  hand-written version refused it only because it could not read it.

## Later

[0010](0010-cleartext-only-to-a-loopback-address.md) narrows this decision: for `http` a name is
no longer accepted, only a loopback IP address. The rest stands.
