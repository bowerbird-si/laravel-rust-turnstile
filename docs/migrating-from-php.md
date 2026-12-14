# Migrating from PHP

This page lists each ryangjchandler/laravel-cloudflare-turnstile call and its Rust equivalent, for code moving from PHP.

## Configuration

| PHP | Rust |
| --- | --- |
| `config('services.turnstile.key')`, `env('TURNSTILE_SITE_KEY')` | `TURNSTILE_SITE_KEY` |
| `config('services.turnstile.secret')`, `env('TURNSTILE_SECRET_KEY')` | `TURNSTILE_SECRET_KEY` |
| `'turnstile' => [...]` in `config/services.php` | Nothing: the provider reads the environment ([Configuration](configuration.md)) |

## Validation

| PHP | Rust |
| --- | --- |
| `new Turnstile` in the rules array | `Turnstile::new()` in `#[validate(...)]` |
| `['required', new Turnstile]` | `Turnstile::new()`: the rule is implicit. `required` is optional, and gives a missing token its own message |
| `__('cloudflare-turnstile::errors.invalid-input-response')` | `Messages::en().invalid_input_response`, or `Messages::for_locale(Locale::Ar)` |
| `php artisan vendor:publish` for the translations | `TURNSTILE_LOCALE`, or a `Messages` value on the rule or in the config |

## The client

| PHP | Rust |
| --- | --- |
| `Turnstile::siteverify($token)` (the facade) | `client.siteverify(token).await` on a resolved `TurnstileClient` |
| `app(ClientInterface::class)` | `laravel::resolve::<TurnstileClient>().await?` |
| `$response->success` | `response.is_success()` |
| `$response->errorCodes` | `response.error_codes()` |
| `Turnstile::dummy()`, `ClientInterface::RESPONSE_DUMMY_TOKEN` | `DUMMY_TOKEN` |

## Views

The [optional Oxblade integration](the-widget.md#blade-with-oxblade) provides
`<x-turnstile />` and `<x-turnstile.scripts />`. The table shows the default MiniJinja equivalents.

| PHP | Rust |
| --- | --- |
| `<x-turnstile.scripts />` | `{{ turnstile_scripts() }}` |
| `<x-turnstile.scripts nonce="…" />` | `{{ turnstile_scripts(nonce="…") }}` |
| `<x-turnstile />` | `{{ turnstile_widget() }}` |
| `<x-turnstile data-theme="dark" class="extra" />` | `{{ turnstile_widget(data_theme="dark", class="extra") }}` |
| `<x-turnstile wire:model="captcha" />` | No equivalent: there is no Livewire support |
| `php artisan vendor:publish` for the views | Write your own markup in the template ([The widget](the-widget.md#other-markup)) |

## Testing

| PHP | Rust |
| --- | --- |
| `Turnstile::fake()` | `testing::fake().await?` |
| `Turnstile::fake()->fail()` | `testing::fake().await?.fail()` |
| `Turnstile::fake()->expired()` | `testing::fake().await?.expired()` |

Behaviour that changed on the way, such as the implicit rule, the stricter reading of Cloudflare's reply and
the attributes the templates accept, is listed in the README's
[differences from PHP](https://github.com/bowerbird-si/laravel-rust-turnstile#differences-from-php).
