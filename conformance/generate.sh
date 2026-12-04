#!/usr/bin/env sh
# Regenerates conformance/fixtures from ryangjchandler/laravel-cloudflare-turnstile itself.
# Run through `scripts/kit parity regenerate`, which uses the PHP image pinned in parity.toml.
set -eu
cd "$(dirname "$0")/php"
composer install --no-interaction --no-progress --quiet
vendor/bin/phpunit --do-not-record-test-run-history
php assemble.php
