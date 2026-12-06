# A verdict only from a well-formed reply

Date: 2026-12-04

## Context

The PHP package reads a 200 reply with `json('success')`. A reply it cannot read that way gives a
failure with no error codes, and its rule reports one failure per code, so such a reply passes
validation. Captive portals, proxies and block pages answer 200 with something that is not JSON.

## Decision

`SiteverifyResponse::parse` reads a reply as a verdict only when the status is 200, the body is at
most 64 KiB of UTF-8, it is one JSON object with nothing after it and no repeated key, `success` is
present and a boolean, `error-codes` is an array of strings, and `success: true` is not next to a
non-empty `error-codes`. Anything else is `internal-error`. A failure with no codes rejects.

A key the crate does not know is ignored.

## Consequences

- A reply Cloudflare could not have sent is never a pass.
- A field Cloudflare adds later does not break verification: the verdict comes from `success`.
- The duplicate-key rule is checked by unit tests with specific inputs. The fuzz target's oracle
  reads the body with a parser that keeps the last value, so it cannot cross-check that rule.
