# Our own wire protocol, Rust-only clients, and device-key pairing

Every client of **Steady** (`stead`, and later the Tauri desktop and mobile apps) holds its connection in Rust through the permissive client-protocol crate. The apps' webviews never touch the wire; they get data through Tauri Channels. That frees the protocol from browser limits, so it is our own message set rather than an RPC framework:

- It is serde enums with request ids and server-pushed streams.
- Frames are length-prefixed on the Unix socket and over the SSH bridge, and use WebSocket over TCP.
- Control messages are JSON, and **Terminal** bytes go in binary frames.

Streams resume from durable application cursors, falling back to a snapshot, because transport replay buffers would not survive Steady re-executing itself. Clients and Steady instances agree on a major version plus capability flags, rather than requiring an exact version match, so a lagging phone app or a remote Steady you don't upgrade keeps working.

Network **Routes** authenticate only through pairing. You mint a one-time code from a client Steady already trusts. The new **Device** registers an Ed25519 public key with that code, then signs a fresh challenge, bound to the **Environment** id, on every connection. The Unix socket (peer uid) and SSH (your login) need no pairing. TLS is left to a fronting proxy such as Traefik or `tailscale serve`.

## Considered Options

- **jsonrpsee, connectrpc or tonic/gRPC-Web.** These were mainly attractive for browser clients, which we no longer have. None has a resume model, and all are pre-1.0 or need an h2c backend behind Traefik.
- **The webview speaking `wss://` to Steady directly.** This would force query-string auth tickets, WebCrypto keys and a browser-safe codec, and would mean writing a second client.
- **T3-style DPoP sessions with bearer access tokens.** The proof binds the URL and scheme, so it breaks behind proxies that rewrite them; T3 needs a `t3code-proto` middleware for this today. It also adds a refresh cycle and stealable tokens.
- **Tailscale identity** (Serve headers or LocalAPI `whois`). Tagged devices carry no identity. Behind Traefik, Steady sees Traefik's address. On the owner's work Mac, traffic can arrive through a GOST relay from the homelab, so Steady would identify the wrong node. It may come later as an optional auto-pair, never as the only check.
- **An exact version match, as Zed and VS Code require.** This conflicts with surviving a Steady upgrade and with clients that update on their own schedule.

## Consequences

- The client must implement HTTP CONNECT itself to honour `HTTPS_PROXY` and `NO_PROXY` on WebSocket Routes; a Route can override this.
- Because the session isn't bound to the TLS channel, `stead` refuses `ws://` Routes except to loopback and tailnet addresses.
- Mutating requests carry client request ids that Steady deduplicates, because a client can't tell whether a request sent just before a reconnect was applied.
