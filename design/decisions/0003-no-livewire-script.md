# No Livewire script; markup from builders

Date: 2026-12-04

## Context

The PHP package's Blade component prints every attribute it is given, event handlers and a second
`src` included. With `wire:model` it emits an inline `<script>` that interpolates the model name.

## Decision

The markup comes from `html::Scripts` and `html::Widget`. Each takes a fixed set of attributes; the
attributes the package sets itself cannot be given or replaced; no name appears twice; every value is
escaped; a callback name has to be a plain identifier. No inline script is generated.

## Consequences

- Laravel for Rust has no Livewire runtime, so there is nothing for `wire:model` to bind to.
- `id` is an ordinary attribute here. PHP checks it only because it builds JavaScript names from it;
  the crate enforces that pattern on the callback names instead.
- An application that wants other markup writes its own template and calls the client itself.
- PHP lets an application publish and edit the Blade views. Here the markup is code, so that is a
  difference, listed in the README.
