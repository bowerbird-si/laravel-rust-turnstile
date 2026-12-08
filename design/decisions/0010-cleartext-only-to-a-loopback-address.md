# Cleartext only to a loopback address

Date: 2026-12-08

## Context

[0005](0005-the-endpoint-rule-reads-the-url.md) accepts `http` to `localhost` by name as well as to
a loopback IP address. The HTTP client leaves the resolution of a name to the system. A wrong entry
in the system's hosts file or resolver would then send the secret key over cleartext to a machine
that is not the local one, while the setting reads as safe. The security review before the first
release named it.

## Decision

For `http`, the host has to be a loopback IP address: `127.0.0.1`, any address of the `127.0.0.0/8`
block, or `::1`. A name is accepted for `http` no longer. `https` is accepted anywhere, as before.
This narrows [0005](0005-the-endpoint-rule-reads-the-url.md); the rest of it stands.

## Consequences

- The secret key cannot leave the machine in clear because of a name that resolves elsewhere.
- A local test server is written as `http://127.0.0.1:port`, which is what the tests and the guides
  already use. `http://localhost:port` is refused at boot, and the error names the setting.
- The exemption from the environment's proxy settings stays with `http` on loopback. An `https`
  loopback endpoint follows those settings like any other.
