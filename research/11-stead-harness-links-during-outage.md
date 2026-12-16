# What happens to a harness's links back to stead while stead is down (verified)

Versions: Claude Code 2.1.348 (`claude --version`), pi 1.10.0, T3 at tag v0.1.16 (commit 64fe9a6). agy 1.5.31 could not be run live. The original test kit is in `/tmp/stead-research/mcptest/`. I re-ran tests with new scripts in `/tmp/stead-research/verify-links/`. Doc snapshots are in `/tmp/stead-research/docs/`, fetched from `https://code.claude.com/docs/en/<page>.md` and `https://agentclientprotocol.com/protocol/<page>.md`. I added `https://agentclientprotocol.com/protocol/v1/cancellation.md`, saved in `verify-links/acpdl/`. All model calls used haiku. No test processes are left running, and the temporary config dirs are deleted.

## 1. Claude Code as an MCP client

**Docs** (`mcp.md:390-433`):
- **Remote server drops mid-session:** Claude tries to reconnect 5 times, starting at 1s and doubling each time (about 31s).
  - Interactive: the server shows as pending, then failed. It "can keep retrying for up to about a day" (`:400`). You can retry from `/mcp` with Reconnect or `/mcp reconnect all` (v2.1.284+, `:433`).
  - `-p` and the SDK: after a transient error, Claude "keeps retrying an HTTP or SSE server in the background… up to about half an hour".
- **Stdio server exits mid-session** (table at `:421`):
  - Interactive: the server is marked failed and only Reconnect in `/mcp` brings it back.
  - `-p` and the SDK: Claude "starts the server again the next time Claude calls one of the server's tools".
  - A stdio server's first connection is not retried.
- **No setting controls the reconnect count or backoff.** No env var in `env-vars.md` covers them, and `strings` on the binary shows no MCP reconnect variable.
- **Timeouts:**
  - `MCP_TIMEOUT` is the startup timeout, 30s by default (`env-vars.md:538`).
  - HTTP, SSE and connector servers have a 60s per-request timeout (`env-vars.md:539`).
  - A tool call with no response or progress fails after 30 min on stdio and 5 min on HTTP. `CLAUDE_CODE_MCP_TOOL_IDLE_TIMEOUT` (`env-vars.md:364`, `mcp.md:510`) or a per-server `timeout` changes this.
- **Notification stream on the v2 runtime** (`mcp.md:380-388`): Claude holds a stream open to servers on the newer protocol revision, to receive `list_changed`.
  - If the stream closes within 10s of opening, Claude reopens it at most 3 times, then stops for that connection.
  - If it lasted longer than 10s, after 5 reopens in an hour Claude waits about 6h before the next one.

**Measured** (✔ = I re-ran it):

| Case | While down | After restart |
|---|---|---|
| ✔ HTTP, server forgets the session id on restart (`SESS=1`), `-p` | Tool result `ECONNREFUSED: Unable to connect…`. Status stays `connected`. | The call gets a 404, Claude re-initializes, and the call succeeds (`verify-links/p_sess.log`). |
| HTTP, stateless (no session id), `-p` (original run) | `ECONNREFUSED` | The next call goes to the new process with no re-initialize. |
| ✔ HTTP stateless, interactive TUI (new) | `ECONNREFUSED` shown as "1 failed" | `tools/call` reached the new pid with no `initialize`. `/mcp` showed `✔ t` (`tui_http_nosess.log`). |
| ✔ HTTP with an open SSE GET stream, `-p` | At 5s the status is `pending` and calls return `MCP server "t" is not connected`. At about 65s it is `failed`, the tool is removed from the tool list, and calls return `No such tool available… can be tried again in 10 s`. | 3s after restart the call is still gated ("not tried again for 5 s"). Between the restart and the next call 17s later, the server log shows **no** connection attempts. Turn 5's init still reported `failed`, and that turn's call reconnected and succeeded (`p_sse.log`). |
| HTTP with SSE, interactive (original run) | `No such tool available` | Reconnected when the next call came in. `/mcp` showed `✔ t`. |
| ✔ stdio, SIGKILL, `-p` | — | The next call starts a new process, which initializes and answers (`p_stdio.log`). |
| ✔ stdio, SIGKILL, interactive | The tool is removed and `/mcp` shows `✘ t`. | Never restarted (`tui_stdio2.log`). |
| ✔ stdio that **exits cleanly with code 0**, interactive (new) | Same as SIGKILL: `✘ t`, and the model says the server "failed to connect". | Never restarted (`tui_exit.log`). |
| ✔ stdio respawned in `-p`, but the new process waits 45s before serving (new) | — | Call fails at 30.9s with `MCP tool call for 't' timed out connecting` (`slow_45.log`). |

What this means for stead:
- A plain HTTP endpoint with no SSE stream survives an outage of any length. That holds whether it is stateless or answers 404 for an unknown session. Calls made while stead is down fail, and the model sees the error.
- Holding an SSE stream open leads to "failed" after about 31s, with the tool removed and retries gated. Recovery then depends on Claude calling a tool that is no longer in its list.
- If a stdio server exits for any reason, it is gone for the rest of a TUI session.

## 2. Requests left unanswered

**Claude `can_use_tool`:**
- The docs say "The callback can stay pending indefinitely" (`agent-sdk_user-input.md:22`).
- ✔ **Re-run:** a `Write` request sat unanswered for 150s with no effect. A second `initialize` returned `pending_permission_requests` holding the same `request_id`. Answering deny ended the turn, and no file was written (`verify-links/perm.out`).
- This matches `reinitialize()` "after a transport gap" (`agent-sdk_typescript.md:728`) and the `pending_permission_requests` field (v2.1.268+, `:946-950`). Answers must be idempotent per request id.
- The docs also offer a `defer` decision from a `PreToolUse` hook, so the process can exit and resume later (`user-input.md:22`).

**SDK hook callbacks** (`agent-sdk_hooks.md:235, 829-846`):
- They use the command-hook defaults: 600s for most events, 30s for `UserPromptSubmit`, `Interrupt` and `Pre`/`PostModelSwitch`, 10s for `MessageDisplay`, and a shared 1.5s for `SessionEnd`.
- What a timeout does depends on the event:
  - `PreToolUse` **blocks** the call (v2.1.210+, `:833-835`).
  - `UserPromptSubmit` and `UserPromptExpansion` block the prompt, and the session continues.
  - `Stop` and `SessionStart` count as no decision.
  - `PreModelSwitch` blocks.
  - `WorktreeCreate` fails.
  - `PostToolUse`, `Notification` and `PreCompact` continue.
- I found no documented redelivery of a `hook_callback`.

**pi RPC extension UI:**
- `select`, `confirm` and `input` go through `createDialogPromise` (`dist/modes/rpc/rpc-mode.js:52-83`). It arms `setTimeout` only when `opts.timeout` is set, and it also resolves on abort (`docs/rpc-extension-ui.md:7-10`).
- **`editor` (`:179-195`) bypasses that helper and has no timeout at all.**
- Responses are matched against the in-memory `pendingExtensionRequests` map (`:624-635`). No RPC command lists or re-sends pending requests (I checked the `case` list from `:315` onward). A missed request can only be recovered from the holder's spool.

**ACP:**
- None of the fetched pages defines a timeout for requests from the agent to the client. "Building a timeout" (`terminals.md:259`) is about terminal commands.
- On `session/cancel`, the client MUST answer pending permission requests with `cancelled` (`prompt-turn.md:667`).
- **The original report missed `$/cancel_request` (`protocol/v1/cancellation`).**
  - Either side MAY cancel an outstanding request with it.
  - An agent that cancels internally ("an internal timeout fires") SHOULD send error `-32800`.
  - So an agent is allowed to time out its own requests. The spec doesn't say when.

## 3. Claude command hooks

- **Defaults** (`hooks.md:937-941`):
  - `command`, `http` and `mcp_tool` hooks get 600s. `prompt` hooks get 30s and `agent` hooks 60s.
  - `UserPromptSubmit`, `Interrupt` and the model-switch events get 30s, and `MessageDisplay` gets 10s.
  - All `SessionEnd` hooks share 1.5s.
- **Failure handling:**
  - Exit codes other than 0 or 2, failing to start, and invalid JSON are non-blocking, and the action goes ahead (`:833`, `:1020-1026`).
  - A `PreToolUse` timeout "doesn't block the tool call" (`:945`).
  - `"onFailure": "block"` (v2.1.295+, `:979`) makes a failure act like exit 2.
- **Where `onFailure` has no effect** (`:1030-1031`):
  - `Stop`, `SubagentStop`, `TaskCompleted` and `TeammateIdle` hooks. Exit 2 on these sends Claude back to keep working.
  - `async` and `asyncRewake` command hooks.
- Exit 2 with blank stdout and stderr containing "No such file" or "can't open" counts as a missing script, so it is non-blocking. This applies to `Stop`, `SubagentStop`, `TaskCompleted`, `TeammateIdle` and plugin `UserPromptSubmit` hooks (`:849`).
- `http` hooks (connection fails or the status is not 2xx) and `mcp_tool` hooks (server not connected) count as failures in the same way (`:1022-1023`). So pointing a hook directly at stead fails open unless `onFailure: block` is set.

## 4. pi 1.10.0: MCP and extensions

- **MCP is built in, over stdio and streamable HTTP.** SSE is rejected (`docs/mcp.md:3, 66, 82`). Config lives in `~/.pi/agent/mcp.json` and `.pi/mcp.json` (`:32`). The per-request timeout is 60s and progress notifications reset it (`:70`).
- **Reconnect is lazy** (`dist/extensions/mcp/runtime.js`):
  - A closed transport sets `disconnected` (`:380-388`).
  - Every call goes through `getClient()`, which reopens the connection when it isn't `connected`. There is no gating window (`:179-188`).
  - HTTP connection attempts retry after 250ms and 1000ms on transient errors. Stdio attempts are not retried (`:22, 274, 299`).
  - **Tool calls are never retried** (`:208-209`, `docs/mcp.md:277`), except once on a new session after a 404 for an expired session (`:222-228`).
  - So an HTTP outage longer than about 1.25s fails the call.
- **Tested** (original run; logs in `mcptest/pi-*.log`; model `cliproxyapi/openrouter/anthropic/claude-haiku-5.5`):
  - stdio killed: the next call starts a new pid and succeeds.
  - HTTP down: `fetch failed`, `isError=true`.
  - HTTP with the session lost on restart: 404, `initialize`, then the call goes through.
- **Extensions** are TypeScript modules running in-process with Node built-ins (`docs/extensions.md:7, 184`). `pi.registerMcpServer` hands the connection to pi's own MCP client (`:2831-2840`).
- **T3's pi bridge** (`packages/provider-pi/src/server/mcpExtensionSource.ts`):
  - It is a hand-written `fetch` client that throws on any non-OK status (`:287-306`).
  - It doesn't re-initialize after a 404.
  - It retries the connection only at `session_start` (`:710-728`, `:786-793`).

## 5. Which links need a reconnecting local proxy

**Needs one:**
- **Claude TUI with a stdio MCP server.** If the server exits, cleanly or not, it stays dead for the session.
  - A shim must stay alive when stead goes away and reconnect to stead behind it.
  - While stead is down, it can hold calls for up to the stdio idle limit (30 min) or return errors.
- **Any newly spawned stdio shim in `-p` mode** must answer `initialize` and `tools/list` within about 30s even while stead is down (tested), for example from cached tool definitions.
- **pi extensions that talk to stead directly.** Recovery is whatever the extension's author coded.

**Survives without one:**
- Claude `-p` with stdio, given the caveat above.
- Claude HTTP in either mode, with no SSE stream (return 405 to GET), stateless or answering 404 for unknown sessions.
- pi MCP over stdio or HTTP. Calls fail during the outage, and the first call after stead returns reconnects.

**Rides out the outage only if the holder spools output and stead replays requests after restart:**
- Claude `can_use_tool`: it has no timeout, and `initialize` delivers pending requests again.
- pi `select`, `confirm` and `input` without `opts.timeout`, and pi `editor` always.
- ACP requests, unless the agent cancels them itself.

**Bounded by Claude's own timeouts, which a proxy can't extend:**
- SDK hook callbacks: a `PreToolUse` callback blocks the tool after 600s, and a `UserPromptSubmit` callback blocks the prompt after 30s.
- Command, http and mcp_tool hooks fail open unless `onFailure: block` is set.

## Unverified
- Whether a missed SDK `hook_callback` is ever sent again.
- Whether agy times out or cancels its own requests to the client (`$/cancel_request`). It couldn't be run.
- Claude: the real background-retry schedule after "failed" (docs: about 30 min in `-p`, about a day interactive). In about 17-34s after restart, none was seen. Also untested: outages longer than about 70s, and whether the v2 stream for newer-revision servers triggers the same failed/gating path.
- Claude interactive with HTTP and SSE: I didn't re-run it. Its log fits a reconnect triggered by the call (no attempts in the 34s between restart and the call).
- pi with a stateless (2026-07-28) server: per the source, a failed `subscriptions/listen` stream only stops tool-change watching (`runtime.js:392-421`). Not tested.

## Verification notes
1. **Refuted:** "the `-p` SSE case reconnected on its own within about 8s". On re-run, the server log shows no connection attempts between restart and the next tool call 17s later, and that turn's init still said `failed`. Reconnection was triggered by the call once the gate window had passed.
2. **Corrected:** the pi claim "retried twice" applies to HTTP *connection* attempts (250ms and 1s). The original report left out that tool calls are not retried (`docs/mcp.md:277`, `runtime.js:208-228`).
3. **Corrected:** pi `editor` dialogs never time out. The original report said all dialogs time out when `opts.timeout` is set.
4. **Added:** ACP `$/cancel_request` and agent-side internal timeouts.
5. **Added:** what a timed-out `UserPromptSubmit` SDK callback does, the extra hook events `onFailure` ignores, and that `http` and `mcp_tool` hooks fail open.
6. **Added:** the v2 notification-stream reopen limits (`mcp.md:380-388`).
7. **Resolved previously unverified items:**
   - A clean stdio exit in the TUI behaves the same as SIGKILL.
   - TUI with stateless HTTP recovers.
   - In `-p`, a respawned stdio server that is slow to initialize fails at about 30s.
8. **Minor:**
   - The pi model was `cliproxyapi/openrouter/…`.
   - The `user-input.md` citation is line 22, not 23.
   - The status in the SSE run reached `failed` by about 65s, not "at 60s".
   - The other citations checked out (within a line or two).