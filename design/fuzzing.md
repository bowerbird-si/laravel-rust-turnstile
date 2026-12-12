# Fuzzing

The six `cargo-fuzz` targets are in `fuzz/`, outside the package workspace and the crate archive.
There is one for every parser of untrusted input, and each has a seed corpus committed in
`fuzz/corpus/<target>/`.

| Target | Input | What it checks |
| --- | --- | --- |
| `parse_reply` | A status (two bytes) and a reply body | `SiteverifyResponse::parse`. A reply is read only from status 200, within the size cap, as one JSON object whose `success` is a boolean. A pass matches an independent reading of the same body, and every code comes back as it was sent. |
| `text_inputs` | Text | The token and both keys: each is accepted exactly when it is 1 to its limit in bytes of printable ASCII, and a token reads back unchanged. The idempotency key: exactly when it is a UUID in its hyphenated form. |
| `html` | A builder, then attribute lines (`name=value`, or `name` alone for one with no value) | `html::Scripts` and `html::Widget`. The markup is one tag; every attribute is on the element's list; no name appears twice; an attribute the builder accepted is on the tag with exactly the value given; a raw value holds no quote and no angle bracket; a callback name is an identifier, and a callback attribute never has no value; the script's address ends in `?onload=<name>` when a load callback was taken, and the tag carries no `onload` attribute. |
| `callback_name` | Text | `Scripts::onload` and the widget's callback attributes accept exactly `^[A-Za-z_][A-Za-z0-9_]*$`. |
| `endpoint` | Text | `is_allowed_endpoint`: an accepted endpoint is a URL with the scheme `https`, or `http` with a loopback host. |
| `retry_after` | Text | `retry_after_seconds`: independently parse seconds with checked decimal arithmetic, testing whitespace, invalid text, and overflow. |

On every release candidate commit, run all targets from the repository root with
AddressSanitizer and record the commit, toolchain, execution counts, and results below.
libFuzzer adds new inputs to its first corpus directory, so run from a copy of the seeds.

```sh
WORK=$(mktemp -d)
cp -r fuzz/corpus "$WORK/corpus"
nice -n 10 cargo +nightly fuzz build
for target in $(cargo +nightly fuzz list); do
    nice -n 10 cargo +nightly fuzz run "$target" -- "$WORK/corpus/$target" \
        -max_total_time=300 -print_final_stats=1
done
```

## v0.2.1 smoke run

On 2026-12-12, all six targets ran on the release code at `297ab88` on Linux x86_64 with
rustc 1.102.0-nightly (5f4effd57), cargo-fuzz 0.13.2, AddressSanitizer, and
`-max_len=8192 -max_total_time=5`.

| Target | Executions | Edges | Result |
| --- | ---: | ---: | --- |
| `callback_name` | 91,250 | 244 | No crash |
| `endpoint` | 173,376 | 2,100 | No crash |
| `html` | 80,845 | 1,005 | No crash |
| `parse_reply` | 666,600 | 968 | No crash |
| `retry_after` | 900,029 | 159 | No crash |
| `text_inputs` | 479,588 | 159 | No crash |

## v0.1.0 recorded runs

Linux x86_64, rustc 1.102.0-nightly (5f4effd57 2026-11-13), cargo-fuzz 0.13.2, AddressSanitizer,
`-max_total_time=300`.

| Target | Date | Executions | Edges covered | Corpus inputs | Result |
| --- | --- | ---: | ---: | ---: | --- |
| `parse_reply` | 8 December 2026 | 19,116,151 | 1,309 | 1,718 | No crash |
| `text_inputs` | 8 December 2026 | 26,720,483 | 157 | 47 | No crash |
| `html` | 8 December 2026 | 2,244,324 | 1,082 | 1,687 | No crash |
| `callback_name` | 8 December 2026 | 4,887,247 | 248 | 29 | No crash |
| `endpoint` | 8 December 2026 | 1,728,791 | 3,349 | 3,234 | No crash |

All five ran on the tree of commit `784ec58`, the code v0.1.0 was released from: the commits after
it change documents only. The lockfiles resolve `serde_json` 1.0.157 there, the first version
without RUSTSEC-2026-0649 and RUSTSEC-2026-0650.

These runs follow the release reviews, which changed the reply reader, so that a number is read as
a number with `serde_json`'s `arbitrary_precision` feature on, and the endpoint rule, which no
longer takes a name for `http`. They replace the runs of 6 and 7 December and the one `parse_reply`
run of the morning of 8 December, all made before those changes.

Things about these runs:

- Each target ran for its 300 seconds from a copy of the committed seeds, one after another, with
  no other fuzz target running.
- The runs of 6 December, which these replace, were made under a load average above 100 for part
  of the time. No target wrote a slow-unit artifact then, and none did now.
- The first `html` run of that earlier round stopped on an assertion of the oracle itself: it
  searched the markup for the text `onload=`, and an attribute's value may hold that text inside
  its quotes. The attribute list is the check. The assertion is gone, and the table has the reruns.
- That first run added 5,255 inputs to the committed seed directories, which is why the recipe
  above runs from a copy. They were removed. The seeds are the 109 that were committed.
- On the machine that ran these, the unversioned `nightly` toolchain is a partial install, so the
  dated one was used in its place.

## What the oracles cannot see

- `parse_reply` reads the body with a parser that keeps the last of repeated keys, so it cannot
  cross-check the rule against repeated keys. Unit tests cover that rule with specific inputs.
- `endpoint` shares the URL parser with the rule it checks. It checks the rule and guards against
  crashes, not the parser.
- The first versions of the `html` oracle were wrong four times: it read to the last `>` of the
  tag, cut one character too many, asserted an escaped value for angle brackets after decoding
  it, and searched the whole markup for the text `onload=`. None of those was a fault in the
  package. When a target fails, read which assertion failed before changing the code.
