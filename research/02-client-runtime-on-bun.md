# Running `@t3tools/client-runtime` on Bun

Research against T3 Code `v0.1.16` (`/tmp/t3code-research/repo`) and Bun `1.4.5`.

## Answer

**Yes.** T3 Code's `@t3tools/client-runtime` runs natively on Bun `1.4.5` with zero transpilation or browser shims and can supervise multiple Environments over WebSocket + Effect RPC out of the box.

- **Platform seam**: Core runtime modules (`connection/`, `rpc/`, `authorization/`, `platform/`, `state/`) contain **zero browser globals** (the only `document` references in `client-runtime` are in mobile device-mirror viewers `device/duoViewer.ts` and `device/stream.ts`). A Bun Client must provide ~14 Effect `Context.Service` implementations (mostly thin wrappers over `ConnectionCatalogDocument` JSON storage, `globalThis.fetch`, `Socket.WebSocketConstructor`, WebCrypto P-256 DPoP signing, `Connectivity`, `ConnectionWakeups`, `ClientPresentation`, and stubbed `CloudSession`/`SshEnvironmentGateway`/`PlatformConnectionSource` for v1).
- **WebSocket & RPC transport**: Works natively on Bun. `Socket.layerWebSocketConstructorGlobal` works for the default ticket-based upgrade (`?wsTicket=...&dpop=...`), while enabling `directWebSocketHeaders: true` (for Bearer routes) requires a 10-line Bun `Socket.WebSocketConstructor` because Effect 4.2.0's `layerWebSocketConstructorGlobal` rejects `{ headers }` options objects.
- **Pairing & local discovery**: Loopback never skips auth. Local discovery reads `~/.t3/userdata/server-runtime.json` (or `$T3CODE_HOME`), checks PID liveness, and probes `GET /.well-known/t3/environment` (default port `3773`). `t3 pair` mints a 5-minute one-time token; `ConnectionOnboarding.registerPairing` exchanges it at `POST /oauth/token` for an auto-renewing **DPoP** session (1h token TTL, 30d rolling inactivity window) whenever a P-256 `ManagedRelayDpopSigner` is provided and the server advertises `accessTokenRenewal`, falling back to a 30-day non-renewing Bearer token otherwise.
- **Subscriptions & store layer**: `client-runtime` exposes reactive state via Effect's framework-agnostic `effect/reactivity` (`Atom`, `AtomRegistry`, `AsyncResult`) — no React dependency. `apps/web` only uses `@effect/atom-react` to read those atoms in React and Zustand for pure client-local UI state.
- **Terminal RPC**: Full PTY lifecycle (`terminal.open`, `terminal.attach`, `terminal.observe`, `terminal.write`, `terminal.resize`, `terminal.clear`, `terminal.close`, `subscribeTerminalMetadata`) plus `createTerminalEnvironmentAtoms` / `createTerminalSession` handle 512 KiB scrollback replay, incremental reconnect cursors, ANSI sequence-state-safe trimming, UTF-8 text (or latin1 `binary: true` input), and multi-viewer grid negotiation.
- **Vendoring surprise**: Core `client-runtime` imports **`@t3tools/shared`** in addition to `@t3tools/contracts` (and a few top-level helper files import `@t3tools/provider-*`, `@t3tools/source-control-*`, etc.) on **Effect `4.2.0`**.
- **Proof**: Verified live on Bun `1.4.5` against the running local v0.1.16 Environment (`02-bun-connection-proof.ts`) in both DPoP (`Socket.layerWebSocketConstructorGlobal`) and Bearer (`directWebSocketHeaders: true` + Bun `{ headers }`) modes, listing 6 projects and 239 threads and revoking all temporary credentials afterward.

---

## 1. The Platform Seam

All platform dependencies in `@t3tools/client-runtime` are modeled as Effect `Context.Service` (required) or `Context.Reference` (optional with default) tags.

### Required vs. Optional Services

| Layer / Module | Service / Reference | Required? | Purpose | Source Citation |
| --- | --- | --- | --- | --- |
| `platform/persistence.ts` | `Persistence.ConnectionTargetStore` | Required | Lists saved targets, disabled, removed, and pinned `EnvironmentId`s | `packages/client-runtime/src/platform/persistence.ts:54-63` |
| `platform/persistence.ts` | `Persistence.ConnectionRegistrationStore` | Required | Registers/updates/removes Environment routes, enable/pin flags | `packages/client-runtime/src/platform/persistence.ts:65-97` |
| `platform/persistence.ts` | `Persistence.EnvironmentCacheStore` | Required by shell/thread atoms | Persists cached shell snapshots, thread snapshots, `ServerConfig`, VCS refs | `packages/client-runtime/src/platform/persistence.ts:99-161` |
| `platform/persistence.ts` | `Persistence.EnvironmentOwnedDataCleanup` | Optional (`Context.Reference`, default no-op) | Clears client-owned drafts/outbox when an Environment is removed | `packages/client-runtime/src/platform/persistence.ts:163-169` |
| `platform/source.ts` | `PlatformConnectionSource` | Required by `Connection.layerWithOptions` | Stream of platform-managed local registrations (primary + desktop-local backends) | `packages/client-runtime/src/platform/source.ts:6-14`, `connection/layer.ts:218` |
| `platform/threadTriageOutboxStore.ts` | `ThreadTriageOutboxStore` | Optional (`Context.Reference`) | Offline triage outbox persistence | `packages/client-runtime/src/platform/threadTriageOutboxStore.ts:90` |
| `connection/credentialStore.ts` | `ConnectionCredentialStore` | Required | Gets/puts/removes `ConnectionCredential` (`Bearer` / `Dpop` / `Ssh`) by `connectionId` | `packages/client-runtime/src/connection/credentialStore.ts:9-21` |
| `connection/profileStore.ts` | `ConnectionProfileStore` | Required | Gets/puts/removes `ConnectionProfile` (`httpBaseUrl`, `wsBaseUrl`, `label`) by `connectionId` | `packages/client-runtime/src/connection/profileStore.ts:8-17` |
| `connection/connectivity.ts` | `Connectivity` | Required | Current `NetworkStatus` (`online`/`offline`/`unknown`) + `changes` stream | `packages/client-runtime/src/connection/connectivity.ts:8-14` |
| `connection/wakeups.ts` | `ConnectionWakeups` | Required | Lifecycle wakeup stream (`application-active`, `application-focused`, `credentials-changed`, `network-changed`) | `packages/client-runtime/src/connection/wakeups.ts:5-50` |
| `authorization/tokenStore.ts` | `RemoteDpopAccessTokenStore` | Required by `RemoteEnvironmentAuthorization` | Stores T3 Connect relay DPoP access tokens per `EnvironmentId` | `packages/client-runtime/src/authorization/tokenStore.ts:22-31`, `authorization/service.ts:196` |
| `platform/capabilities.ts` | `ClientCapabilities.ClientPresentation` | Required | Client metadata (`label`, `deviceType`, `os`, `surface`, `appVersion`) sent on pairing & WS upgrade | `packages/client-runtime/src/platform/capabilities.ts:56-61`, `authorization/service.ts:195` |
| `platform/capabilities.ts` | `ClientCapabilities.CloudSession` | Required by `RemoteEnvironmentAuthorization` | T3 Connect identity + Clerk token (stubbable when T3 Connect is out of scope) | `packages/client-runtime/src/platform/capabilities.ts:30-36`, `authorization/service.ts:193` |
| `platform/capabilities.ts` | `ClientCapabilities.RelayDeviceIdentity` | Required by `RemoteEnvironmentAuthorization` | Optional device ID for T3 Connect awareness (`Effect.succeedNone` in web & nitro) | `packages/client-runtime/src/platform/capabilities.ts:38-43`, `authorization/service.ts:194` |
| `platform/capabilities.ts` | `ClientCapabilities.PrimaryEnvironmentAuth` | Required by `ConnectionResolver` | Optional bearer token for desktop-managed primary Environment (`Effect.succeedNone` on mobile/Bun) | `packages/client-runtime/src/platform/capabilities.ts:63-68` |
| `platform/capabilities.ts` | `ClientCapabilities.SshEnvironmentGateway` | Required by `ConnectionResolver` / `Onboarding` | Desktop SSH provisioning/tunnel gateway (stubbed with `ConnectionBlockedError("unsupported")` on non-desktop) | `packages/client-runtime/src/platform/capabilities.ts:70-97` |
| `platform/capabilities.ts` | `ClientCapabilities.AnalyticsDevice` | Optional (`Context.Reference`, default `succeedNone`) | Per-device analytics UUID | `packages/client-runtime/src/platform/capabilities.ts:50-54` |
| `relay/managedRelay.ts` | `ManagedRelayDpopSigner` | Required by `RemoteEnvironmentAuthorization`; optional in `Onboarding` | P-256 ES256 DPoP key & proof signer (used for **both** T3 Connect and direct key-bound pairing renewal!) | `packages/client-runtime/src/relay/managedRelay.ts:363-371`, `authorization/service.ts:191`, `connection/onboarding.ts:192-222` |
| `relay/managedRelay.ts` | `ManagedRelayClient` | Required by `RemoteEnvironmentAuthorization` & `RelayEnvironmentDiscovery` | Relay HTTP client; built cleanly with `ManagedRelay.layer({ relayUrl: "http://relay.invalid", ... })` when unused | `packages/client-runtime/src/relay/managedRelay.ts:403-460,1210` |
| `effect/http` & `effect/socket` | `HttpClient.HttpClient` + `Socket.WebSocketConstructor` | Required | Provided via `layerRemoteHttpClient(fetch)` and a WebSocket constructor layer | `packages/client-runtime/src/rpc/http.ts:95-101`, `rpc/session.ts:314` |
| `state/queryPersistence.ts` | `EnvironmentQueryStore` | Optional (`Context.Reference`) | Offline query cache | `packages/client-runtime/src/state/queryPersistence.ts:7` |
| `connection/pullRequestRoutingPermissions.ts` | `PullRequestRoutingPermissions` | Optional (`Context.Reference`) | Persisted PR routing permission grants | `packages/client-runtime/src/connection/pullRequestRoutingPermissions.ts:90` |

### How Web, Desktop, Mobile, and Mobile-Nitro Implement the Seam

- **Web (`apps/web/src/connection/platform.ts`, `storage.ts`, `runtime.ts`, `apps/web/src/lib/runtime.ts`)**:
  - **Storage**: Single IndexedDB database `t3code:connection-runtime` storing a `ConnectionCatalogDocument` (`packages/client-runtime/src/platform/storageDocument.ts:20-38`) plus object stores for `shell`, `thread`, `server-config`, `vcs-refs`, `query` (`apps/web/src/connection/storage.ts:52-70,1194-1203`). Pure helpers (`registerConnectionInCatalog`, `setRoutesInCatalog`, `removeConnectionFromCatalog`, etc. in `platform/storageDocument.ts:111-267`) implement all catalog mutations.
  - **DPoP**: `DpopProof.layerSigner` over a WebCrypto P-256 key stored in IndexedDB (`apps/web/src/cloud/dpop.ts:25-120`).
  - **Connectivity & Wakeups**: `navigator.onLine` + `online`/`offline` events; `document.visibilitychange`, `window.focus`, `navigator.connection.change`, and relay account changes (`apps/web/src/connection/platform.ts:69-171`).
  - **PlatformConnectionSource**: Polls `readPrimaryEnvironmentTarget()` (window origin or desktop bootstrap) every 3s (`apps/web/src/connection/platform.ts:504-521,706-871`).
  - **Transport**: `layerRemoteHttpClient(globalThis.fetch)` + `Socket.layerWebSocketConstructorGlobal` (`apps/web/src/lib/runtime.ts:24,69`).
- **Desktop (`apps/web` renderer + `apps/desktop` main process)**:
  - Runs the same web renderer, switching behavior when `window.desktopBridge` is defined:
    - **Catalog & Credentials**: Redirects `ConnectionCatalogDocument` reads/writes over Electron IPC (`bridge.getConnectionCatalog` / `bridge.setConnectionCatalog`, `apps/web/src/connection/storage.ts:543-568`) to `DesktopConnectionCatalogStore`, which encrypts the catalog via Electron `safeStorage` (`apps/desktop/src/app/DesktopConnectionCatalogStore.ts:33-54`).
    - **Primary & Secondary Local Backends**: `PrimaryEnvironmentAuth` reads desktop primary bearer token (`apps/web/src/connection/platform.ts:441-452`); `PlatformConnectionSource` also bootstraps secondary desktop-local backends (e.g. WSL) (`apps/web/src/connection/platform.ts:523-570`).
    - **SSH**: Implements `SshEnvironmentGateway` via `bridge.ensureSshEnvironment` / `fetchSshEnvironmentDescriptor` / `bootstrapSshBearerSession` (`apps/web/src/connection/platform.ts:216-386,453-492`).
- **Mobile (`apps/mobile/src/connection/`) & Mobile-Nitro (`apps/mobile-nitro/src/connection/`)**:
  - **Storage**: `ConnectionCatalogDocument` backed by secure keychain/SQLite (`apps/mobile/src/connection/storage.ts:48-196`, `apps/mobile/src/persistence/layer.ts:1-18`).
  - **Capabilities**: `PrimaryEnvironmentAuth.bearerToken = Effect.succeedNone`, `SshEnvironmentGateway` fails with `ConnectionBlockedError({ reason: "unsupported" })`, `PlatformConnectionSource.registrations = Stream.empty` (`apps/mobile/src/connection/platform.ts:107-176`, `apps/mobile-nitro/src/connection/platform.ts:171-212`).
  - **Connectivity & Wakeups**: `expo-network` / native `NetworkPath` + `AppState` background/foreground transitions (`apps/mobile/src/connection/platform.ts:30-69`, `apps/mobile-nitro/src/connection/platform.ts:44-128`).
  - **Transport**: `apps/mobile` uses `Socket.layerWebSocketConstructorGlobal` on non-iOS and a custom native WS bridge on iOS (`apps/mobile/src/native/nativeWebSocket.ts:1-3`); `apps/mobile-nitro` enables `directWebSocketHeaders: true` with a native header-capable WebSocket constructor (`apps/mobile-nitro/src/connection/runtime.ts:173`, `apps/mobile-nitro/src/platform/webSocket.ts:10-44`).

### What a Bun Platform Implementation Needs for t3-tui v1

1. **Catalog + Credentials + Profiles (`ConnectionTargetStore`, `ConnectionRegistrationStore`, `ConnectionProfileStore`, `ConnectionCredentialStore`, `RemoteDpopAccessTokenStore`)**: Backed by `ConnectionCatalogDocument` JSON stored atomically in a `0600` file in XDG state dir (matching the map's decision; split non-secret targets/profiles from credentials if desired, or store the whole catalog at `0600` using `platform/storageDocument.ts` helpers).
2. **Cache (`EnvironmentCacheStore`)**: Either no-op stubs (always returning `Option.none()` / `Effect.void` if offline cache is not persisted in v1) or SQLite (`bun:sqlite`) / XDG cache files using `StoredOrchestrationShellSnapshot` / `StoredOrchestrationThreadSnapshot` (`packages/client-runtime/src/platform/orchestrationCache.ts:31-47`).
3. **DPoP Signer (`ManagedRelayDpopSigner`)**: Implement with `DpopProof.layerSigner` (`packages/client-runtime/src/relay/dpopProof.ts:70-115`) + Bun's `crypto.subtle` P-256 keypair persisted as JWK in the `0600` state directory, provided with `Digest.layerWebCrypto` and `SecureRandom.layerWebCrypto`. **Strongly recommended even without T3 Connect**: it enables automatic 1h token renewal for direct `t3 pair` connections (30-day rolling inactivity window instead of hard 30-day expiry).
4. **Relay Client (`ManagedRelayClient`) + `CloudSession` + `RelayDeviceIdentity`**: Required by `RemoteEnvironmentAuthorization` even when T3 Connect is out of scope. Wire `ManagedRelay.layer({ relayUrl: "http://relay.invalid", clientId: "t3code-desktop" })`, `CloudSession` with `identity: Effect.succeedNone` / `clerkToken: Effect.fail(ConnectionBlockedError("authentication"))`, and `RelayDeviceIdentity` with `deviceId: Effect.succeedNone`.
5. **Other Capabilities**:
   - `ClientPresentation`: `{ label: "t3-tui", deviceType: "desktop", os: process.platform, appVersion }` (`packages/contracts/src/auth.ts:209-229`).
   - `PrimaryEnvironmentAuth`: `{ bearerToken: Effect.succeedNone }`.
   - `SshEnvironmentGateway`: reject `provision`/`prepare` with `ConnectionBlockedError({ reason: "unsupported" })`, `disconnect: () => Effect.void`.
   - `PlatformConnectionSource`: `{ registrations: Stream.empty }` (local Environment is paired and saved like any other `BearerConnectionTarget` / `DpopConnectionCredential`, since t3-tui does not supervise a server or share a desktop bootstrap secret).
6. **Connectivity & Wakeups**:
   - `Connectivity`: `{ status: Effect.succeed("online"), changes: Stream.empty }` (or optional periodic/SIGUSR1 reachability signals).
   - `ConnectionWakeups`: Emit `"application-active"` on terminal focus-in (`CSI I` when DECSET 1004 focus reporting is enabled) or `SIGCONT` (after `Ctrl+Z` suspend/resume), plus `"network-changed"` on manual retry keybind.
7. **Snapshot Loaders** (if using `state/shell` & `state/threads`): Merge `ShellSnapshotLoader.layer`, `BoundedThreadSnapshotLoader.layer`, `ThreadHistoryController.layer`, `PullRequestDiffLoader.layer` (`apps/web/src/connection/runtime.ts:40-45`).

### Vendoring Footprint Finding

ADR 0002 mentions vendoring `packages/contracts` and `packages/client-runtime`, and `packages/client-runtime/package.json:806-829` lists 14 `workspace:*` dependencies. Auditing actual imports shows:
- All core modules (`connection/`, `rpc/`, `authorization/`, `platform/`, `environment/`, `relay/`, `errors/`, `state/`, `work-log/`, `operations/`) depend **only** on `@t3tools/contracts` and **`@t3tools/shared`** (specifically ~18 subpaths such as `socketFrameParts`, `remote`, `dpopCommon`, `oauthScope`, `hostClassification`, `keybindings`, `KeyedLock`, `orchestrationV2BoundedSnapshot`, `relayTracing`, etc.).
- Only 7 top-level helper files (`providerClients.ts`, `sourceControlClients.ts`, `threadPullRequests.ts`, `issueLinks.ts`, `secretRequest.ts`, `pullRequestLinkInput.ts`, `changeRequestLinks.ts`) import `@t3tools/provider-*`, `@t3tools/source-control-*`, `@t3tools/issue-tracker-linear`, or `@t3tools/secret-provider-definitions`.
- Both `contracts` and `client-runtime` run on **Effect `4.2.0`** (`pnpm-workspace.yaml:79`). T3 patches `effect@4.2.0` (`patches/effect@4.2.0.patch`), but that patch touches only server-side `effect/ai/Mcp*` modules, so unpatched `effect@4.2.0` suffices for t3-tui.

---

## 2. WebSocket and RPC Transport on Bun

### Browser Globals Audit

Searching `packages/client-runtime/src/` (non-test files) for `window`, `document`, `navigator`, `localStorage`, `sessionStorage`, `indexedDB`, `BroadcastChannel`, `HTMLElement`, `EventSource`:
- **Zero occurrences** in `connection/`, `rpc/`, `authorization/`, `platform/`, `environment/`, `relay/`, `errors/`, `state/`, `work-log/`, `operations/`.
- Only `src/device/duoViewer.ts:64,475` (`document.createElement("canvas")`) and `src/device/stream.ts:964,970` (`document.createElement("video")`) touch DOM globals — mobile device-mirroring modules unused by t3-tui.
- HTTP uses `layerRemoteHttpClient(globalThis.fetch)` (`packages/client-runtime/src/rpc/http.ts:95-101`), which wraps Effect's `FetchHttpClient.layer` + `HttpObservability.layer` and works directly with Bun's `globalThis.fetch`.

### WebSocket Protocol & Bun Compatibility

`RpcSessionFactory` (`packages/client-runtime/src/rpc/session.ts:311-555`) builds an Effect RPC client (`RpcClient.make(WsRpcClientGroup)`, `RpcSerialization.layerJson`) over `Socket.layerWebSocket`:
- Appends query params `frameParts=1` and `ackWindow=4` (`packages/client-runtime/src/rpc/session.ts:425-427`) and wraps the socket with `joinSocketFrameParts` (reassembles chunked frames) and `withIdleOnlyClientPings` (sends `{"_tag":"Ping"}` only when idle, 15s `PING_TIMEOUT`, configurable `pingInterval`, `rpc/session.ts:69,79-165,432-440`).
- Tracks inbound frames by wrapping `Socket.WebSocketConstructor` and attaching `socket.addEventListener("message", ...)` (`rpc/session.ts:417-424`), which Bun's standard `WebSocket` implements.
- Negotiates chunk ACK windowing from `capabilities.wsAckWindow` (`rpc/session.ts:74-77,402,508-530,692-694`).

**Critical Effect 4.2.0 + Bun nuance (`Socket.WebSocketConstructor`)**:
- `Socket.layerWebSocketConstructorGlobal` in Effect `4.2.0` explicitly throws `TypeError("WebSocket client options are not supported by the global WebSocket constructor")` whenever `options` is an object (e.g., `{ protocols, headers }`) (`effect/dist/socket/Socket.js:475-480`).
- **When `directWebSocketHeaders` is `false` (default) or when using DPoP**: `connection.socketHeaders` is `undefined`, auth rides in query params (`?wsTicket=...` and `&dpop=...`), so `Socket.layerWebSocketConstructorGlobal` works out of the box on Bun.
- **When `directWebSocketHeaders: true` (Bearer connections only)**: `RpcSessionFactory` passes `{ headers: { authorization: "Bearer ..." } }` to `Socket.layerWebSocket` (`rpc/session.ts:443-446`, `authorization/remote.ts:284-303`). On Bun, `globalThis.WebSocket` natively accepts `new WebSocket(url, { headers, protocols })`, so a 10-line custom `Layer.succeed(Socket.WebSocketConstructor, ...)` forwards `{ headers }` directly and eliminates the `/api/auth/websocket-ticket/rpc` HTTP round-trip on every connect/reconnect. (Note: `authorizeDirectDpop` always uses `wsTicket` + `?dpop=` regardless of `directWebSocketHeaders`, `authorization/service.ts:652-667`.)

---

## 3. Pairing Flow & Local Environment Discovery

### Local Environment Discovery & Default Port

- **Default port**: `3773` (`apps/server/src/config.ts:30`).
- **Base directory**: `$T3CODE_HOME` if set, otherwise `~/.t3` (`apps/server/src/os-jank.ts:302-308`, `apps/server/src/cli/pair.ts:290-291`). In a linked git worktree, `t3 pair` checks `resolveWorktreeT3Home(cwd)` first (`apps/server/src/cli/pair.ts:285-288`).
- **Runtime state file**: `<baseDir>/userdata/server-runtime.json` (or `<baseDir>/dev/server-runtime.json` for dev servers) (`apps/server/src/config.ts:153-181`, `apps/server/src/cli/pair.ts:297-304`).
- **Schema (`PersistedServerRuntimeState`)**: `{ version: 1, pid, host?, privateNetworkOnly?, port, origin, devUrl?, startedAt, serviceManaged?, serverVersion?, managedPolicy? }` (`apps/server/src/serverRuntimeState.ts:12-36`). `origin` is always `http://<host-or-127.0.0.1>:<port>` (`serverRuntimeState.ts:55-62`).
- **Discovery algorithm** (matching `t3 pair`, `apps/server/src/cli/pair.ts:305-323`, `serverRuntimeState.ts:132-140,201-207`):
  1. Read and parse `<baseDir>/userdata/server-runtime.json`.
  2. Check PID liveness via `process.kill(pid, 0)` (treat `EPERM` as alive; prevents talking to a different process that reused the port after a crash).
  3. Probe `GET <origin>/.well-known/t3/environment` (unauthenticated) to obtain `ExecutionEnvironmentDescriptor` (`environmentId`, `label`, `serverVersion`, `orchestrationProtocolVersion`, `capabilities`).
- **Loopback authentication**: Loopback **never** bypasses auth. `authenticateWebSocketUpgrade` checks `wsTicket` (with optional `dpop` proof), then falls through to `authenticateRequest`, which requires a valid Bearer token, DPoP access token + proof, or trusted-origin browser cookie (`apps/server/src/auth/EnvironmentAuth.ts:919-965,1626-1678`).

### What `t3 pair` Emits

Running `t3 pair [--label <name>] [--ttl <duration>] [--tailscale]` (`apps/server/src/cli/pair.ts:214-233,531-621`):
- Discovers the running server via `server-runtime.json` and verifies `orchestrationProtocolVersion` matches.
- Mints a one-time pairing credential (default TTL **5 minutes**, `apps/server/src/auth/PairingGrantStore.ts:326`; default scopes `AuthStandardClientScopes`).
- Prints to stdout:
  - Header: `Pairing with <serverLabel> (<origin>).`
  - Terminal QR code
  - `Pairing URL: <baseUrl>/pair#token=<credential>`
  - `App link: t3code://pair?pairingUrl=<encodedPairingUrl>`
  - `Token: <credential>`
  - `Expires: <ISO-8601>`

Alternative CLI commands for non-interactive/headless workflows (`apps/server/src/cli/auth.ts:103-386`):
- `t3 auth pairing create [--json] [--base-url <url>] [--label <name>]` — issues a one-time pairing token as JSON without QR code.
- `t3 auth session issue [--token-only | --json] [--ttl <dur>] [--label <name>]` — issues a direct scoped Bearer token (default 30d TTL, non-renewing).
- `t3 auth session list --json` / `t3 auth session revoke <sessionId>` — lists and revokes active sessions.

### Token Exchange, Renewal & Reconnection in `client-runtime`

1. **Parsing user input**: `resolveRemotePairingTarget` (`packages/shared/src/remote.ts:205-262`) accepts either a `pairingUrl` (`http(s)://host:port/pair#token=...` or hosted pairing URL) OR separate `{ host, pairingCode }` (note: `t3code://pair?...` can be unwrapped first with `readPairingAppLink`, `remote.ts:197-203`).
2. **Pre-exchange verification**: `ConnectionOnboarding.registerPairing` (`packages/client-runtime/src/connection/onboarding.ts:150-252`) fetches `GET /.well-known/t3/environment`, verifies `expectedEnvironmentId` (if re-pairing) and protocol compatibility **before** spending the one-time token.
3. **Token exchange (`POST /oauth/token`, form-urlencoded, RFC 8693 token exchange)**:
   - `grant_type=urn:ietf:params:oauth:grant-type:token-exchange`
   - `subject_token=<pairingCredential>`, `subject_token_type=urn:t3:params:oauth:token-type:environment-bootstrap`, `requested_token_type=urn:ietf:params:oauth:token-type:access_token`
   - Plus `client_label`, `client_device_type`, `client_os` (`packages/client-runtime/src/authorization/remote.ts:33-44,117-173`).
   - **Branch A — Direct DPoP (preferred, automatic when `ManagedRelayDpopSigner` is provided & server has `capabilities.accessTokenRenewal === true`)** (`onboarding.ts:192-223`, `EnvironmentAuth.ts:97-98,1204-1222`):
     - Client attaches an ES256 `DPoP` JWT header signed by its persistent P-256 key.
     - Server binds the session to the key thumbprint, returning a `DPoP` access token with **1-hour TTL** (`RENEWABLE_ACCESS_TOKEN_TTL`) and a **30-day rolling inactivity renewal window** (`RENEWABLE_SESSION_WINDOW`).
     - Stored as `DpopConnectionCredential` (`accessToken`, `expiresAtEpochMs`).
     - **Auto-renewal**: `RemoteEnvironmentAuthorization.renewDpopBeforeExpiry` (`authorization/service.ts:834-862`) automatically renews the token before expiry by calling `POST /oauth/token` with `subject_token_type=urn:ietf:params:oauth:token-type:access_token` + fresh DPoP proof, extending the session for another 1h (and sliding the 30d window) without closing the live WebSocket (`EnvironmentAuth.ts:1156-1174`).
   - **Branch B — Direct Bearer (fallback when no DPoP signer or older server)** (`onboarding.ts:224-235`, `SessionStore.ts:492`):
     - No `DPoP` header; server issues a `Bearer` access token with **30-day TTL** (`DEFAULT_SESSION_TTL`).
     - Stored as `BearerConnectionCredential` (`token`). Does **not** auto-renew; after 30 days the user must re-pair.
4. **WebSocket upgrade**:
   - **DPoP**: `POST /api/auth/websocket-ticket/rpc` with `Authorization: DPoP <accessToken>` + `DPoP: <proof>` (5-minute ticket TTL, `SessionStore.ts:493`), then upgrades `ws(s)://.../ws?wsTicket=<ticket>&dpop=<upgradeProof>&...` (`authorization/remote.ts:338-380`).
   - **Bearer**: Either mints a ticket (`POST /api/auth/websocket-ticket/rpc`, `authorization/remote.ts:305-331`) or, with `directWebSocketHeaders: true`, upgrades `ws(s)://.../ws?...` directly with header `Authorization: Bearer <token>` (`authorization/remote.ts:284-303`, `authorization/service.ts:270-289`).

---

## 4. Shell & Thread Subscription APIs and Store Layer

### Framework-Agnostic Reactivity in `client-runtime`

`@t3tools/client-runtime` has **zero React dependency**. All reactive state is built on Effect 4.2.0's built-in `effect/reactivity` (`Atom`, `AtomRegistry`, `AsyncResult`):
- You construct one `AtomRuntime` from your composed Effect Layer (`const runtime = Atom.runtime(layerApp)`) and one `AtomRegistry` (`const registry = AtomRegistry.make()`).
- Any renderer (OpenTUI, React, Solid, plain event loop) reads synchronously via `registry.get(atom)` and subscribes via `registry.subscribe(atom, listener, { immediate: true })` (note `apps/web/src/rpc/atomRegistry.ts:11-31`: bare `subscribe` without `{ immediate: true }` does not compute derived atoms!).
- Commands (writes/RPC mutations) are created with `createRuntimeCommand` / `createEnvironmentRpcCommand` and invoked from outside Effect via `runAtomCommand(registry, command, input)` (`packages/client-runtime/src/state/runtime.ts:378-390`).
  - **Important**: `EnvironmentRpc.requestGuarded` defaults to denying protected writes unless `RpcPermissionGuard` is provided (`packages/client-runtime/src/rpc/client.ts:207-230`). Using `client-runtime`'s command factories (`createEnvironmentRpcCommand`, `createThreadEnvironmentAtoms`, `createTerminalEnvironmentAtoms`, etc.) automatically installs `RpcPermissionGuard` backed by the Environment's `subscribeAuthAccess` stream (`packages/client-runtime/src/state/runtime.ts:1191`).

### Core Subscription Factories & State Shapes

1. **Environment Catalog (`createEnvironmentCatalogAtoms(runtime)`, `packages/client-runtime/src/state/connections.ts:71-180`)**:
   - `catalogValueAtom`: `EnvironmentCatalogState` (`{ isReady: boolean, entries: ReadonlyMap<EnvironmentId, ConnectionCatalogEntry> }`).
   - `stateAtom(environmentId)`: `AsyncResult<ConnectionState>` (phases: `"available"`, `"connecting"`, `"connected"`, `"backoff"`, `"blocked"`, `"offline"`).
   - Commands: `register`, `remove`, `setEnabled`, `setPinned`, `retryNow`, etc.
2. **Shell Subscription (`createEnvironmentShellAtoms(runtime)`, `packages/client-runtime/src/state/shell.ts:1446-1478`)**:
   - Subscribes to `orchestrationV2.subscribeShell` per Environment (plus HTTP snapshot bootstrap via `ShellSnapshotLoader` and `EnvironmentCacheStore` hydration).
   - `stateAtom(environmentId)` / `stateValueAtom(environmentId)` -> `EnvironmentShellState` (`state/shell.ts:56-78`):
     - `status`: `"empty" | "cached" | "synchronizing" | "live"`
     - `snapshot`: `Option<OrchestrationV2ShellSnapshot>` containing `snapshotSequence`, `projects: OrchestrationProjectShell[]`, `threads: OrchestrationV2ThreadShell[]`, `archivedThreads`, `olderSettled?` (`packages/contracts/src/orchestrationV2.ts:2649-2904`).
     - `error`: `Option<string>`, `generation`: `number`, `removedAt`: `ReadonlyMap<ThreadId, number>`.
   - Fine-grained primitives: `statusAtom(envId)`, `hasSnapshotAtom(envId)`, plus `createEnvironmentShellSummaryAtom` and `createEnvironmentThreadShellAtoms` (multi-Environment sidebar aggregation, `apps/web/src/state/threads.ts:48-56`).
3. **Thread Detail Subscription (`createEnvironmentThreadStateAtoms(runtime)`, `packages/client-runtime/src/state/threads.ts:1743-1787`)**:
   - Subscribes on demand to `orchestrationV2.subscribeThread` for `(environmentId, threadId)` with `Atom.setIdleTTL(0)` (detaches immediately when unmounted, while keeping a short-lived `resumeFamily` cache across rapid switches).
   - `stateAtom(environmentId, threadId)` -> `AsyncResult<EnvironmentThreadState>` (`packages/client-runtime/src/state/threadState.ts:6-19`):
     - `status`: `"empty" | "cached" | "synchronizing" | "live" | "deleted"`
     - `data`: `Option<OrchestrationV2ThreadProjection>` containing `thread`, `runs`, `attempts`, `nodes`, `subagents`, `providerSessions`, `providerThreads`, `providerTurns`, `runtimeRequests` (pending approvals/questions), `messages`, `plans`, `turnItems`, `visibleTurnItems`, `checkpoints`, `contextHandoffs`, `updatedAt` (`packages/contracts/src/orchestrationV2.ts:2586-2611`).
     - `history`: `ThreadHistoryMeta` (`historyCursor`, `hasMoreHistory`, `loading`, `error`, `expanded`) for paging older turns via `ThreadHistoryController`.
     - `sequence`: `number` (last applied server sequence), `error`: `Option<string>`.
   - Derived helpers: `createEnvironmentThreadDetailAtoms`, `createThreadFamilyAtoms`, `createOlderSettledThreadAtoms`, `createThreadEnvironmentAtoms` (`apps/web/src/state/threads.ts:29-60`).

### What `apps/web` Layers on Top

- **Bridge to React**: `@effect/atom-react` (`useAtomValue`, `useAtomMount`, `RegistryContext`) binds `client-runtime` atoms to React components (`apps/web/src/rpc/atomRegistry.ts:1-9`, `apps/web/src/state/shell.ts:17,37-51`, `apps/web/src/state/threads.ts:2,66-77`).
- **Zustand (pure UI-local state only)**: Used strictly for ephemeral client UI state that doesn't come from Environments — `uiStateStore.ts`, `composerDraftStore.ts`, `terminalUiStateStore.ts`, `searchQueryHistoryStore.ts`, `browserFaviconStore.ts`.
- **Takeaway for t3-tui**: t3-tui can consume `client-runtime` atoms directly via `AtomRegistry` (or via a thin OpenTUI reactive adapter — e.g. React hooks if using OpenTUI's React reconciler, or `registry.subscribe` if using OpenTUI's imperative/Solid APIs) without duplicating any projection, caching, or reconnection state.

---

## 5. The Terminal RPC

### RPC Methods (`packages/contracts/src/rpc.ts:598-604,785,2142-2180,2498-2503`)

Terminal IDs are client-chosen strings (`DEFAULT_TERMINAL_ID = "term-1"`, max 128 chars, `packages/contracts/src/terminal.ts:5,227,241`).

| Method | Type | Input Schema | Output / Stream | Notes |
| --- | --- | --- | --- | --- |
| `terminal.open` | Unary | `TerminalOpenInput` (`threadId`, `terminalId`, `cwd`, `worktreePath?`, `cols?`, `rows?`, `env?`, `providerInstanceId?`, `stopOnSettle?`) | `TerminalSessionSnapshot` | Spawns PTY (`xterm-256color`, `NodePtyAdapter.ts:359-364`) |
| `terminal.attach` | Stream | `TerminalAttachInput` (extends `Observe` + `cwd?`, `cols?`, `rows?`, `env?`, `restartIfNotRunning?`, `resume?`) | `TerminalAttachStreamEvent` | Interactive viewer (opens/attaches, participates in PTY grid sizing & query replies) |
| `terminal.observe` | Stream | `TerminalObserveInput` (`threadId`, `terminalId`, `supportsSnapshotSequenceState?`, `maxHistoryBytes?`, `afterSequence?`, `sessionGeneration?`) | `TerminalAttachStreamEvent` | Read-only viewer (does not require `terminal:operate` or resize PTY) |
| `terminal.write` | Unary | `TerminalWriteInput` (`threadId`, `terminalId`, `data`, `bracketedPaste?`, `plainWrite?`, `binary?`, `reply?`, `expectedPid?`) | `void` | Max `65_536` UTF-16 code units per call (`terminal.ts:288-308`) |
| `terminal.resize` | Unary | `TerminalResizeInput` (`threadId`, `terminalId`, `cols` 1..1000, `rows` 1..500) | `void` | Updates this viewer's reported grid size (`terminal.ts:221-226,332-337`) |
| `terminal.clear` | Unary | `TerminalClearInput` (`threadId`, `terminalId`) | `void` | Clears history & rotates `sessionGeneration` |
| `terminal.close` | Unary | `TerminalCloseInput` (`threadId`, `terminalId?`, `deleteHistory?`) | `void` | Closes one terminal or all terminals for a thread |
| `subscribeTerminalMetadata` | Stream | `{}` | `TerminalMetadataStreamEvent` (`snapshot`/`upsert`/`remove` of `TerminalSummary`) | Sidebar/drawer live status (`status`, `hasRunningSubprocess`, `label`, `pid`) |

### Stream Events, Scrollback Replay, and Geometry

- **`TerminalAttachStreamEvent`** (`packages/contracts/src/terminal.ts:427-506`):
  - `snapshot`: initial `TerminalSessionSnapshot` (`status`, `pid`, `cols`, `rows`, `history`, `historySequenceState?`, `sequence`, `sessionGeneration`, `incremental?`, `supportsConditionalWrites?`, `exitCode`, `exitSignal`, `error?`).
  - `output`: live `{ data: string, sequence? }`.
  - `restarted`: full fresh `TerminalSessionSnapshot`.
  - `cleared`: `{ pendingControlSequence? }` (rotates `sessionGeneration`).
  - `activity`: `{ hasRunningSubprocess, label, cols?, rows? }` — shared PTY grid changes arrive here (`terminal.ts:474-476`).
  - `exited` (`exitCode`, `exitSignal`), `closed`, `error` (`message`).
- **Scrollback replay & incremental reconnect**:
  - Default client buffer is **`512 KiB`** (`DEFAULT_MAX_TERMINAL_BUFFER_BYTES = 512 * 1024`, `packages/contracts/src/terminal.ts:6`).
  - `createTerminalEnvironmentAtoms` (`packages/client-runtime/src/state/terminal.ts:51-290`) automatically passes `maxHistoryBytes: 512 KiB`, `supportsSnapshotSequenceState: true`, and on reconnect sends `{ sessionGeneration, afterSequence, resume: true }` (`terminal.ts:115-121,237-243`). If the server still holds the delta in the same `sessionGeneration`, it sends an `incremental: true` snapshot containing only missed output (`terminalSession.ts:206-232`); otherwise it sends a full snapshot.
  - **ANSI sequence-state safety**: When trimming history at a byte boundary cuts an escape sequence (CSI/OSC/DCS/ESC), `contracts/src/terminal.ts:12-218` + `state/terminalOutput.ts:184-302` track the VT parser state (`historySequenceState` / `sequenceState`) and skip the truncated continuation on replay so raw escape garbage isn't printed.
  - **Shared PTY sizing & query replies**: The server sizes the PTY to the **smallest** attached viewer on each axis (`apps/server/src/terminal/Manager.ts:2628`) and forwards terminal query replies (`reply: true`) from only one attached viewer (`Manager.ts:2614`, `terminal.ts:301-303`). Consequently, `attach` has `idleTtlMs: 0` (`state/terminal.ts:209-210`) so closing/hiding a terminal view immediately detaches it and stops constraining other viewers.
- **Output & Input Encoding**:
  - **Output (`snapshot.history` and `output.data`)**: Plain **UTF-8 decoded JavaScript strings** containing raw VT/ANSI escape sequences (from `node-pty` `onData(string)` over JSON-encoded Effect RPC, `apps/server/src/terminal/NodePtyAdapter.ts:279-297`, `packages/contracts/src/terminal.ts:360,436`). Not base64.
  - **Input (`terminal.write`)**:
    - Default (`binary` omitted/false): UTF-8 JS string written directly to PTY (`packages/shared/src/PtyAdapter.ts:27-29`).
    - Raw bytes (`binary: true`): one byte per UTF-16 code unit (`0x00`–`0xFF`), decoded on the server via `Buffer.from(data, "latin1")` (`packages/shared/src/PtyAdapter.ts:27-29`, `packages/contracts/src/terminal.ts:299-300`, `apps/server/src/terminal/Manager.ts:4617-4621`).
    - Payloads exceeding `65_536` UTF-16 code units must be split with `chunkTerminalWrite` + `terminalWritePhase` (`start`/`continue`/`end`/`abort` via `bracketedPaste` or `plainWrite`) (`packages/contracts/src/terminal.ts:288-330`, `apps/web/src/components/terminal/terminalInputWriter.ts:35-78`).
- **Reusable client-runtime helpers**: `createTerminalEnvironmentAtoms` + `createTerminalSession` (`packages/client-runtime/src/state/terminal.ts:51-637`) and `readTerminalOutputUpdate(output, cursor)` (`state/terminalOutput.ts:342-389`) are completely UI-agnostic and give t3-tui incremental `{ type: "reset" | "append" | "none", data, cursor }` chunks ready to feed directly into an embedded VT emulator or passthrough attach mode.

---

## 6. Throwaway Bun Connection Proof

Script: [02-bun-connection-proof.ts](02-bun-connection-proof.ts) (run with `/home/dev/.local/share/mise/installs/bun/1.4.5/bin/bun`).

### What Was Tested

1. Discovered the running local Environment via `/home/dev/.t3/userdata/server-runtime.json` (`pid=8687`, `origin=http://127.0.0.1:3773`, `serverVersion=0.1.16`, `orchestrationProtocolVersion=2`, `capabilities.accessTokenRenewal=true`, `capabilities.wsAckWindow=4`).
2. Minted one-time pairing URLs using the documented `t3 pair --label t3-tui-bun-proof --ttl 2m` CLI (captured in memory; never printed or written to disk).
3. Exercised **two** full end-to-end connection modes through `Connection.layerWithOptions` + `ConnectionOnboarding.registerPairing` + `ShellSnapshotLoader.layer` + `createEnvironmentCatalogAtoms` + `createEnvironmentShellAtoms` + `AtomRegistry`:
   - **`dpop-global-ws`**: Ephemeral WebCrypto P-256 key via `DpopProof.layerSigner` + `Socket.layerWebSocketConstructorGlobal` -> `POST /oauth/token` (DPoP) -> `POST /api/auth/websocket-ticket/rpc` -> `ws://.../ws?wsTicket=...&dpop=...` -> `available -> connecting -> connected` -> `shellStatus: "live"`, `snapshotSequence: 138535`, **6 projects**, **239 threads**.
   - **`bearer-direct-headers`**: Forced Bearer fallback + `directWebSocketHeaders: true` + custom Bun `Socket.WebSocketConstructor` passing `{ headers: { authorization: "Bearer ..." } }` to `new WebSocket(url, options)` -> skipped WS ticket round-trip -> `available -> connecting -> connected` -> `shellStatus: "live"`, `snapshotSequence: 138541`, **6 projects**, **239 threads**.
4. Revoked all temporary sessions and pairing links in `finally` via `t3 auth session list/revoke` and `t3 auth pairing list/revoke`, then verified `remainingProofSessions: 0, remainingProofLinks: 0`.

---

## Open Questions / Risks

1. **Vendoring `@t3tools/shared` (and optional provider/SCM packages)**: ADR 0002 only names `packages/contracts` and `packages/client-runtime`, but `client-runtime` imports ~18 subpaths from `@t3tools/shared` (and 7 optional helpers import `@t3tools/provider-*` / `@t3tools/source-control-*` / `@t3tools/issue-tracker-linear` / `@t3tools/secret-provider-definitions`). We need a clean vendoring boundary (likely vendor `contracts`, `client-runtime`, and `shared`, plus decide whether to include the small provider/SCM definition packages or omit those 7 helpers).
2. **Effect `4.2.0` dependency alignment**: `client-runtime` targets Effect `4.2.0` (`effect/reactivity`, `effect/http`, `effect/rpc`, `effect/socket/Socket`). Any OpenTUI or t3-tui dependencies must coexist with `effect@4.2.0` cleanly under Bun.
3. **Minor platform-leak in `ManagedRelayDpopKeyLoadError`**: `keyStore` is typed as `Schema.Literals(["expo-secure-store", "indexed-db"])` (`packages/client-runtime/src/relay/managedRelay.ts:66`). A Bun file-backed DPoP key store must either pass `"indexed-db"` or patch that literal when vendoring.
4. **Local Environment first-run Pairing UX**: Because loopback never bypasses auth and t3-tui does not spawn the server (no desktop bootstrap secret), connecting to the local Environment requires either running `t3 pair` / `t3 auth pairing create` on the user's behalf (when running on the same machine with access to `t3`) or prompting the user to paste a pairing URL/code. Should t3-tui auto-pair with the discovered local Environment on first launch by invoking `t3 auth pairing create --json` (or `t3 pair`), or require explicit user action?
5. **Direct DPoP vs. Bearer for `t3-tui`**: Persisting a P-256 DPoP key in the `0600` XDG state directory lets direct `t3 pair` sessions auto-renew indefinitely (30-day inactivity window) vs. 30-day hard expiry for Bearer, at the cost of a `/api/auth/websocket-ticket/rpc` round-trip per WS connect. Worth confirming DPoP is the default for t3-tui (with Bearer fallback for older hosts).
6. **Multi-viewer PTY grid & query-reply interactions**: When t3-tui attaches to a server-side terminal alongside a GUI window, T3 shrinks the PTY to the smallest attached viewer and elects one viewer to answer DA/DSR/DECRQM queries. How t3-tui handles terminal focus/detach (`idleTtlMs: 0`) and whether embedded VT vs. full-screen passthrough answers terminal queries (`reply: true`) needs design in the terminal ticket.
