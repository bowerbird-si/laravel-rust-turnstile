# Fuzzing

The five `cargo-fuzz` targets are in `fuzz/`, outside the package workspace and the crate archive.
There is one for every parser of untrusted input, and each has a seed corpus committed in
`fuzz/corpus/<target>/`.

| Target | Input | What it checks |
| --- | --- | --- |
| `parse_reply` | A status (two bytes) and a reply body | `SiteverifyResponse::parse`. A reply is read only from status 200, within the size cap, as one JSON object whose `success` is a boolean. A pass matches an independent reading of the same body, and every code comes back as it was sent. |
| `text_inputs` | Text | The token, the idempotency key and both keys: each is accepted exactly when it is 1 to its limit in bytes of printable ASCII, and a token reads back unchanged. |
| `html` | A builder, then attribute lines | `html::Scripts` and `html::Widget`. The markup is one tag; every attribute is on the element's list; no name appears twice; an attribute the builder accepted is on the tag with exactly the value given; a raw value holds no quote and no angle bracket; a callback name is an identifier. |
| `callback_name` | Text | `Scripts::onload` and the widget's callback attributes accept exactly `^[A-Za-z_][A-Za-z0-9_]*$`. |
| `endpoint` | Text | `is_allowed_endpoint`: an accepted endpoint is a URL with the scheme `https`, or `http` with a loopback host. |

Run each from the repository root, with AddressSanitizer. Give a second, empty corpus directory:
libFuzzer writes each new input to the last directory it is given, so the committed seeds stay as
they are.

```sh
OUT=$(mktemp -d)
cargo +nightly fuzz run parse_reply -- fuzz/corpus/parse_reply "$OUT" -max_total_time=300 -print_final_stats=1
cargo +nightly fuzz run text_inputs -- fuzz/corpus/text_inputs "$OUT" -max_total_time=300 -print_final_stats=1
cargo +nightly fuzz run html -- fuzz/corpus/html "$OUT" -max_total_time=300 -print_final_stats=1
cargo +nightly fuzz run callback_name -- fuzz/corpus/callback_name "$OUT" -max_total_time=300 -print_final_stats=1
cargo +nightly fuzz run endpoint -- fuzz/corpus/endpoint "$OUT" -max_total_time=300 -print_final_stats=1
```

## Recorded runs

Linux x86_64, rustc 1.102.0-nightly (5f4effd57 2026-11-13), cargo-fuzz 0.13.2, AddressSanitizer,
`-max_total_time=300`.

| Target | Date | Executions | Edges covered | Corpus inputs | Result |
| --- | --- | ---: | ---: | ---: | --- |
| `parse_reply` | 5 December 2026 | 8,565,121 | 1,174 | 1,459 | No crash |
| `text_inputs` | 5 December 2026 | 20,926,687 | 133 | 32 | No crash |
| `html` | 5 December 2026 | 699,189 | 941 | 988 | No crash |
| `callback_name` | 5 December 2026 | 3,930,332 | 257 | 29 | No crash |
| `endpoint` | 6 December 2026 | 370,808 | 3,391 | 2,063 | No crash |

Three things about these runs:

- The host was carrying other builds during part of the 5 December run, with a load average above
  100. `html` wrote one slow-unit artifact, a 321-byte input. Run alone on the idle machine it took
  0 ms, so it says nothing about the input.
- The first `endpoint` run, on 5 December, stopped at 1,843,335 executions when the machine was
  rebooted, and had found nothing. The table has the full run from the next day.
- On the machine that ran these, the unversioned `nightly` toolchain is a partial install, so the
  dated one was used in its place.

## What the oracles cannot see

- `parse_reply` reads the body with a parser that keeps the last of repeated keys, so it cannot
  cross-check the rule against repeated keys. Unit tests cover that rule with specific inputs.
- `endpoint` shares the URL parser with the rule it checks. It checks the rule and guards against
  crashes, not the parser.
- The first versions of the `html` oracle were wrong three times: it read to the last `>` of the
  tag, cut one character too many, and asserted an escaped value for angle brackets after decoding
  it. None of those was a fault in the package. When a target fails, read which assertion failed
  before changing the code.
