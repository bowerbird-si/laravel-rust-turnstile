# An implicit rule that checks the token first

Date: 2026-12-04

## Context

The PHP rule is not implicit, so a missing or blank value skips it unless `required` is also given.
It passes any value to `siteverify(string)`: `null` and an array throw a `TypeError`, scalars are
cast, and a long string is forwarded to Cloudflare.

## Decision

The `Turnstile` rule is implicit. A missing, blank or non-string token fails with
`missing-input-response` or `invalid-input-response`, and no request is made. A token has to be 1 to
2048 bytes of printable ASCII; a whitespace-only token counts as missing.

## Consequences

- Leaving out `required` cannot leave a form unprotected. `required` first gives a missing token
  its own message.
- A field the type marks `sometimes` is absent by design and is not validated.
- A real Turnstile token is ASCII. One that is not cannot be valid, so refusing it locally costs
  nothing and saves a request.
- A deployment that relied on the rule skipping blank values has to change; this is documented as a
  difference from PHP.
