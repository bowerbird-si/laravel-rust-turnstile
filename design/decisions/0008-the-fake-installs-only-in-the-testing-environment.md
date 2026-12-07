# The fake installs only in the testing environment

Date: 2026-12-06

## Context

The fake refused to install in production and nowhere else. A misspelt `APP_ENV` is not
production, and neither are staging or local, so a fake could be installed there and pass every
token.

## Decision

`testing::fake()` installs only when `APP_ENV=testing`. Removing a fake is allowed anywhere.

## Consequences

- A test suite sets `APP_ENV=testing`.
- `the_fake_refuses_to_install_outside_the_testing_environment` covers production, staging, local
  and a misspelt name. In each it checks that nothing was installed, by reading the server's reply
  for the verification.
- The error names the variable and the value it needs.
