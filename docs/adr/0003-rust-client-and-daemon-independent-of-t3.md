# A Rust client and daemon, independent of T3 Code

Stead is an independent Rust project. It has two binaries: the `stead` client (TUI and CLI) and the `steady` daemon. Steady runs harnesses, terminals, workflows, schedules, and settings itself. Stead replaces T3 Code for its user instead of acting as a T3 client. It reaches remote **Environments** only over SSH or Tailscale. It takes features and designs from T3 as inspiration but copies none of its code and none of its wire protocol.

## Considered Options

- **A TypeScript and OpenTUI client for T3's server**, vendoring T3's private `contracts` and `client-runtime` packages. This was the first plan. We dropped it because every release would be tied to T3's source, and we still could not change the agent runtime, the workflows, or which harnesses are supported (FreeHand, for example).
- **Running agents inside the client process, with no daemon.** We dropped this because agents and terminals must outlive any client and later sync to desktop and mobile apps. Instead there is a single runtime: `stead` starts a local Steady on first use, the way the tmux server starts.
- **T3 Connect-style relayed remote access.** This is out of scope.

## Consequences

- v1 must replace everything its user runs on T3 today, including the durable workflow engine.
- Importing T3's own data is out of scope.
- The web UI that Steady serves, and its TypeScript client, are the only parts not written in Rust so far ([ADR 0013](0013-steady-serves-an-optional-web-ui-and-sends-web-push.md)). It uses React with shadcn/ui and Tailwind, and later Tauri apps can reuse its components.
