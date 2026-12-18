# Drive each harness through its native protocol, with ACP as the fallback

Steady talks to a **Harness** through that harness's richest headless protocol. In v1, Claude Code uses stream-json with the control protocol, and pi uses `--mode rpc`. Every other harness uses the Agent Client Protocol (ACP). A small per-harness flavor covers known quirks; in v1 the only flavor is Antigravity's. Generic ACP offers v2 during `initialize` and falls back to v1, because most agents, Antigravity included, speak only v1.

## Considered Options

- **ACP for every harness**, as Toad and Zed do, reaching Claude through `claude-agent-acp`. That would mean one protocol and one adapter. We rejected it because ACP drops what makes Claude worth driving: steering priority, conversation rewind, effort control and the full list of slash commands. Generic ACP v1 also has no steering, fork or rewind.
- **Community Rust SDKs** for Claude and pi (`claude-codes`, `pi-codes`). We rejected them because these protocols are the part most exposed to upstream change, and we need to be able to patch them the same day. We keep our own wire layer in the workspace and use the official `agent-client-protocol` crate for ACP.

## Consequences

- Each native adapter is a large, permanent investment. Native Codex (app-server) and native Copilot (SDK) are on the roadmap, and until they land those harnesses run through ACP.
- Each adapter declares which capabilities it supports, and the live session can narrow them further. Stead hides what a harness can't do and never emulates it. For example, pi Threads get no approval UI and no plan mode.
- Adapters declare the harness versions they've been tested against. Outside that range they warn but still run. Unknown messages are logged, not treated as fatal.
