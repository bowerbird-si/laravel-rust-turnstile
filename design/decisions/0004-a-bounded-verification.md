# A bounded verification

Date: 2026-12-04

## Context

The PHP package calls `Http::retry(3, 100)`: three attempts on any reply that fails, a 400 and a 500
included, and on a connection error, with the HTTP client's default timeouts. A 201 is not retried.
The HTTP client follows redirects.

## Decision

No attempt waits past `total_timeout`, and a pass read after its attempt or after that time is
refused. Each attempt takes the shorter of `timeout` and the time left. Another attempt is made
only after a transport failure or HTTP 408, 429 or a 5xx, and only when its wait fits in the time
left. Redirects are not followed. One idempotency key is made per verification and reused by its
retries.

## Consequences

- A request handler waits a known time at most for Cloudflare. Reading the reply takes a moment
  more: the deadlines bound the waiting.
- A permanent 4xx is not retried: it cannot succeed on a second try.
- A retry after a timeout is not reported as a reused token.
- A key the caller gives is sent on every attempt as it is. It has to be a UUID, which is what
  Cloudflare asks for; one made here is too.
- A span of time no clock can count to is refused at boot. If one reaches a verification, its
  deadline is now, so the token fails instead of the process panicking.
- The first version only checked the deadline before starting an attempt, so an attempt that began
  just before it ran a full `timeout` past it. `the_total_deadline_caps_the_whole_verification`
  covers that.
