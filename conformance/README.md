# Conformance

PHP is the oracle. The pinned PHP project in `php/` runs every case in `cases/` through
`ryangjchandler/laravel-cloudflare-turnstile` v3.0.4 (`37f4618ec650521705a4a45cd62f980b235a3f41`) and
writes the results to `fixtures/`. Both the Rust port (`laravel-rust-turnstile`) and the Go port
(`laravel-go-turnstile`) test against these shared fixtures.

| Path | What |
| --- | --- |
| `php/` | Pinned Composer project (`laravel/framework` 13.45.0, `ryangjchandler/laravel-cloudflare-turnstile` 3.0.4, Orchestra Testbench 11, PHPUnit 13) with `tests/GenerateTest.php` and `assemble.php`. |
| `cases/` | Structured case inputs (`client.json`, `facade.json`, `fake.json`, `siteverify.json`, `translations.json`, `validation.json`, `views.json`), each case with a unique `id` and shared `ability`. |
| `fixtures/` | Generated PHP outputs plus `manifest.json` (`format_version: 1`). Never edit generated files by hand. |
| `fixtures/differences.json` | Hand-maintained list of deliberate differences shared by both ports. |
| `generate.sh` | Single deterministic regeneration command referenced by `parity.toml`. |

## Fixture count

`[fixtures] count` in `parity.toml` is the total number of cases across the seven generated group
files (`client.json`, `facade.json`, `fake.json`, `siteverify.json`, `translations.json`,
`validation.json`, and `views.json`), matching `case_count` in `fixtures/manifest.json` (146).

## Regenerate and check

```sh
scripts/kit parity regenerate
scripts/kit parity check
```

No fixture case contacts the network: every HTTP exchange is scripted in `ScriptedHttp` and every
secret is a Cloudflare documented test key. Test runners must report the failing case `id` on failure.
