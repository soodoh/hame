# 23 — MCP servers for agents from Rust (facts, not decisions)

Gathered 2026-12-14 for [soodoh/hame#23](https://github.com/soodoh/hame/issues/23). Map: [#14](https://github.com/soodoh/hame/issues/14).

Question: can the official Rust MCP SDK (`rmcp`) give **stead** an agent-facing MCP server? The ticket asks about stdio, Streamable HTTP, lazy tool exposure / `tool_search`, per-session auth, the MCP Events extension, and an OAuth authorization server for outside agents. It also asks how each **Harness** accepts an MCP server injected for a single **Harness session**.

This file records facts and trade-offs. The decision belongs to the grilling ticket that depends on #23.

## Primary sources

| Source                                                                          | Revision / version                                                                                           | Local path (this session)                                                                                                             |
| ------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------ | ------------------------------------------------------------------------------------------------------------------------------------- |
| `rmcp` crate source (crates.io tarball)                                         | **3.14.0**, published 2026-12-14                                                                             | `/tmp/rmcp-src/rmcp-3.14.0`                                                                                                           |
| `modelcontextprotocol/rust-sdk` examples and docs (GitHub API)                  | `main` at `088185a` on 2026-12-14                                                                            | `/tmp/rmcp-gh/`                                                                                                                       |
| MCP specification repo `modelcontextprotocol/modelcontextprotocol` (GitHub API) | `main` on 2026-12-14; spec revision `2026-07-28`                                                             | `/tmp/mcpspec/`                                                                                                                       |
| `agent-client-protocol` / `agent-client-protocol-schema` crates                 | 5.9.0 / 1.25.0                                                                                               | `/tmp/acp-src/`                                                                                                                       |
| Codex source (`openai/codex`, GitHub API)                                       | tag `rust-v0.177.4` (latest release, 2026-12-12)                                                             | `/tmp/codex-src/`                                                                                                                     |
| Claude Code                                                                     | local binary 2.1.346 (`claude --help`); docs at `code.claude.com/docs/en/mcp` fetched 2026-12-14             | —                                                                                                                                     |
| pi                                                                              | local install 1.10.0 (`pi --help`, bundled `docs/mcp.md`, `docs/extensions.md`, `CHANGELOG.md`)              | `~/.local/share/mise/installs/npm-earendil-works-pi-coding-agent/1.10.0/node_modules/@earendil-works/pi-coding-agent/` (below: `PI/`) |
| GitHub Copilot CLI reference                                                    | `docs.github.com/en/copilot/reference/cli-command-reference`, fetched as markdown 2026-12-14                 | `/tmp/ghdocs/cli-ref.md`                                                                                                              |
| T3 Code                                                                         | tag `v0.1.16`                                                                                                | `/tmp/t3code-research/repo` (below: `T3/`)                                                                                            |
| Earlier hame research                                                           | branches `research/t3-usage-and-home-lab` (file `04`), `research/harness-protocols-and-sessions` (file `06`) | read with `git show origin/<branch>:research/<file>`                                                                                  |

Paths beginning `src/`, `tests/` or `CHANGELOG.md` in §2 are relative to `/tmp/rmcp-src/rmcp-3.14.0`.

---

## 0. Answer in brief

- **`rmcp` 3.14.0 handles the transport and protocol work.** It serves stdio and Streamable HTTP. It speaks every MCP revision from `2024-11-05` to the stateless `2026-07-28`, and its HTTP service is a tower `Service` that mounts in axum. It is a Tier 1 official SDK under Apache-2.0 with MSRV 1.88.
- **Lazy tool exposure is not built in.** Nothing in `rmcp` or the MCP spec defines `tool_search`: the spec proposal SEP-1821 was closed without merging. `rmcp` does provide the pieces: a hand-written `list_tools` that sees each request's context, a mutable `ToolRouter` with enable/disable, and `notify_tool_list_changed`. Claude Code, Codex and pi already defer MCP tools on the client side. T3's own shim (`tool_search` + `tool_call`) exists for ACP agents such as `agy` that freeze their tool list.
- **Per-session auth is not built in, but it is easy to add.** `rmcp` puts each request's `http::request::Parts` into the request context, so a tower layer can map a per-Thread bearer token to a Thread. That is how T3 does it (§3.4). In `2026-07-28` the protocol has no sessions, so the bearer token is the only per-session identity on HTTP.
- **Events (SEP-3415, Final on 2026-11-19) is not in `rmcp`.** The implementation PR [rust-sdk#1489](https://github.com/modelcontextprotocol/rust-sdk/pull/1489) is open, with +10k lines. No harness hame drives consumes Events today: the official matrix shows none for Claude Code, and Codex and Copilot are not listed. opencode supports push only.
- **`rmcp` has no OAuth authorization server.** Its `auth` feature is client-side only. The SDK's example authorization server is hand-written axum demo code that advertises S256 PKCE but never checks it (§2.6). T3's equivalent is about 670 lines of TypeScript. Every harness CLI checked also accepts a static `Authorization` header or bearer-token environment variable, so OAuth is only needed for clients that cannot be given a token.
- **Per-session injection:** Claude Code (`--mcp-config` + `--strict-mcp-config`, or `mcp_set_servers` over the control protocol), Codex (app-server `thread/start.config` `mcp_servers.*` keys, or the now-deprecated `-c`), ACP agents (`session/new.mcpServers`), pi (a `--extension` that calls `pi.registerMcpServer`), Copilot CLI (`--additional-mcp-config`), opencode (`client.mcp.add`, scoped to the opencode server), Cursor SDK (per-turn `mcpServers`). The detail and caveats are in §4.
- **Some harnesses need no MCP server for stead's must-have tool.** stead could deliver `t3_submit_output` without one: Claude has `--json-schema`/`initialize.jsonSchema` and in-process SDK MCP servers over the control channel, Codex has `turn/start.outputSchema` and `dynamicTools`, and pi extensions can register tools directly (§5).

---

## 1. What stead's MCP surface has to carry (from earlier research)

- Observed agent calls to T3's MCP tools in a 36-hour window: `t3_submit_output` 448, `tool_search` 287, `link_issue` 58, `link_pull_request` 12, `ci_logs` 10, `send_to_user` 5, `t3_background_wait` 4, `delegate_task` 4. Everything else had 3 calls or fewer (file `04`, line 24 and §5).
- `t3_submit_output` is critical: every `agent.try` with `returns` in all nine workflows depends on it (file `04`, §5 row `t3_submit_output`). Its tool definition is `T3/apps/server/src/mcp/toolkits/thread/tools.ts:265-276`: one `json` string parameter of at most 200,000 characters. It is `Readonly` (so plan-mode agents can call it) and hidden from outside clients (`hiddenFromOutsideClients`).
- The 287 `tool_search` calls all came from `agy`. T3 registers `agy` with `mcpOverHttp: true, deferMcpTools: "proxy"` (`T3/apps/server/src/orchestration-v2/Adapters/AntigravityAdapterV2.ts:299-301`). Claude used its own `ToolSearch` instead (file `04`, §5 row `tool_search`).
- Four live threads were created by outside MCP clients (`creationSource mcp/agent`; file `04`, line 21). That is the only observed use of T3's OAuth-protected endpoint for outside agents.

---

## 2. `rmcp` 3.14.0

### 2.1 Identity, maturity and versions

| Fact                    | Value                                                                                                                                                                                                           | Source                                            |
| ----------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------- |
| Latest version          | `rmcp` 3.14.0 and `rmcp-macros` 3.14.0, both published 2026-12-14. 64.9M downloads.                                                                                                                             | crates.io API `/api/v1/crates/rmcp`               |
| Repository              | `modelcontextprotocol/rust-sdk` (official)                                                                                                                                                                      | crates.io metadata                                |
| License, edition, MSRV  | Apache-2.0, edition 2024, `rust-version = "1.88"`                                                                                                                                                               | `Cargo.toml`                                      |
| Release cadence         | 3.0.0 on 2026-07-28, the day spec `2026-07-28` shipped. Then 3.12.0 (11-26), 3.12.1 (12-02), 3.13.0 (12-09), 3.14.0 (12-14). 2.0.0 was 2026-06-27 and 1.0.0 was 2026-03-03.                                     | `CHANGELOG.md:9,48,…,428,569,752`                 |
| SDK tier                | Rust is one of the **Tier 1** SDKs, alongside TypeScript, Python, C#, Go and Ruby.                                                                                                                              | MCP blog `2026-10-30-ruby-sdk-tier-1.md`, line 16 |
| Protocol versions known | `2024-11-05`, `2025-03-26`, `2025-06-18`, `2025-11-25`, `2026-07-28`. `LATEST = 2026-07-28`. `LATEST_WITH_INITIALIZE = 2025-11-25`.                                                                             | `src/model.rs:169-209`                            |
| `2026-07-28` changes    | No `initialize` handshake: the lifecycle moves into per-request `_meta` (SEP-2567). Standard HTTP headers (SEP-2243). No sessions or GET stream ("stop keeping a session and GET stream at 2026-07-28", #1256). | `src/model.rs:178-184`; `CHANGELOG.md:32`         |
| Advisory note           | The default `chrono` feature is affected by RUSTSEC-2026-0543. The README shows how to build without it. The `auth` features still pull chrono in through `oauth2` 5.                                           | `README.md`, "Building without chrono"            |

Cargo features that matter (`Cargo.toml [features]`):

- `server` (default): the tool system plus `transport-async-rw`.
- `macros` (default): `#[tool]`, `#[tool_router]`, `#[tool_handler]`.
- `transport-io`: the stdio server.
- `transport-streamable-http-server`: the Streamable HTTP server, including the session layer.
- `transport-streamable-http-client-unix-socket`: a Streamable HTTP _client_ over a Unix socket.
- `auth`: OAuth _client_ only (§2.6).
- `elicitation`, `skills-fs` (SEP-2640 skills), `request-state`, `local` (non-`Send` handlers).

### 2.2 stdio server

- `transport-io` gives `rmcp::transport::stdio()`. The README transport table pairs it with `TokioChildProcess` on the client side.
- Recent fixes in this area: stdio replies to oversized requests (#1471, 3.12.1), finishes a frame whose send future is dropped (#1558, 3.13.0), and skips blank lines (#1639, 3.14.0) (`CHANGELOG.md`).
- MCP authorization spec: stdio implementations "**SHOULD NOT** follow this specification, and instead retrieve credentials from the environment" (`docs/specification/2026-07-28/basic/authorization/index.mdx:18-22`).
- Relevance: a stdio server has to be a process the harness spawns. For stead, that means a small bridge (for example a `hame` subcommand) that relays to the daemon. T3 does exactly this for ACP agents with `acp-mcp-bridge`, a stdio↔HTTP relay (`T3/apps/server/src/mcp/AcpMcpStdioBridge.ts`; "ACP mandates stdio MCP support; HTTP/SSE support varies", line 18). The bridge pins MCP `2025-06-18` (line 53).

### 2.3 Streamable HTTP server

- `StreamableHttpService<S, M>` is a tower `Service`. The examples mount it in axum with `route_service` (#1490, `CHANGELOG.md` 3.12.1 "Other").
- `StreamableHttpServerConfig` (`src/transport/streamable_http_server/tower.rs:220-290`) has these fields:
  - `sse_keep_alive`, `sse_retry`;
  - `legacy_session_mode`, which applies only to versions before `2026-07-28` ("requests negotiating that version are always served statelessly");
  - `json_response`;
  - `cancellation_token`;
  - `allowed_hosts`, which defaults to loopback only, against DNS rebinding;
  - `allowed_origins`;
  - an optional external session store for recovery across instances.
- Session managers: `LocalSessionManager` (in memory, the default) and `NeverSessionManager` (stateless) (`tower.rs:1410-1416`). There is also a distributed SSE `EventStore` for resumption (#1024, 3.0.0) and Last-Event-ID replay (#1578).
- Serving over a **Unix socket** is not a named feature. Because the service is a plain tower `Service`, hyper over a `UnixListener` should work (**inference, not tested**). The client side has `transport-streamable-http-client-unix-socket`.
- Recent hardening: 404 once a session's worker has quit (#1637), 404 on DELETE for an unknown session (#1624), session kept alive while a request is in flight (#1535) (`CHANGELOG.md`).

### 2.4 Tools, list changes and building blocks for lazy exposure

- `ServerHandler::list_tools(&self, request, context: RequestContext<RoleServer>)` can be hand-written, and its default returns an empty list (`src/handler/server.rs:651-662`). Because it receives the request context, a server can return a **different tool list per caller**.
- `ToolRouter` changes at runtime (`src/handler/server/router/tool.rs`):
  - `add_route` and `merge` (lines 436-442);
  - `remove_route` (456);
  - `disable_route` and `enable_route` (472-483);
  - `with_disabled` (503);
  - `set_notifier` and `bind_peer_notifier`, which send `notifications/tools/list_changed` to the peer when the router changes (509-545).
- `notify_tool_list_changed()` (`src/service/server.rs:308`). In `2026-07-28`, list-change notifications travel only on a client-opened `subscriptions/listen` stream with `toolsListChanged: true` (spec `server/tools.mdx:238-279`).
- Structured tool output (`outputSchema` / `structuredContent`) is in the spec (`server/tools.mdx:304,503`) and the SDK has a `structured_output.rs` example.
- **No `tool_search` in the protocol.** SEP-1821 "Add dynamic tool search support" and SEP-2636 "Tool Manifests for Incremental Catalog Synchronization" are both **closed** (GitHub search of `modelcontextprotocol/modelcontextprotocol`, 2026-12-14). Tool search is therefore something either the client or the server invents.

How each client defers tools itself:

| Client                  | Native deferral                                                                                                                                                                                                                                                                                                                                                                                                    | Reacts to `tools/list_changed`?                                                                                                                                                     | Source                                                                                                        |
| ----------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------- |
| Claude Code             | **On by default.** "All MCP tools deferred and loaded on demand." `ENABLE_TOOL_SEARCH` accepts `true`, `auto`, `auto:N` or `false`. A server can pin a tool upfront with `_meta["anthropic/alwaysLoad"]: true`. A config-level `alwaysLoad` overrides that for servers passed by `--mcp-config` or the SDK (v2.1.285+). Descriptions and instructions are cut at 4,096 characters (upfront) and 16,384 characters. | Yes. Interactive sessions refetch the list. "In non-interactive mode with the `-p` flag and in the Agent SDK, Claude Code refreshes only the tool list."                            | `code.claude.com/docs/en/mcp`, "Configure tool search", "Mark a tool to load upfront", "Dynamic tool updates" |
| Codex 0.177.4           | "MCP tools are always deferred when tool_search is available" (`features/src/lib.rs:342`). Per-server `omit_tools_from` takes `code_mode`, `deferred` or `direct` (`protocol/src/config_types.rs:409-420`).                                                                                                                                                                                                        | **Not by default.** `mcp_tool_list_changed` and `mcp_2026_07_28` are both `UnderDevelopment`, `default_enabled: false` (`features/src/lib.rs:1960-1970`).                           | as cited                                                                                                      |
| pi 1.10.0               | Per-server `exposure`: `codemode` (default), `deferred` (reached via `tool_search`), `direct` or `hidden`, with per-tool `toolExposure` overrides.                                                                                                                                                                                                                                                                 | Yes: "When a server announces a changed tool list, new tools are added and withdrawn tools become unreachable." With `2026-07-28` servers it holds a `subscriptions/listen` stream. | `PI/docs/mcp.md:103-115,218-259`                                                                              |
| ACP agents (e.g. `agy`) | None that T3 relies on.                                                                                                                                                                                                                                                                                                                                                                                            | No: T3 says some clients "freeze their toolbox per turn".                                                                                                                           | `T3/packages/provider-core/src/server/mcpSession.ts:9-15`                                                     |

T3's server-side design for clients that need help (`T3/apps/server/src/mcp/McpToolExposure.ts`). A client opts in with the `t3-tool-exposure` header:

- **`deferred` mode:** `tools/list` returns a core set: `orchestrator_capabilities`, `delegate_task`, `task_status` and `tool_search` (lines 9-14). `tool_search` scores tools by name and description (100 for an exact name, 3 for a name substring, 1 for a description substring; top 10). It then adds the hits to that session's listed set and announces `list_changed`.
- **`deferred-proxy` mode:** the core set plus `tool_call`. `tool_search` returns the matching schemas inline, kept under 8,000 bytes "because Antigravity caps inline MCP tool results around 10 KB" (lines 18-20). The agent then calls the tools through `tool_call`.
- At most 256 sessions are tracked (line 22).

All of this would be custom code on top of `rmcp`. The SDK has nothing equivalent.

### 2.5 Per-session auth

- **`rmcp` provides:** the Streamable HTTP service "consumes the request body but injects the remaining `http::request::Parts` into `Extensions`", reachable from `RequestContext` or an `Extension<Parts>` tool argument. State added by an axum `Extension` layer is available through `parts.extensions` (`tower.rs:1418-1475`). The service also injects `Parts` on stateless and legacy paths (`tower.rs:1715-1723, 2287-2290, 2372, 2488`). So a tower or axum middleware can authenticate a bearer token, attach a `ThreadScope`, and every handler, including `list_tools`, can read it.
- **`rmcp` does not provide:** a token registry, scopes or revocation. The `simple_auth_streamhttp.rs` example is a static-token axum middleware.
- **Spec constraints:** `2026-07-28` has no MCP session (SEP-2567), so a per-session identity has to come from credentials sent on every request. The spec also says "authorization **MUST** be included in every HTTP request from client to server" (`authorization/index.mdx:262-269`). For stdio, credentials come from the environment (§2.2).
- **T3's design as reference** (`T3/apps/server/src/mcp/McpSessionRegistry.ts`):
  - **Issue:** for each provider session, a random `providerSessionId` (UUIDv4) and a 32-byte random token, base64url-encoded (line 126). Only the token's SHA-256 hash is stored.
  - **Scope:** the token is bound to the Thread, provider instance and capabilities.
  - **Liveness:** a token stops working after 24 hours idle; the window uses the larger of wall-clock and monotonic elapsed time (lines 69-74, 80-83). Only a trusted provider turn (`touch`) can refresh it.
  - **Revocation:** per provider session, per Thread, or all.
  - **Endpoint:** `http://127.0.0.1:<port>/mcp`.
  - **Delivery:** adapters put the token in an `Authorization` header (Claude, Codex, opencode, Cursor, Muse), in environment variables (pi: `T3_MCP_URL` and `T3_MCP_BEARER_TOKEN`, `T3/packages/provider-pi/src/server/mcpInjection.ts:320-330`), or in the env of the ACP stdio bridge (`T3/packages/provider-acp/src/server/adapter.ts:1362-1375`).
- **Exposure note:** an agent's shell runs as the same user and inherits its environment, so a per-Thread token is visible to that agent. A JSON string on argv (for example `claude --mcp-config '<json>'`) is also readable by any same-user process through `/proc/<pid>/cmdline` (standard Linux behaviour). T3 avoids argv for Claude: it registers the server with `setMcpServers` over the SDK control channel after boot (`ClaudeAdapterV2.ts:2121-2160`) and passes it to Codex inside the app-server `thread/start` request (`CodexAdapterV2.ts:1893-1924`).

### 2.6 OAuth authorization server for outside agents

- **`rmcp`'s `auth` feature is an OAuth client.** It covers:
  - discovery: RFC 9728 protected-resource metadata, then RFC 8414 / OIDC discovery;
  - client registration: Client ID Metadata Documents (CIMD), with Dynamic Client Registration (DCR) as fallback;
  - PKCE, refresh, client credentials, enterprise-managed auth, and credential and state stores.

  Sources: `src/transport/auth.rs` public items such as `AuthorizationManager`, `AuthClient`, `CredentialStore` and `StateStore`, and the rust-sdk `docs/OAUTH_SUPPORT.md`. Nothing in the crate _issues_ tokens.
- **The SDK's authorization-server example is a demo** (`examples/servers/src/complex_auth_streamhttp.rs`, 729 lines). It is hand-written axum with in-memory stores, a hard-coded client and secret, authorize/approve/token/register handlers, RFC 9728 metadata, and a `WWW-Authenticate` challenge. It advertises `code_challenge_methods_supported = ["S256"]` (line 561). The token form declares `code_verifier` (line 207), but grep finds no other use of `code_verifier` or `code_challenge`, so PKCE is **not verified**.
- **Other Rust crates:**
  - `oauth2` 5.0.0 (2025-01-21) is a client library.
  - `oxide-auth` 0.6.1, an OAuth2 server library, was last published 2024-06-02, over two years ago.
  - A crates.io search for "oauth authorization server", "oauth2 server" and "oidc provider" found no maintained Rust authorization-server crate (crates.io API, 2026-12-14).

  Expect to hand-roll it, as T3 does.
- **What the MCP `2026-07-28` authorization spec requires** (`authorization/index.mdx`):
  - Authorization is OPTIONAL (line 18).
  - If it is implemented: OAuth 2.1 (62), protected-resource metadata, which is a **MUST** for servers (73), and RFC 8414 or OIDC discovery, a **MUST** for at least one (76).
  - CIMD is a SHOULD. DCR is a MAY and "deprecated" (65-71).
  - Clients send RFC 8707 resource indicators (217-252).
  - Audience validation is a MUST, and passing tokens through is forbidden (303-317).
  - The `iss` response parameter is a SHOULD and expected to become a MUST (194-209).
- **T3's implementation for scale** (`T3/apps/server/src/auth/McpOAuth.ts`, 671 lines):
  - discovery documents at `/.well-known/oauth-protected-resource/mcp` and the authorization-server metadata;
  - `authorization_code` grant only, with no refresh tokens (line 103);
  - public clients only (`token_endpoint_auth_methods_supported: ["none"]`, line 105);
  - PKCE S256 required (408-414);
  - authorization codes valid for 60 seconds (56);
  - DCR whose client metadata is _signed into_ the `client_id`, which keeps registration stateless (53);
  - redirect URIs limited to loopback or HTTPS (`parseRedirect`);
  - `iss` in the authorization response;
  - a revocation endpoint;
  - the user approves each client in the UI (`approve`, line 472);
  - scopes `orchestration:read` and `orchestration:operate`.
- **A static token is the alternative.** Every CLI checked can send a fixed credential to an HTTP MCP server without OAuth:
  - Claude: `--header` / `headers`, `headersHelper`.
  - Codex: `bearer_token_env_var`, `http_headers`, `env_http_headers`, `http_headers_helper` (`mcp_types.rs:408-425, 703-722`).
  - pi: `--header`, `--bearer-token-env-var` (`pi mcp --help`).
  - Copilot: `mcp-config.json` schema (UNVERIFIED for headers).

  Each CLI also supports OAuth as a client: `claude mcp login`, `codex mcp login`, `pi mcp login`. So outside agents could be given a stead-minted token, for example from `hame token create`, without an authorization server. The cost is manual setup and no browser consent flow.

### 2.7 MCP Events extension (SEP-3415)

- **Status:** SEP-3415 "Events Extension" was merged as **Final** on 2026-11-19 ([PR #3415](https://github.com/modelcontextprotocol/modelcontextprotocol/pull/3415)). It was registered in the docs on 2026-11-20 (PR #3568). Its identifier is `io.modelcontextprotocol/events`, and it is defined for revision `2026-07-28` and later only (`seps/3415-events-extension.md`, "Specification").
- **What it is:** a client subscribes to upstream events (for example "a GitHub push") and an agent reacts without a user present.
  - `events/list` returns, for each event type, an `inputSchema`, a `payloadSchema` and the supported delivery modes.
  - Three modes: poll (`events/poll`), push (a long-lived `events/stream`), and webhook (`events/subscribe` to an `https` callback with a TTL, events signed).
  - Opaque cursors allow resumption, and `truncated: true` signals skipped events.
  - "The client owns the canonical list of subscriptions."
  - "The client SDK chooses the mode and runs the loop. The model sees only the events that arrive." (SEP abstract and "Delivery Modes").
- **`rmcp` 3.14.0 does not implement it.** Unknown capabilities such as `events` survive a round trip through `ServerCapabilities.extra` (`src/model/capabilities.rs:258-261`, test at 712-718), but nothing handles `events/*`. Implementation is [rust-sdk#1489](https://github.com/modelcontextprotocol/rust-sdk/pull/1489), which closes issue #1488:
  - **open**, not a draft, +10,019 lines, last updated 2026-12-02;
  - non-default features `events`, `events-webhook-receiver` and `events-webhook`;
  - leaves out Ed25519 signatures and durable webhook grants;
  - "There are no Events scenarios to run yet" in the conformance suite.
- **Clients:** the official support matrix (`docs/extensions/client-matrix.mdx`) shows **no Events support** in Claude Code, Claude Desktop, Cursor or VS Code Copilot. Codex and Copilot CLI are not listed at all. opencode supports push only (anomalyco/opencode#65271). ChatGPT, Hermes Agent and OpenClaw support webhook. The matrix notes "Most of these implementations predate SEP-3415 reaching Final."
- **Relevance to stead (inference):** because no driven harness consumes Events, an agent-facing Events server in stead would reach no current agent. Events is more plausible on the _client_ side, with stead's workflow engine subscribing to outside MCP servers as triggers. That needs the client half of #1489 or a hand-written `events/poll` loop.

---

## 3. Other Rust building blocks

| Crate                   | Version (2026-12-14)              | Role                                                               | Note                        |
| ----------------------- | --------------------------------- | ------------------------------------------------------------------ | --------------------------- |
| `axum`                  | 0.8.9 (2026-04-14)                | Host `StreamableHttpService`, OAuth endpoints, and auth middleware | rmcp examples use it        |
| `oauth2`                | 5.0.0 (2025-01-21)                | OAuth **client** (already pulled in by `rmcp/auth`)                | Not an authorization server |
| `oxide-auth`            | 0.6.1 (2024-06-02)                | OAuth2 **server** library                                          | Stale                       |
| `agent-client-protocol` | 5.9.0 (2026-12-11), schema 1.25.0 | ACP client, which carries `McpServer` configs in `session/new`     | §4                          |

---

## 4. Injecting an MCP server into one Harness session

| Harness                                                                                                   | Mechanism for one session                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                | Transports                                                                                                                                                                                                                                           | Isolation from the user's own config                                                                                                                                                                                                                                                                                                                                                                                                                                        | Sources                                                                                                 |
| --------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------- |
| **Claude Code** 2.1.346                                                                                   | (a) `--mcp-config <configs...>`: "Load MCP servers from JSON files or strings (space-separated)". (b) In stream-json control mode, `initialize.mcpServers` (with `--await-initialize`) or `mcp_set_servers` at any time. (c) In-process "SDK" servers: `initialize.sdkMcpServers`, with JSON-RPC relayed over the control channel by `mcp_message`. **No network needed.**                                                                                                                                                                                                                                                               | stdio, `http` (alias `streamable-http`), SSE, WebSocket (no OAuth on WebSocket)                                                                                                                                                                      | `--strict-mcp-config` "Only use MCP servers from --mcp-config, ignoring all other MCP configurations". With `managed-mcp.json` present, `--strict-mcp-config` is forbidden (`T3/apps/server/src/provider/Drivers/ClaudeHome.ts:98`). T3 uses (b) `setMcpServers` with `type: "http"` plus an `Authorization` header (`ClaudeAdapterV2.ts:2147-2148, 3194-3203`) and hides the user's servers with `deniedMcpServers` flag settings (`:3221-3230`).                          | `claude --help`; file `06` lines 54, 121, 138, 143; `code.claude.com/docs/en/mcp`                       |
| **Codex** 0.177.4                                                                                         | (a) app-server `thread/start` `config` map with dotted keys `mcp_servers.<name>` (T3: `CodexAdapterV2.ts:1893-1924`). (b) CLI `-c/--config key=value`, which still accepts `mcp_servers.*` but is now marked **"Deprecated. Override a legacy configuration key"** with a frozen vocabulary (`utils/cli/src/config_override.rs:20-33`; `legacy_fields.rs:1-23, 50-51`). (c) No MCP at all: `thread/start.dynamicTools` (`function` or `namespace`, with `deferLoading`), answered through the server→client request `item/tool/call` (T3 schema `effect-codex-app-server/src/_generated/schema.gen.ts:47862-47890`; file `06` line 207). | stdio, Streamable HTTP. SSE is not listed in the docs ("STDIO and Streamable HTTP", `learn.chatgpt.com/docs/extend/mcp`).                                                                                                                            | Per-key overrides "leave other servers alone". Disabling a user server takes `mcp_servers.<name>.enabled=false`, and only for names Codex defines, because "A partial entry for a server Codex has no definition of fails the thread" (`CodexAdapterV2.ts:1950-1960`). `enabled_tools`, `disabled_tools`, `omit_tools_from`, `tool_timeout_sec` (default 60), `startup_timeout_sec` (default 10), `required`.                                                               | `mcp_types.rs:232-313`                                                                                  |
| **ACP agents** (agy 1.5.28, Gemini CLI, opencode, Copilot `--acp`, FreeHand, codex-acp, claude-agent-acp) | `session/new` / `session/load` / `session/resume` `mcpServers`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                           | v1: **stdio is mandatory** ("All Agents MUST support this transport"); `http` and `sse` only when `mcpCapabilities` says so. Unstable `acp` (MCP-over-ACP) behind `unstable_mcp_over_acp`. v2: stdio is also capability-gated (`session.mcp.stdio`). | Per-session by construction. Agents also read their own global config, for example agy's `~/.gemini/config/mcp_config.json` (file `06` line 54). T3 notes "codex-acp 1.2.0 and pi-acp drop injected HTTP servers", so it sends a stdio bridge by default (`T3/packages/provider-acp/src/server/adapter.ts:1360`). It chooses acp > http > stdio by advertised capability and strips http entries when the agent does not advertise http (`AcpSessionRuntime.ts:2411-2429`). | `agent-client-protocol-schema-1.25.0/src/v1/agent.rs:4310-4334, 6800-6815`; `src/v2/agent.rs:4646-4664` |
| **pi** 1.10.0                                                                                             | No CLI flag injects one server. Pi has had built-in MCP since 0.99.0 (2026-09-29; `PI/CHANGELOG.md:1028`). For one session, pass `--extension <file>` with an extension that calls `pi.registerMcpServer(name, config)`: "Registrations are not saved". A file-configured server with the same name wins (`PI/docs/extensions.md:2831-2842`). T3 v0.1.16 predates relying on this: it injects its own extension (`--extension`, `mcpInjection.ts:298`) that speaks MCP over `fetch` and registers each tool with `pi.registerTool` (`mcpExtensionSource.ts:283-346, 670`).                                                               | stdio, Streamable HTTP (SSE is rejected)                                                                                                                                                                                                             | `--no-mcp` disables built-in MCP for one run. `"extensions": ["-builtin:mcp"]` disables it in settings. Project `.pi/mcp.json` only in trusted projects (`PI/docs/mcp.md:32, 295`). Supports `2026-07-28` and falls back to `initialize` (`mcp.md:107-115`).                                                                                                                                                                                                                | `pi --help`, `pi mcp --help`                                                                            |
| **Copilot CLI**                                                                                           | `--additional-mcp-config=JSON`: "Add an MCP server for this session only … a JSON string or a file path (prefix with `@`)". It has the highest precedence, above `~/.copilot/mcp-config.json`.                                                                                                                                                                                                                                                                                                                                                                                                                                           | per the `mcp-config.json` schema (UNVERIFIED in detail)                                                                                                                                                                                              | `--disable-mcp-server=NAME` (repeatable), `--disable-builtin-mcps`                                                                                                                                                                                                                                                                                                                                                                                                          | `/tmp/ghdocs/cli-ref.md:684, 707-709, 1045, 1293-1296`                                                  |
| **opencode** (HTTP server)                                                                                | `client.mcp.add({name, config: {type: "remote", url, headers, oauth: false}})`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                           | `local` (stdio) and `remote`                                                                                                                                                                                                                         | Scoped to the opencode **server process and directory**, not to one session. T3 notes that an external opencode server "shares added servers with every client in the directory", so it adds none there (`T3/packages/provider-opencode/src/server/adapter.ts:1330-1345`).                                                                                                                                                                                                  | as cited                                                                                                |
| **Cursor** (`@cursor/sdk`, T3)                                                                            | per-turn `mcpServers` with `type: "http"` and headers                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                    | http                                                                                                                                                                                                                                                 | per turn                                                                                                                                                                                                                                                                                                                                                                                                                                                                    | `T3/packages/provider-cursor/src/server/adapter.ts:240-252, 3190`                                       |

---

## 5. Paths for `t3_submit_output` that need no MCP server

stead's only must-have tool is the structured-result channel (§1). Native alternatives:

| Harness     | Native structured result                                                                                                                                           | Source                                                                         |
| ----------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------ | ------------------------------------------------------------------------------ |
| Claude Code | `--json-schema <schema>`: "JSON Schema for structured output validation (only works with --print)". The control protocol's `initialize` also carries `jsonSchema`. | `claude --help`; file `06` line 121                                            |
| Codex       | `turn/start` `outputSchema` (`ClientRequest__TurnStartParams`)                                                                                                     | `T3/packages/effect-codex-app-server/src/_generated/schema.gen.ts:42104-42113` |
| pi          | An extension can `pi.registerTool` a submit tool directly                                                                                                          | `PI/docs/extensions.md`                                                        |
| ACP agents  | None in ACP v1. They need an MCP tool (stdio or http) or MCP-over-ACP (unstable).                                                                                  | §4                                                                             |

Trade-off: native schemas skip a network server and token. But stead would then need one result path per harness, and T3's re-prompting on a misfit ("call `t3_submit_output` again with a corrected result", `T3/apps/server/src/workflows/workflowAgent.ts:418-419`) has to be rebuilt for each. Whether Claude's `jsonSchema` re-prompts by itself was **not checked**.

---

## 6. Trade-offs for the grilling ticket

1. **One HTTP MCP endpoint, or in-band per harness.**
   - _One endpoint:_ an `rmcp` Streamable HTTP server on loopback, or a Unix socket plus stdio bridge, with per-Thread bearer tokens. This is T3's model, and one tool implementation serves every harness and outside agents.
   - _In-band:_ Claude's `sdkMcpServers`/`mcp_message`, Codex's `dynamicTools`, pi's `registerTool`, and ACP stdio. This needs no listening socket and no token, but means five adapters.
2. **Remote Environments.** The map says remote access is SSH or Tailscale only. Agents run next to their stead, so an agent-facing MCP endpoint can stay on loopback or a Unix socket. A stdio bridge (`hame mcp-bridge`) works for every harness, because ACP v1 requires stdio. Only outside agents on other machines would need a tailnet listener and OAuth.
3. **Tool exposure.** Claude, Codex and pi defer on the client side, so stead can list all its tools for them. ACP agents (agy) need a `tool_search` + `tool_call` proxy like T3's, built by hand on `rmcp`. The protocol has no standard for it (SEP-1821 closed). Codex ignores `list_changed` by default, so the "list more tools after a search" mode would not work for Codex.
4. **Protocol revision.** stead's server must answer `initialize` (`2025-11-25` and earlier) _and_ stateless `2026-07-28`. pi and Codex still start with `initialize` by default (Codex's `mcp_2026_07_28` is off; pi `mcp.md:109`). `rmcp` handles both.
5. **OAuth.** It is optional in the spec, and absent from `rmcp` and maintained crates. A spec-complete authorization server means protected-resource metadata, RFC 8414 metadata, PKCE, CIMD and/or DCR, `iss`, and audience checks. T3's subset is about 670 lines and skips refresh tokens. Static tokens cover every CLI checked.
6. **Events.** Final in the spec, an unmerged PR in `rmcp`, and no consumer among the driven harnesses. It is relevant only if stead's workflow engine subscribes to outside servers as triggers.
7. **Version churn.** `rmcp` released five versions in the three weeks before this research, and the 3.x line has several breaking renames (for example `stateful_mode` → `legacy_session_mode`, `CHANGELOG.md:535`). Pin exactly and budget for upgrades.

---

## 7. Unverified or inferred

- Serving `StreamableHttpService` over a Unix socket with hyper: an inference from it being a tower `Service`. Not built or tested.
- Claude's in-process SDK MCP servers (`sdkMcpServers` + `mcp_message`) driven from a non-TypeScript host: the control messages are documented in file `06`, but this pass did not probe them end to end.
- Copilot CLI `mcp-config.json` transports and header fields: not read.
- Whether Claude's `--json-schema` / `jsonSchema` retries when output does not fit the schema.
- Gemini CLI, FreeHand and opencode ACP MCP capabilities come from file `06`. They were not re-probed.
- `rmcp` PR #1489 contents are taken from its description. The code was not reviewed.

## 8. Source URLs

- rmcp on crates.io: https://crates.io/crates/rmcp ; repo https://github.com/modelcontextprotocol/rust-sdk
- rmcp Events PR: https://github.com/modelcontextprotocol/rust-sdk/pull/1489 ; issue https://github.com/modelcontextprotocol/rust-sdk/issues/1488
- rmcp auth examples: https://github.com/modelcontextprotocol/rust-sdk/blob/main/examples/servers/src/complex_auth_streamhttp.rs , `simple_auth_streamhttp.rs`; OAuth doc https://github.com/modelcontextprotocol/rust-sdk/blob/main/docs/OAUTH_SUPPORT.md
- SEP-3415 Events: https://github.com/modelcontextprotocol/modelcontextprotocol/blob/main/seps/3415-events-extension.md ; ext repo https://github.com/modelcontextprotocol/ext-events
- Extension support matrix: https://github.com/modelcontextprotocol/modelcontextprotocol/blob/main/docs/extensions/client-matrix.mdx
- MCP 2026-07-28 authorization: https://modelcontextprotocol.io/specification/2026-07-28/basic/authorization
- MCP 2026-07-28 tools: https://modelcontextprotocol.io/specification/2026-07-28/server/tools
- SDK tiers blog (Rust is Tier 1): https://github.com/modelcontextprotocol/modelcontextprotocol/blob/main/blog/content/posts/2026-10-30-ruby-sdk-tier-1.md
- Claude Code MCP docs: https://code.claude.com/docs/en/mcp
- Codex MCP docs: https://learn.chatgpt.com/docs/extend/mcp?surface=cli ; source `codex-rs/config/src/mcp_types.rs`, `codex-rs/features/src/lib.rs`, `codex-rs/utils/cli/src/config_override.rs` at https://github.com/openai/codex/tree/rust-v0.177.4
- Copilot CLI reference: https://docs.github.com/en/copilot/reference/cli-command-reference
- ACP schema: https://crates.io/crates/agent-client-protocol-schema/1.25.0
