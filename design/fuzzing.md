# Fuzzing

The five `cargo-fuzz` targets are in `fuzz/`, outside the package workspace and the crate archive.
There is one for every parser of untrusted input, and each has a seed corpus committed in
`fuzz/corpus/<target>/`.

| Target | Input | What it checks |
| --- | --- | --- |
| `parse_reply` | A status (two bytes) and a reply body | `SiteverifyResponse::parse`. A reply is read only from status 200, within the size cap, as one JSON object whose `success` is a boolean. A pass matches an independent reading of the same body, and every code comes back as it was sent. |
| `text_inputs` | Text | The token and both keys: each is accepted exactly when it is 1 to its limit in bytes of printable ASCII, and a token reads back unchanged. The idempotency key: exactly when it is a UUID in its hyphenated form. |
| `html` | A builder, then attribute lines (`name=value`, or `name` alone for one with no value) | `html::Scripts` and `html::Widget`. The markup is one tag; every attribute is on the element's list; no name appears twice; an attribute the builder accepted is on the tag with exactly the value given; a raw value holds no quote and no angle bracket; a callback name is an identifier, and a callback attribute never has no value; the script's address ends in `?onload=<name>` when a load callback was taken, and the tag carries no `onload` attribute. |
| `callback_name` | Text | `Scripts::onload` and the widget's callback attributes accept exactly `^[A-Za-z_][A-Za-z0-9_]*$`. |
| `endpoint` | Text | `is_allowed_endpoint`: an accepted endpoint is a URL with the scheme `https`, or `http` with a loopback host. |

Run each from the repository root, with AddressSanitizer. libFuzzer adds each input it finds to the
first directory it is given, so run from a copy of the seeds: the committed ones stay as they are.

```sh
WORK=$(mktemp -d)
cp -r fuzz/corpus "$WORK/corpus"
cargo +nightly fuzz run parse_reply -- "$WORK/corpus/parse_reply" -max_total_time=300 -print_final_stats=1
cargo +nightly fuzz run text_inputs -- "$WORK/corpus/text_inputs" -max_total_time=300 -print_final_stats=1
cargo +nightly fuzz run html -- "$WORK/corpus/html" -max_total_time=300 -print_final_stats=1
cargo +nightly fuzz run callback_name -- "$WORK/corpus/callback_name" -max_total_time=300 -print_final_stats=1
cargo +nightly fuzz run endpoint -- "$WORK/corpus/endpoint" -max_total_time=300 -print_final_stats=1
```

## Recorded runs

Linux x86_64, rustc 1.102.0-nightly (5f4effd57 2026-11-13), cargo-fuzz 0.13.2, AddressSanitizer,
`-max_total_time=300`.

| Target | Date | Executions | Edges covered | Corpus inputs | Result |
| --- | --- | ---: | ---: | ---: | --- |
| `parse_reply` | 8 December 2026 | 16,841,635 | 1,222 | 1,613 | No crash |
| `text_inputs` | 6 and 7 December 2026 | 15,448,775 | 157 | 50 | No crash |
| `html` | 7 December 2026 | 2,087,876 | 1,083 | 1,645 | No crash |
| `callback_name` | 6 and 7 December 2026 | 3,125,439 | 248 | 28 | No crash |
| `endpoint` | 6 and 7 December 2026 | 1,066,003 | 3,099 | 2,529 | No crash |

These runs follow the first review round, which changed the reply reader, the markup builders, the
idempotency key and two oracles. They replace the runs of 5 and 6 December, which were made before it.

On 8 December the lockfiles moved from `serde_json` 1.0.154 to 1.0.157, which closes
RUSTSEC-2026-0649 and RUSTSEC-2026-0650. `parse_reply` is the one target that calls that crate, and it
was run again on the new version. The other four do not call it, and keep their runs of 6 and 7 December.

Things about these runs:

- `text_inputs`, `callback_name` and `endpoint` ran on the night of 6 December and finished after
  midnight, so they carry both dates. `html` ran on 7 December, after its oracle was corrected.
- The host was carrying other builds on 6 December, with a load average above 100 for part of the
  time. No target wrote a slow-unit artifact.
- The first `html` run of this round stopped on an assertion of the oracle itself: it searched the
  markup for the text `onload=`, and an attribute's value may hold that text inside its quotes. The
  attribute list is the check. The assertion is gone, and the table has the rerun.
- That first run added 5,255 inputs to the committed seed directories, which is why the recipe above
  runs from a copy. They were removed. The seeds are the 109 that were committed.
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
