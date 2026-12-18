# Our own wire protocol, Rust and TypeScript clients held to shared fixtures, and device-key pairing

**Steady** speaks one protocol of our own, defined in Rust, rather than an RPC framework:

- It is serde enums with request ids and server-pushed streams.
- Frames are length-prefixed on the Unix socket and over the SSH bridge, and use WebSocket over TCP.
- Control messages are JSON, and **Terminal** bytes go in binary frames.

Streams resume from durable application cursors, falling back to a snapshot, because transport replay buffers would not survive Steady re-executing itself. From v1, clients and Steady instances agree on a major version plus capability flags, rather than requiring an exact version match, so a lagging phone or a remote Steady you don't upgrade keeps working. Before v1 the protocol is major 0 and changes freely, so client and Steady builds must match exactly, and Steady's refusal names the side to upgrade. Major 1 is declared at the M5 switch-off ([v1 spec: protocol and Thread log](https://github.com/soodoh/stead/issues/92)).

The protocol has two clients. `stead` uses the Rust client crate. The web UI that Steady serves ([ADR 0013](0013-steady-serves-an-optional-web-ui-and-sends-web-push.md)) uses a TypeScript client whose types are generated from the Rust serde types. A later Tauri app may use either: it decides for itself whether to keep Channels over the Rust crate or reuse the TypeScript client. Both clients must pass the same conformance fixtures: recorded frame exchanges for resume, deduplication, version negotiation and the auth handshake. A browser speaks `wss://` to Steady directly.

Network **Routes** authenticate only through pairing. You mint a one-time code from a client Steady already trusts. The new **Device** registers an Ed25519 public key with that code, then signs a fresh challenge, bound to the **Environment** id, in the first frame of every connection, so no credential ever travels in a URL. A browser keeps its key as a non-extractable WebCrypto key in IndexedDB. The Unix socket (peer uid) and SSH (your login) need no pairing. TLS is left to a fronting proxy such as Traefik or `tailscale serve`.

## Considered Options

- **Rust-only clients, with the browser client compiled to WebAssembly or confined to a Tauri webview fed through Channels.** This was the first decision: it kept the connection logic in one place. We dropped it when the phone client became a web UI. WebAssembly is no faster for this traffic: frames are JSON, which the browser parses natively, and every message would cross the WebAssembly–JS boundary twice on its way to React. It also adds bundle size and a cold-start compile. Signing has to use WebCrypto in JS anyway. The duplicated logic is a few hundred lines, and the shared fixtures keep the two clients honest.
- **jsonrpsee, connectrpc or tonic/gRPC-Web.** None has a resume model, and all are pre-1.0 or need an h2c backend behind Traefik. A browser client doesn't change this: our JSON frames are already browser-safe.
- **Query-string auth tickets for the browser's WebSocket.** These would put a credential in URLs and proxy logs; signing the challenge in the first frame needs neither.
- **T3-style DPoP sessions with bearer access tokens.** The proof binds the URL and scheme, so it breaks behind proxies that rewrite them; T3 needs a `t3code-proto` middleware for this today. It also adds a refresh cycle and stealable tokens.
- **Tailscale identity** (Serve headers or LocalAPI `whois`). Tagged devices carry no identity. Behind Traefik, Steady sees Traefik's address. On the owner's work Mac, traffic can arrive through a GOST relay from the homelab, so Steady would identify the wrong node. It may come later as an optional auto-pair, never as the only check.
- **An exact version match, as Zed and VS Code require.** After v1, this conflicts with surviving a Steady upgrade and with clients that update on their own schedule. Before v1 we accept it, because capability-gating every change to a protocol still being built costs more than upgrading both sides together.

## Consequences

- The Rust client must implement HTTP CONNECT itself to honour `HTTPS_PROXY` and `NO_PROXY` on WebSocket Routes; a Route can override this.
- Because the session isn't bound to the TLS channel, `stead` refuses `ws://` Routes except to loopback and tailnet addresses. Browsers need `wss://` anyway, because the web UI runs in a secure context.
- Browsers don't apply CORS to WebSockets, so Steady accepts browser connections only from origins in `[web] allowed_origins` (by default, its own).
- Mutating requests carry client request ids that Steady deduplicates, because a client can't tell whether a request sent just before a reconnect was applied.
- A protocol change isn't done until both clients pass its fixtures.
- Until v1, `stead` and every Steady it connects to, including docker-host's, are upgraded together. A Steady that re-executes itself into a new build refuses clients still on the old one until they upgrade.
