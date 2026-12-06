# A fake pass carries no claims

Date: 2026-12-05

## Context

A test fake passes every token. A rule can expect an `action`, a `hostname` or a `cdata`, and a pass
with none of them failed that check, so the fake rejected the very form it was meant to pass.

## Decision

A pass made by the fake is marked as carrying no claims, and a check against expectations accepts it.
A reply given to the fake explicitly is read from the wire and is checked.

## Consequences

- `testing::fake()` passes a rule with `expect_action(..)` and the other expectation builders.
- `respond_with(..)` tests a pass whose claims are wrong.
- The mark is never set on a reply read from the wire and does not survive serialisation.
