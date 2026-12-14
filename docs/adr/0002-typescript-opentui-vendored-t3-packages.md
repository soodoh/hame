# TypeScript on Bun with OpenTUI, vendoring T3's client packages

t3-tui is written in TypeScript, runs on Bun, and renders with OpenTUI. It consumes T3's `packages/contracts` (the RPC and event schemas) and `packages/client-runtime` (per-Environment connection supervision, auth renewal, shell/thread subscriptions, cached projections) by vendoring T3's source pinned to the T3 release the user runs. t3-tui's own code is the rendering layer plus a Bun platform layer (storage, credentials, lifecycle signals), the same seam T3's web, desktop, and React Native mobile apps fill.

We rejected Rust or Go: they would mean re-implementing the Effect RPC wire protocol (~250 methods) and all connection, retry, and projection logic, then keeping it in lockstep with T3 by hand. Those packages are `private` (not on npm), so vendoring is the only way to reuse them; the cost is tracking T3's source across releases.

## Consequences

- t3-tui targets one pinned T3 release at a time; upgrading T3 means bumping the vendored source.
- Bun must run `client-runtime` and its dependencies (Effect, WebSocket transport); this is unverified at the time of writing.
