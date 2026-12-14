# 06: Harness control-protocol parity matrix

Facts only, no decisions. Researched 2026-12-14. For each harness this file covers what the interactive CLI can do and which of those things a program can reach headlessly. It also records how T3 Code v0.1.16 reaches each feature, how Toad and Zed reach the same features over ACP, and which Rust crates exist for each protocol.

Legend for matrix cells: **Y** = reachable programmatically through a documented or typed wire message (the name is given). **P** = partial. **N** = not reachable headlessly. **?** = UNVERIFIED (not confirmed from a primary source in this pass).

## 0. Sources and probes

| Source | What | Where |
|---|---|---|
| T3 Code source | tag `v0.1.16` | `/tmp/t3code-research/repo` (paths below are relative to it) |
| Claude Agent SDK | npm `@anthropic-ai/claude-agent-sdk@0.3.347` (dist-tag latest; `package.json` `claudeCodeVersion: "2.1.347"`), unpacked with `npm pack` into the empty dir `/tmp/rp6-sdk` | `/tmp/rp6-sdk/package/sdk.d.ts`, `sdk.mjs` |
| T3's pinned SDK | `@anthropic-ai/claude-agent-sdk ^0.3.321`, `@cursor/sdk 1.5.5`, `@opencode-ai/sdk ^1.3.15` | `apps/server/package.json:37,39,93` |
| ACP schemas | GitHub release assets `schema-v1.38.0` (Latest, 2026-12-11) and `schema-v2.0.0-beta.7` (pre-release, 2026-12-11) | `gh release download` into `/tmp/rp6-acp/` |
| T3's ACP codegen pin | v2 `schema-v2.0.0-alpha.3`, v1 `schema-v1.35.0`, both from `schema.unstable.json` | `packages/effect-acp/scripts/generate.ts:16-17,99-100` |
| T3's Codex codegen pin | upstream commit `687a119f…` of `openai/codex/codex-rs/app-server-protocol` | `packages/effect-codex-app-server/scripts/generate.ts:16-19` |
| Local probes (read-only, no model calls) | `claude` 2.1.346 `initialize` control request in an empty temp dir (`--setting-sources project --strict-mcp-config`); `agy` 1.5.28 `agy acp` `initialize` + `session/new`; `pi` 1.10.0 `--mode rpc --no-session --offline` `get_state`/`get_available_models`/`get_available_thinking_levels`/`get_commands` | outputs in `/tmp/rp6-scripts/{claude-init,agy-acp,pi-rpc}.jsonl` |
| Not installed locally | codex, gemini, opencode, cursor-agent/grok, copilot, amp, freehand | docs and source only |

---

## 1. Harness × programmatic surface summary

| Harness | Programmatic surfaces | Framing | Version checked | T3 v0.1.16 integration | ACP Registry entry (`cdn.agentclientprotocol.com/registry/v1/latest/registry.json`, fetched 2026-12-14) |
|---|---|---|---|---|---|
| **Claude Code** | (a) `claude -p --output-format stream-json --input-format stream-json` with bidirectional `control_request`/`control_response`, which is the same wire the Agent SDK uses; (b) the Agent SDK (TS/Python), which spawns (a); (c) ACP via the third-party adapter `@agentclientprotocol/claude-agent-acp` | NDJSON over stdio | CLI 2.1.346; SDK 0.3.347 | Native `ClaudeAdapterV2` over the TS Agent SDK `query()` (`apps/server/src/orchestration-v2/Adapters/ClaudeAdapterV2.ts`) | `claude-acp` 0.117.1 (adapter, binary + npx) |
| **Codex** | `codex app-server` JSON-RPC (stdio default; also `unix://`, `ws://IP:PORT`) | JSON-RPC 2.0 lines | upstream main, release `rust-v0.178.0-alpha.7` | Native `CodexAdapterV2` over generated `effect-codex-app-server` | `codex-acp` 2.15.0 (`@agentclientprotocol/codex-acp`, built on app-server) |
| **Antigravity (`agy`)** | (a) `agy -p --output-format stream-json [--input-format stream-json]`; (b) `agy acp` (ACP v1 stdio, `--process-per-session`) | NDJSON / JSON-RPC | 1.5.28 (local `agy --help`) | ACP *flavor* over the shared ACP adapter (`AntigravityAdapterV2.ts`, `apps/server/src/provider/acp/Antigravity*.ts`) | `antigravity-acp` 1.5.29 (binary) |
| **Gemini CLI** | `gemini --acp` (formerly `--experimental-acp`) | JSON-RPC | nightly v0.75.0 (2026-12-14) | No dedicated driver; generic ACP Registry adapter | `gemini` 0.73.0 (`npx @google/gemini-cli --acp`) |
| **pi** | `pi --mode rpc` (JSONL commands/responses/events); `--mode json`; in-process TS SDK | strict LF-delimited JSONL | 1.10.0 (local) | Native adapter `packages/provider-pi` (spawns `--mode rpc`) | `pi-acp` 0.0.36 (third-party adapter) |
| **Microsoft FreeHand** | `freehand -p TASK [--json]`; `freehand acp` (ACP v1 only) | NDJSON / JSON-RPC | v0.1.5 preview (2026-12-10) | **None** (T3's `fx` provider is a different product, `fx.sh`; any relationship is UNVERIFIED) | **Not listed** |
| **opencode** | HTTP server (`opencode serve`, OpenAPI 3.1 at `/docs/openapi.json`; SSE events) and `opencode acp` | HTTP+SSE / JSON-RPC | registry 2.5.1 | Native adapters over `@opencode-ai/sdk` (`packages/provider-opencode/src/server/adapter.ts` for 1.x, `.../v2/adapter.ts` for 2.x) | `opencode` and `opencode-v2` 2.5.1 (binary) |
| **Cursor CLI** | Cursor was renamed **Grok Build** on 2026-11-30 (official `grok.com/news/cursor-is-now-grok-build`, see §12). Legacy `agent acp` / `cursor-agent acp`; now `grok agent stdio` (ACP) and `grok -p --output-format streaming-json`; `@cursor/sdk` | JSON-RPC / NDJSON | registry `cursor` 2026.12.10, `grok-build` 1.0.112 | Native adapter over `@cursor/sdk` 1.5.5 in a worker (`packages/provider-cursor/src/server/CursorAgentSdk*.ts`), branded "Grok Build" (`docs/user/providers-grok.md`) | `cursor` (binary), `grok-build` (`npx @xai-official/grok agent stdio`) |
| **Copilot CLI** | `copilot --acp [--stdio \| --port N]`; **Microsoft Copilot SDK** (protocol-4 JSON-RPC to the Copilot runtime, in-process C ABI or spawned stdio/TCP) | JSON-RPC | registry 1.0.125; SDK crate `copilot-sdk` 2.0.13 | **None** (generic ACP Registry only) | `github-copilot-cli` 1.0.125 (`npx @github/copilot --acp`) |
| **Amp** | `amp -x --stream-json [--stream-json-input] [--stream-json-thinking]` (Claude-compatible shape) | NDJSON | docs as of 2026-12-14 | **None** | `amp-acp` 0.13.0 (third-party adapter, tao12345666333/amp-acp) |

---

## 2. Parity matrix (feature × harness)

### 2a. Claude Code, Codex, Antigravity, Gemini CLI, pi

| Feature | Claude Code (stream-json + control protocol) | Codex (app-server) | Antigravity (`agy acp`; stream-json noted) | Gemini CLI (`--acp`) | pi (`--mode rpc`) |
|---|---|---|---|---|---|
| List models | **Y**: `initialize` response `models[]` (`ModelInfo` has `supportedEffortLevels`, `supportsAutoMode`, `supportsFastMode`; `sdk.d.ts:1585-1625`); `list_models` control (`sdk.d.ts:5396-5401`). Probe returned `default, opus, fable, sonnet, haiku`, each with `low..max` | **Y**: `model/list` (Model has `supportedReasoningEfforts`, `serviceTiers`, `inputModalities`; `schema.gen.ts:30465`) | **Y**: `session/new` → `configOptions` category `model` (probe: 8 models) and legacy `models.availableModels`; also `agy models` CLI | **P**: `newSession` returns models; switch via `unstable_setSessionModel` (`packages/cli/src/acp/acpRpcDispatcher.ts:227`) | **Y**: `get_available_models` (probe: 438 models with `cost`, `contextWindow`, `reasoning`) |
| Switch model mid-session | **Y**: `set_model` control (`sdk.d.ts:5958-5966`) | **Y**: `turn/start.model` ("for this turn and subsequent turns"); `thread/settings/update` | **Y**: `session/set_config_option` (model) | **Y**: `unstable_setSessionModel` | **Y**: `set_model`, `cycle_model` |
| Effort / thinking | **Y**: `apply_flag_settings {effortLevel}` (low…max; `sdk.d.ts:3420-3455`); `set_max_thinking_tokens` (budget and `thinking_display`); spawn flags `--effort`, `--thinking`, `--max-thinking-tokens` | **Y**: `turn/start.effort`, `summary` (reasoning summary), `serviceTier` | **Y**: config option category `thought_level` (probe: `low, high`); CLI `--effort none…max` | **?** No thought option found in ACP code | **Y**: `set_thinking_level`, `get_available_thinking_levels` (probe: `low, medium, high`) |
| Permission/approval modes | **Y**: `set_permission_mode` with `default, acceptEdits, bypassPermissions, plan, dontAsk, auto` (`sdk.d.ts:2805`) | **Y**: `turn/start.approvalPolicy`, `sandboxPolicy`, `approvalsReviewer`; `permissionProfile/list` | **Y**: config option `mode`: `default, accept-edits, plan` (probe); `--dangerously-skip-permissions` at launch | **Y**: `setSessionMode` with `default, autoEdit, yolo, plan` (`acpUtils.ts:271-289`) | **N natively**: pi has no approval system. T3 injects an extension that hooks `tool_call` and asks via extension-UI `confirm` (`packages/provider-pi/src/server/adapter.ts:538-541`, `mcpExtensionSource.ts:603`) |
| Approval requests | **Y**: CLI→host `can_use_tool` (with `permission_suggestions`, `decision_reason_type`, `blocked_path`; `sdk.d.ts:5580-5600`) when spawned with `--permission-prompt-tool stdio` | **Y**: server requests `item/commandExecution/requestApproval`, `item/fileChange/requestApproval`, `item/permissions/requestApproval`, `mcpServer/elicitation/request`, `item/tool/requestUserInput` (`meta.gen.ts:118-130`) | **Y**: `session/request_permission` | **Y**: `session/request_permission` (MCP origin in `_meta['gemini-cli'].mcp`) | **P**: only through an extension's `extension_ui_request` (`confirm`/`select`/`input`/`editor`) |
| Plan mode | **Y**: permission mode `plan`; `initialize.planModeInstructions`; plan hand-off arrives as `can_use_tool` for ExitPlanMode (UNVERIFIED tool name in 0.3.347) | **Y**: `turn/start.collaborationMode {mode: plan\|default}` (`schema.gen.ts:15629,56451`); events `turn/plan/updated`, `item/plan/delta` | **Y**: mode `plan`; `/plan` advertised command | **Y**: mode `plan` when `config.isPlanEnabled()` | **N**: T3 rejects plan mode for pi ("Pi does not support dedicated Plan mode"; `adapter.ts:520-521`) |
| Slash commands: enumerate | **Y**: `initialize.commands[]` (`SlashCommand {name, description, argumentHint, aliases, builtin}`; `sdk.d.ts:10808-10830`); `system/commands_changed` message. Probe: 49 commands advertised, 48 with `builtin:true` plus 1 plugin skill (see §3.6) | **P**: no built-in command list. `skills/list` (skills), `plugin/list`, `app/list`. TUI built-ins live only in `codex-rs/tui/src/slash_command.rs` | **Y**: `available_commands_update` (probe: `goal, compact, schedule, browser, plan` + skills) | **Y**: `available_commands_update` with ACP-specific registry `about, extensions, help, init, memory, restore` (`packages/cli/src/acp/commands/`) | **Y**: `get_commands`, extension, prompt-template and skill entries (`skill:` prefix). "Built-in TUI commands (/settings, /hotkeys, etc.) are not included" (`docs/rpc-commands.md` §get_commands) |
| Slash commands: execute | **Y**: send `/name args` as a user message (built-ins marked `builtin`). Some built-ins are refused in SDK mode (see §14) | **P**: RPC equivalents (`review/start`, `thread/compact/start`, `thread/fork`, …); skills via `UserInput {type: "skill"}` | **Y**: prompt text `/name` | **Y**: prompt text | **Y**: `prompt` with `/name` |
| Skills | **Y**: listed in `commands`; `initialize.skills` allow-list; `reload_skills` control | **Y**: `skills/list`, `skills/config/write`, `skills/extraRoots/set`, `UserInput.skill` | **Y**: skills appear as commands (probe) | **?** | **Y**: `skill:*` commands; `--skill` launch flag |
| MCP server config | **Y**: `mcp_set_servers`, `mcp_status`, `mcp_toggle`, `mcp_reconnect`, `mcp_read_resource`, `mcp_call`; in-process SDK servers via `mcp_message`; `--mcp-config`/`initialize.mcpServers` (with `--await-initialize`) | **Y**: `mcpServerStatus/list`, `config/mcpServer/reload`, `mcpServer/oauth/login`, `mcpServer/tool/call`, `mcpServer/resource/read`, `config/value/write` | **Y**: `session/new.mcpServers` (http only per `mcpCapabilities`); global `~/.gemini/config/mcp_config.json` | **Y**: `session/new.mcpServers` (http and sse) | **P**: `pi mcp` CLI and `/mcp` (TUI); T3 injects its MCP tools through an extension (`mcpInjection.ts`) |
| Subagent events | **Y**: `system/task_started`, `task_progress`, `task_updated`, `task_notification`; `parent_tool_use_id`; `initialize.forwardSubagentText`, `agentProgressSummaries`; `stop_task`, `background_tasks`, `get_task_output` | **Y**: subagent work appears as `collabAgentToolCall` thread items and sub-agent session sources `subAgent`, `subAgentReview`, `subAgentCompact`, `subAgentThreadSpawn`, `subAgentOther` (T3 pin `schema.gen.ts:444-457,32941`). `multiAgentMode` (`explicitRequestOnly`/`proactive`/`{custom}`) is on upstream-main `ThreadStartParams`/`TurnStartParams` (`codex-rs/app-server-protocol/schema/json/v2/*.json`) but **not** in T3's pinned schema, which only has `Model.multiAgentVersion` | **P**: T3 reads batched child work from Antigravity session files (`AntigravityChildWork.ts`). ACP `subagent_update` is in stable v1.38, but agy 1.5.28 did not advertise it | **?** | **P**: the extension-based `subagent` example only |
| Steering / queueing mid-turn | **Y**: write another `SDKUserMessage` with `priority: 'now'\|'next'\|'later'` (`sdk.d.ts:7440`); `cancel_async_message`; `interrupt.cancel_queued` | **Y**: `turn/steer {expectedTurnId}`; `thread/queue/changed` notification | **Y** (≥1.5.0): a second `session/prompt` during a turn steers (`AntigravityAcpSupport.ts:83-91`) | **N**: ACP v1 prompt blocks; no steer | **Y**: `steer`, `follow_up`, `prompt.streamingBehavior`, `clear_queue`, `set_steering_mode`, `set_follow_up_mode` |
| Interrupt | **Y**: `interrupt` → `{still_queued, cancelled}` (`sdk.d.ts:5358-5395`) | **Y**: `turn/interrupt` | **Y**: `session/cancel` | **Y**: `session/cancel` | **Y**: `abort`, `abort_bash`, `abort_retry` |
| Compaction | **Y**: send `/compact`; `compact_boundary` message; `/autocompact` advertised | **Y**: `thread/compact/start`; `thread/compacted` notification | **Y**: `/compact` command; ACP `compaction_update` (stable v1.38) | **?** | **Y**: `compact {customInstructions}`, `set_auto_compaction` |
| Rewind / fork | **P**: `rewind_files` (files only); conversation via spawn `--resume-session-at <uuid>`, `--fork-session`; SDK JS `forkSession({upToMessageId})` copies transcript files (`sdk.d.ts:927-941`). The CLI also has a **`rewind_conversation`** control request (the probe advertised capability `rewind_replaces_restart_v1`, documented as "the rewind_conversation control request honors replaces_restart", `sdk.d.ts:7098`), but it is **not** in the public `SDKControlRequestInner` union and its shape is UNVERIFIED | **Y**: `thread/fork {lastTurnId, excludeTurns}`, `thread/revert {beforeTurnId}` | **Y**: `session/fork` (advertised in `sessionCapabilities.fork`) | **N** (`sessionCapabilities` only `close`) | **Y**: `fork {entryId}`, `clone`, `get_fork_messages`, `get_tree`, `switch_session` |
| Images / attachments | **Y**: Messages-API content blocks (`image`, `document`) in `SDKUserMessage.message` | **Y**: `UserInput` variants `text, image, localImage, audio, localAudio, mention, skill`; `thread/attachment/*` | **Y**: `promptCapabilities {image, audio, embeddedContext}` | **Y**: `{image, audio, embeddedContext}` | **Y**: `prompt.images[]` (base64) |
| Usage / cost / rate limit | **Y**: `result.total_cost_usd`, `usage`, `modelUsage`; `rate_limit_event` (`SDKRateLimitInfo` five_hour/seven_day…; `sdk.d.ts:6601-6640`); `get_usage` (experimental); `get_context_usage`; `get_session_cost` | **Y**: `thread/tokenUsage/updated`; `account/rateLimits/read` and `/updated`; `account/usage/read` | **Y**: ACP `usage_update` (probe); quota via `agy usage` CLI (T3 reads it; `antigravityUsageReader.ts`) | **Y**: `usage_update` and per-turn `usage` (`acpSession.ts:397-545`) | **Y**: `get_session_stats`; model `cost` metadata |
| Hooks | **Y**: `initialize.hooks` registers callbacks; CLI→host `hook_callback`; `hook_started/progress/response` messages (`--include-hook-events`); `get_hooks_listing` | **Y**: `hooks/list`; `hook/started`, `hook/completed` | **?** | **?** (settings-based hooks; not exposed via ACP) | **Y**: extensions are the hook mechanism (`pi.on("tool_call", …)`) |
| Session list / resume | **Y**: spawn `--resume`, `--continue`, `--session-id`; SDK JS `listSessions`, `getSessionMessages`, `getSubagentMessages`, `renameSession`, `tagSession`, `archiveSession`, `deleteSession` read/write local transcripts (`sdk.d.ts:153-1306`) | **Y**: `thread/list`, `thread/read`, `thread/resume`, `thread/turns/list`, `thread/archive` | **Y**: `session/list`, `session/load`, `session/resume`, `session/close` | **P**: `loadSession` only | **Y**: `switch_session`, `new_session`, `get_messages`, `get_entries`; `--session`, `--continue` |

### 2b. FreeHand, opencode, Cursor/Grok Build, Copilot, Amp

| Feature | Microsoft FreeHand (`freehand acp` / `-p --json`) | opencode (HTTP API / `opencode acp`) | Cursor → Grok Build (`agent acp`/`grok agent stdio`; `@cursor/sdk`) | Copilot (`copilot --acp`; Copilot SDK) | Amp (`-x --stream-json`) |
|---|---|---|---|---|---|
| List models | **N** over ACP ("ACP model/mode selectors are not exposed in this version", `docs/acp.md`); `freehand models` CLI | **Y**: `GET /api/model`, `/api/provider` (T3 uses `client.model.list`, `client.provider.list`); ACP config option `model` | **P/?**: `@cursor/sdk` catalog (T3 `CursorSdkCatalog.ts`); ACP not documented on docs.grok.com | ACP: **P**: no model config option is documented, but `/model` is in the advertised built-in ACP command set (`docs.github.com/en/copilot/reference/copilot-cli-reference/acp-server`; the earlier quote "Model: not covered" does not appear on that page); SDK: **Y** `models.list`, `session.model.list` | **N** (not documented) |
| Switch model mid-session | **N** over ACP (issue #350 per release notes); `/model` interactive only; `-p --model` per run | **Y**: `POST /api/session/{id}/model` (`client.session.switchModel`); ACP `session/set_config_option` | **Y** in T3 via SDK (`supportsModelSwitchInSession: true`, `provider-cursor/src/server/adapter.ts:91`) | SDK: **Y** `session.set_model` / `session.model.switchTo` | **N** |
| Effort / thinking | **N** over ACP; `-p --effort` per run | **Y**: ACP config option `effort` for models with variants (opencode ACP docs) | **?** | ACP: server-start only (`--effort`/`--reasoning-effort`); SDK: **Y** `session.model.setReasoningEffort` | **N** (`--stream-json-thinking` only shows thinking) |
| Permission modes | **N**: "no sandbox and no approval prompt" | **Y**: ACP `mode`/`session/set_mode` (primary agents); HTTP `switchAgent`, `permission.list/reply` | **P**: T3 maps modes onto SDK sandbox on/off (`docs/user/providers-grok.md:25`) | SDK: **Y** `session.permissions.setMode`, `setApproveAll`, `session.mode.set`; ACP: launch flags | **N** (Amp does not ask by default; `--dangerously-allow-all`) |
| Approval requests | **N** ("no … ACP permission-request mechanism") | **Y**: ACP `session/request_permission` (allow once / always / reject); HTTP `permission.reply` | **N** in T3 (`supportsCommandApproval: false`, `adapter.ts:137`) | SDK: **Y** permission handler callbacks; ACP: **Y** `session/request_permission` | **N** |
| Plan mode | **N** | **P**: via the `plan` agent (mode) | **Y** in T3 (`emitsProposedPlan: true`); `cursor/create_plan` ACP extension (third-party cheatsheet, UNVERIFIED) | SDK: **Y** `session.plan.read/update/delete`; ACP: `/plan` command | **?** (`--mode` exists; values UNVERIFIED) |
| Slash commands: enumerate | **N** over ACP ("slash commands are not advertised", #362) | **Y**: `GET /api/command` (`client.command.list`); ACP `available_commands_update` (built-in `/compact`, directory commands, skills) | **?** | ACP: **Y** `available_commands_update` (full snapshots; refreshed when skills load); SDK: **Y** `session.commands.list` | **N** |
| Slash commands: execute | `-p "/name"` only for message-type commands ("Freehand's own commands … are interactive only", usage.md §Headless runs) | **Y**: `POST /api/session/{id}/command` | **?** | ACP: send as prompt (informational ones such as `/usage` don't invoke the model); SDK: `session.commands.execute/invoke/enqueue` | **N** |
| Skills | **P**: model is told about skills; `/skills` interactive | **Y**: `GET /api/skill` (`client.skill.list`) | **Y** T3 `provider-cursor/src/server/skills.ts` (SDK) | SDK: **Y** `session.skills.list/enable/disable/reload`, `SkillProvider` | **?** |
| MCP config | **Y** over ACP: session-scoped stdio and streamable-HTTP `mcpServers` | **Y**: `client.mcp.add/remove/status`; ACP stdio+http in session requests | **P**: SDK loads `~/.cursor/mcp.json` | SDK: **Y** `session.mcp.*` (enable/disable/oauth/listTools); ACP: `session/new.mcpServers` | **N** at runtime (`system/init.mcp_servers` reports status) |
| Subagent events | **N** | **Y**: child sessions (`client.session.children`); usage excludes children (ACP doc) | **Y** in T3 (`supportsSubagents: true`) | SDK: **Y** `session.fleet.start`, `session.tasks.*` | **Y**: `parent_tool_use_id`, `system/subagent_finished`, `subagent_tool_use_id` |
| Steering / queueing | **N** headless ("headless runs never use it"); ACP rejects a second prompt in a busy session | ACP: **N** (second `session/prompt` errors); HTTP: **Y** in T3 (`supportsActiveSteering: true`, `v2/adapter.ts:163`; `promptAsync`) | **Y** in T3 (text only; attachments restart the run) | SDK: **Y** `session.queue.appendSteering`, `queue.*` | **Y**: input `{"type":"user","steer":true,…}` |
| Interrupt | **Y**: ACP `session/cancel`; `-p` exits 130 on interrupt | **Y**: `POST /api/session/{id}/interrupt`; ACP `session/cancel` | **Y** (T3 `supportsInterrupt: true`) | **Y**: SDK `session.abort` / `interruptMainTurn`; ACP `session/cancel` | **?** (no control message documented) |
| Compaction | **P**: model self-manages context; optional auto-compaction; JSON events `compaction_*` | **Y**: `POST /api/session/{id}/compact` (`client.session.compact`/`summarize`) | **?** | SDK: **Y** `session.history.compact`, `setCompactionConfig` | **N** |
| Rewind / fork | **N** over ACP/`-p` (`/undo`, `/fork` interactive; `--resume ID --fork` from the shell) | **Y**: `fork`, `revert/stage`, `revert/commit`; ACP `session/fork` | **P**: T3 rollback **Y**, fork via portable handoff (`canForkThread: false`) | SDK: **Y** `session.history.rewind/listRewindPoints/truncate`, `sessions.fork` | **N** |
| Images | **Y** ACP: ≤8 PNG/JPEG/GIF/WebP per prompt | **Y** (ACP: images yes, audio ignored) | **Y** | **Y**: SDK `MessageOptions.with_attachments` | **Y**: input `image` blocks (base64) |
| Usage / cost | **P**: `-p --json` `result.usage`; `/usage` interactive | **Y**: message tokens/cost; `/api/experimental/usage/limits` (T3) | **Y** in T3 (`accountUsage.ts`) | SDK: **Y** `session.usage.getMetrics`, `session.quota.get`, `account.getQuota` | **P**: `usage` tokens on assistant/result; no cost field |
| Hooks | **?** | **P**: plugins (UNVERIFIED wire surface) | **?** | **Y**: SDK session hooks (`sessions.reloadPluginHooks`; hook callbacks per README) | **?** |
| Session list / resume | **P**: ACP `session/load` by exact ID (no list); `-c`/`--resume ID` | **Y**: `GET /api/session`, `/api/session/active`; ACP load/list/resume/fork/close/delete | **Y** in T3 (`supportsNativeResume: true`) | SDK: **Y** `sessions.list`, `client.resume_session`; ACP `session/load` | **P**: `amp threads continue <id> -x` |

---

## 3. Claude Agent SDK stdio control protocol (direct-speak reference for a Rust client)

### 3.1 Spawn

The TS SDK spawns the `claude` binary. With bundled per-platform optional deps (`@anthropic-ai/claude-agent-sdk-<os>-<arch>[-musl]`, `package.json` `optionalDependencies`) the base args are exactly `--output-format stream-json --verbose --input-format stream-json` (`sdk.mjs`, the `let B=[...]` site). Other flags it appends, all found as literals in `sdk.mjs`:

`--permission-prompt-tool=stdio` (only when a `canUseTool` callback is set; it is mutually exclusive with `permissionPromptToolName`), `--permission-mode`, `--allow-dangerously-skip-permissions`, `--model`, `--fallback-model`, `--effort`, `--thinking=adaptive|disabled`, `--max-thinking-tokens`, `--thinking-display`, `--max-turns`, `--max-budget-usd`, `--task-budget`, `--resume`, `--continue`, `--session-id`, `--fork-session`, `--resume-session-at`, `--resume-drops-turn`, `--no-session-persistence`, `--mcp-config`, `--strict-mcp-config`, `--setting-sources`, `--settings`, `--managed-settings`, `--managed-settings-in-initialize`, `--await-initialize`, `--initialize-fields`, `--args-from-env`, `--include-partial-messages`, `--include-hook-events`, `--plugin-dir`, `--plugin-dir-no-mcp`, `--agent`, `--add-dir`, `--tools`, `--json-schema`, `--betas`, `--channels`, `--sdk-url`, `--session-mirror`, `--project-config-root`, `--debug`, `--debug-file`, `--debug-to-stderr`, `--hard-fail`, `--no-optional-locks`, `--porcelain`.

With `-p "<string>"`, stdin is closed. That one-shot mode cannot receive control requests after start, and `perTaskStopAffordance` then fails closed (`sdk.d.ts`, `perTaskStopAffordance` doc in `SDKControlInitializeRequest`).

### 3.2 Envelope (`sdk.d.ts:4410-4425, 5847-5860, 5900-5912, 445-500, 6190-6197`)

```
→/← {"type":"control_request","request_id":"<sender-unique>","request":{"subtype":"…",…}}
←/→ {"type":"control_response","response":{"subtype":"success","request_id":"…","response":{…}}}
                                   | {"subtype":"error","request_id":"…","error":"…"}
→/← {"type":"control_cancel_request","request_id":"…"}      (no reply)
→/← {"type":"keep_alive"}                                    (ignore)
```

- Either side may originate requests. A receiver answers each one with exactly one `control_response`.
- The `initialize` success reply also carries `pending_permission_requests`, `pending_user_dialog_requests`, and `pending_elicitation_requests` (present from CLI v2.1.268 on). They sit on the `control_response.response` envelope next to `subtype`/`request_id`, **not** inside the inner `response` payload (`sdk.d.ts:484-505`; the 2.1.346 probe shows `pending_permission_requests` and `pending_user_dialog_requests` at that level). A client that joins a live session can therefore re-arm prompts.
- Stdout union: `StdoutMessage = SDKMessage | SDKActiveGoalMessage | SDKControlResponse | SDKControlRequest | SDKControlCancelRequest | SDKKeepAliveMessage` (`sdk.d.ts:11039`).

### 3.3 All `control_request` subtypes in 0.3.347 (`SDKControlRequestInner`, `sdk.d.ts:5863`)

Direction: H→C = host (SDK/Rust client) to CLI; C→H = CLI to host. Directions come from the doc comments. Where no comment exists the direction is inferred and marked (inf.).

| Subtype | Dir | Key fields | Purpose / parity feature |
|---|---|---|---|
| `initialize` | H→C | `hooks`, `sdkMcpServers`, `sdkMcpServerConfigs`, `sdkMcpServerManifests`, `jsonSchema`, `systemPrompt`, `appendSystemPrompt`, `planModeInstructions`, `toolAliases`, `agents`, `title`, `skills`, `promptSuggestions`, `agentProgressSummaries`, `forwardSubagentText`, `supportedDialogKinds`, `perTaskStopAffordance`, `askWhenAutoModeCannotCheck`, `plugins`/`mcpServers`/`settings` (with `--await-initialize`) | Handshake. The response holds `commands`, `agents`, `models`, `account`, `output_style`, `available_output_styles`, `claude_code_version`, `fast_mode_state`, plus `*_applied` flags (`sdk.d.ts:5149-5340`) |
| `interrupt` | H→C | `cancel_queued?` | Stop the turn; response `{still_queued[], cancelled?[]}` |
| `can_use_tool` | C→H | `tool_name`, `input`, `permission_suggestions`, `blocked_path`, `decision_reason(_type)`, `mcp_server`, `classifier_approvable` | Approval request |
| `set_permission_mode` | H→C | `mode` | Permission/plan mode |
| `set_model` | H→C | `model?` (null resets) | Model switch |
| `set_max_thinking_tokens` | H→C | `max_thinking_tokens?`, `thinking_display?` | Thinking budget |
| `apply_flag_settings` | H→C | `settings` (flag layer; `effortLevel`, `model`, `agent`, `ultracode`, `permissions`, …) | **Effort** switching (T3 uses this) |
| `update_settings` | H→C | `source: localSettings\|userSettings\|projectConfig`, `settings` | Persist a small allowlist (outputStyle / effortLevel) |
| `get_settings` | H→C | — | Effective settings, including applied effort |
| `list_models` | H→C | — | Model catalog |
| `get_usage` | H→C | `skip_behaviors?` | `/usage` data: cost plus plan rate-limit use (experimental) |
| `get_context_usage` | H→C | `detail?` | Context-window breakdown |
| `get_session_cost` | H→C | — | Cost |
| `get_binary_version` | H→C | — | CLI version |
| `rename_session` | H→C | `title`, `source?`, `session_id?` | Title |
| `set_color` | H→C | `color` | Prompt-bar colour |
| `mcp_status` | H→C | `liveReply?` | MCP server status |
| `mcp_set_servers` | H→C | `servers` | Replace the dynamic MCP server set |
| `mcp_toggle` | H→C | `serverName`, `enabled` | Enable or disable a server |
| `mcp_reconnect` | H→C | `serverName` | Reconnect a server |
| `mcp_read_resource` | H→C | `serverName`, `uri` | Read an MCP resource |
| `mcp_call` | H→C | `tool`, `arguments`, `check_permissions?`, `timeout_ms?`, … | Host calls an MCP tool through the CLI |
| `mcp_message` | C→H (inf.) | `server_name`, `message: JSONRPCMessage` | JSON-RPC to host-resident (in-process) MCP servers |
| `elicitation` | C→H | `mcp_server_name`, `message`, `mode: form\|url`, `requested_schema`, … | MCP elicitation, including OAuth URL |
| `hook_callback` | C→H | `callback_id`, `input: HookInput`, `tool_use_id?` | Host-registered hooks |
| `get_hooks_listing` | H→C | — | List configured hooks |
| `rewind_files` | H→C | `user_message_id`, `dry_run?` | Restore files changed since a message (**files only**) |
| `cancel_async_message` | H→C | `message_uuid` | Drop a queued user message |
| `stop_task` | H→C | `task_id` | Stop one background task or subagent |
| `background_tasks` | H→C | `tool_use_id?` | Background a running task |
| `get_task_output` | H→C | `task_id` | Read task output |
| `read_file` | H→C | `path`, `max_bytes?`, `encoding?` | Read through the CLI's sandbox |
| `seed_read_state` | H→C | `path`, `mtime` | Mark a file as already read |
| `file_suggestions` | H→C | `query` | `@`-mention completion |
| `register_repo_root` | H→C | `directory`, `reload_*?` | Add a repo root |
| `reload_plugins` | H→C | `hold_on_cache_impact?`, `add_plugins?`, `refuse_if_busy?` | Reload plugins |
| `reload_skills` | H→C | — | Reload skills (returns skills rows) |
| `reload_output_styles` | H→C | — | Reload output styles |
| `set_has_subscribers` | H→C | `has_subscribers` | Multi-client presence |
| `request_user_dialog` | C→H | `dialog_kind`, `payload`, `tool_use_id?` | Tool-driven blocking dialog; the host must declare `supportedDialogKinds` |
| `list_permission_rules` | H→C | — | `/permissions` data (rules plus sources) |

Query-object wrappers (`sdk.d.ts:3335-3782`): `interrupt, setPermissionMode, setMcpPermissionModeOverride, setModel, setMaxThinkingTokens, applyFlagSettings, updateSettings, initializationResult, reinitialize, supportedCommands, supportedModels, supportedAgents, mcpServerStatus, getContextUsage, readFile, reloadPlugins, reloadSkills, reloadOutputStyles, accountInfo, rewindFiles, seedReadState, reconnectMcpServer, toggleMcpServer, readMcpResource, setMcpServers, streamInput, stopTask, backgroundTasks, close`.

### 3.4 User input (host → CLI)

`SDKUserMessage {type:"user", message: MessageParam, parent_tool_use_id, priority?: 'now'|'next'|'later', shouldQuery?, client_composed?, uuid?, pasted_content?, …}` (`sdk.d.ts:7420-7520`).

- `priority` is the steering knob. T3 sends `"next"` for steers. Its comment: `"now"` "makes Claude Code cancel the tool calls in flight and report them as a user refusal" (`ClaudeAdapterV2.ts:16509-16510`).
- `shouldQuery:false` appends a message without starting a turn.

### 3.5 Output messages (CLI → host)

`SDKMessage` union (`sdk.d.ts:6264`): `assistant`, `user`, `user` replay, `result`, `system` (`init`, `status`, `compact_boundary`, `api_retry`, `control_request_progress`, `model_refusal_fallback`, `local_command_output`, `hook_started`, `hook_progress`, `hook_response`, `plugin_install`, `task_started`, `task_progress`, `task_updated`, `task_notification`, `background_tasks_changed`, `thinking_tokens`, `session_state_changed`, `worker_shutting_down`, `commands_changed`, `notification`, `files_persisted`, `memory_recall`, `elicitation_complete`, `permission_denied`, `mirror_error`, `informational`, …), `stream_event` (partial, with `--include-partial-messages`), `tool_progress`, `auth_status`, `rate_limit_event`, `prompt_suggestion`, `tool_use_summary`, `conversation_reset`, `session_writes_lost`.

### 3.6 Probe result: what Claude advertises headlessly (CLI 2.1.346, project settings only)

- **Initialize capabilities list:** `draft_activity_no_model_request_v1, get_usage_detached_v1, mcp_call_check_permissions_v1, mcp_call_result_not_for_model_v1, mcp_call_soft_error_result_v1, reload_plugins_refuse_if_busy_v1, rewind_replaces_restart_v1, side_question_hooks_v1, side_question_message_v1, ui_pane_widget_v1, ui_surface_v1, voice_call_talk_line_v1`.
- **Agents:** `claude, claude-code-guide, Explore, general-purpose, Plan, statusline-setup`.
- **`commands` with `builtin:true`** (headless-advertised; this list includes bundled skills): `agents auto-mode-setup autocompact batch claude-api clear code-review color compact config context dataviz debug deep-research design design-consent design-revoke design-sync doctor effort fast fewer-permission-prompts focus goal heapdump init insights list-agents loop mcp model output-style plugin-authoring recap reload-plugins reload-skills rename run run-skill-generator security-review simplify team-onboarding update-config usage verify workflow-authoring workflow-launch-exec __remote-workflow`.
- **In the docs command table (`code.claude.com/docs/en/commands`) but NOT advertised headlessly:** `access add-dir advisor artifact-* autofix-pr background branch btw bug cd changelog chrome claude-approvals claude-in-chrome copy cost design-login desktop diff eval-builder exit export feedback fork help hooks ide import install-github-app install-slack-app keybindings login logout memory mobile motion passes permissions plan plugin powerup pr-comments privacy-settings radio rate-limit-options remote-control remote-env restart resume review rewind sandbox schedule scroll-speed setup-bedrock setup-vertex ship skill-doctor skills slides stats status statusline steward stickers stop subtask tags tasks teleport terminal-setup theme tui ultraplan ultrareview upgrade usage-credits vim voice web-setup whiteboard workflows`.
- **Caveats:** the probe excluded user settings and plugins, so plugin- and account-gated entries such as `ship` and `steward` may be missing for that reason. The docs also say some unadvertised commands still work in `-p`, for example `/import` and `/mcp` with no args (docs table rows for `/import`, `/mcp`). Advertised ≠ executable, and executable ≠ advertised.

### 3.7 How T3 drives Claude (`apps/server/src/orchestration-v2/Adapters/ClaudeAdapterV2.ts`)

| Feature | T3 mechanism |
|---|---|
| Capabilities declared | `ClaudeProviderCapabilitiesV2` (`:792-900`): model switch in session; rollback, fork, and fork-from-turn; interrupt, native resume, active steering, queued messages; proposed plan; structured questions; subagents (lifecycle only); `enforcement: "native"` |
| Model / effort / mode | `setModel` (`:2297`, `:15093`), `applyFlagSettings` with `effortLevel` (`:2313`, `:2661`), `setPermissionMode` (`:2329`) |
| Commands and models catalogue | Passive probe: `query()` in a temp dir, `initializationResult()` → `commands`, `models` (`apps/server/src/provider/ClaudeProvider.ts:549-700`) |
| MCP | `setMcpServers` (`:2148`) to inject T3's MCP server |
| Subagents / background | `stopTask` (`:2367`, `:11230`) |
| Context | `getContextUsage({detail:"summary"})` (`:2445`) |
| Steering | `SDKUserMessage.priority = "next"` (`:16510`) |
| Rollback / fork | `resumeSessionAt` (`:1391`, `:1965-1989`); SDK `forkSession` run in a worker (`:1777`, `:2518-2548`) |
| Compaction | Sends `/compact`; idle/background compaction (`claudePreparedCompaction.ts`) |

---

## 4. Codex app-server

- **Launch:** `codex app-server [--listen stdio://|unix://|ws://IP:PORT] [--stdio]`.
- **Schema tooling:** subcommands `generate-ts -o DIR [--experimental] [-p PRETTIER]` and `generate-json-schema -o DIR [--experimental]`, both labelled `[experimental]`; there is also a hidden `generate-internal-json-schema`. Source: `openai/codex` `codex-rs/cli/src/main.rs:640-760`.
- **Experimental API:** many methods require `initialize.capabilities.experimentalApi: true` (`codex-rs/app-server/README.md:11,77,134,210…`).
- **Protocol crate:** `codex-app-server-protocol` lives in the upstream workspace at `codex-rs/app-server-protocol` (with `schema/`, `schema_generator.rs`). OpenAI has not published it to crates.io. The crates.io `codex-app-server-protocol` 0.63.0 is a third-party fork (`namastexlabs/codex`, 2025-12-11) and is stale.
- **Client → server methods (T3 pin):** 108 methods (keys of `CLIENT_REQUEST_METHODS`, `packages/effect-codex-app-server/src/_generated/meta.gen.ts:3-112`; corrected from 110 by the verifier). Upstream main has more (e.g. `thread/sample` and `thread/backgroundTerminals/*`, which T3 calls through `client.raw.request` because they are not in the pin: `CodexAdapterV2.ts:2994,3559,3579`).
- **Server → client requests:** `item/commandExecution/requestApproval`, `item/fileChange/requestApproval`, `item/tool/requestUserInput`, `mcpServer/elicitation/request`, `item/permissions/requestApproval`, `item/tool/call` (dynamic tools), `account/chatgptAuthTokens/refresh`, `attestation/generate`, and the legacy `applyPatchApproval`/`execCommandApproval` (10 in total, `meta.gen.ts:118-129`).
- **Notifications:** 85 in the T3 pin (`SERVER_NOTIFICATION_METHODS`, `meta.gen.ts`).

| Feature | Method(s) |
|---|---|
| Models | `model/list`, `modelProvider/capabilities/read`; notifications `model/rerouted`, `model/verification` |
| Per-turn overrides | `turn/start {model, effort, summary, approvalPolicy, approvalsReviewer, sandboxPolicy, serviceTier, cwd, personality, outputSchema, collaborationMode, …}`, which apply "for this turn and subsequent turns" (`schema.gen.ts:56341-56440`); `thread/settings/update` |
| Steer | `turn/steer {threadId, expectedTurnId, input, clientUserMessageId}` (`schema.gen.ts:56510`) |
| Interrupt | `turn/interrupt` |
| Fork / rollback | `thread/fork {lastTurnId, excludeTurns, model, …}`, `thread/revert {beforeTurnId}` |
| Compaction | `thread/compact/start` → `thread/compacted` |
| Review | `review/start` |
| Goals | `thread/goal/set|get|clear` |
| Skills / plugins / apps / hooks | `skills/list`, `skills/config/write`, `plugin/*`, `marketplace/*`, `app/*`, `hooks/list` |
| MCP | `mcpServerStatus/list`, `config/mcpServer/reload`, `mcpServer/oauth/login`, `mcpServer/tool/call`, `mcpServer/resource/read` |
| Config | `config/read`, `config/value/write`, `config/batchWrite`, `configRequirements/read`, `experimentalFeature/*` |
| Sessions | `thread/start|resume|list|read|turns/list|items/list|archive|unarchive|delete|name/set` |
| Usage | `account/rateLimits/read`, `account/usage/read`; notifications `thread/tokenUsage/updated`, `account/rateLimits/updated` |
| Shell | `command/exec*`, `thread/shellCommand` |
| Search | `fuzzyFileSearch` |

T3 calls these methods (grep counts across `CodexAdapterV2.ts`, `provider/Codex*.ts`, `Drivers/Codex*.ts`): `thread/read, thread/goal/*, turn/interrupt, thread/turns/list, thread/revert, config/read, account/read, thread/resume, account/login/*, skills/list, turn/start, thread/start, thread/backgroundTerminals/*, mcpServerStatus/list, mcpServer/resource/read, account/rateLimits/read, turn/steer, thread/settings/update, thread/sample, thread/name/set, thread/fork, thread/compact/start, thread/archive|unarchive|unsubscribe`. Codex capabilities: `CodexAdapterV2.ts:373-468` (runtime-mode switch in session: true, steering and interrupt-restart steering: true, `enforcement: "native"`).

Codex TUI built-in slash commands, none of which app-server enumerates (`codex-rs/tui/src/slash_command.rs`, `enum SlashCommand`): `Model Presets Daybreak Ide Permissions Keymap Vim ElevateSandbox Experimental AutoReview Memories Skills Import Hooks Review Rename New Archive Delete Resume Fork Worktree App Init Compact Config Recap Plan Voice Goal Persistent Agents Dot Side Btw Copy Export Raw Tui Diff Mention Status Daemon Rc Warnings Cd Pwd Usage DebugConfig Title Statusline Theme Pets Mcp Apps Plugins Logout Quit Exit Feedback Rollout Ps Stop Clear TestApproval MultiAgents MemoryDrop MemoryUpdate`.

---

## 5. ACP: v1 (stable 1.38) vs unstable vs v2 beta.7

Method sets extracted from `meta.json` / `meta.unstable.json` of each release (`/tmp/rp6-scripts/acpdiff.py`).

| Capability | v1.38 stable | v1.38 unstable additions | v2 beta.7 stable | v2 beta.7 unstable additions |
|---|---|---|---|---|
| Lifecycle | `initialize, authenticate, logout, auth/status, session/new, session/load, session/prompt, session/cancel, session/close, session/delete, session/list, session/resume, session/set_title` | — | `initialize, auth/login, auth/logout, auth/status, session/new, session/list, session/resume, session/close, session/delete, session/prompt, session/cancel, session/set_title` (**no `session/load`**: resume with replay, ended by `replay_complete`) | — |
| Model / effort / mode | `session/set_config_option` with categories `mode, model, model_config, speed, thought_level`; `session/set_mode` (legacy modes) | — | `session/set_config_option` only (**`set_mode` removed**) | — |
| Fork / rewind | — | `session/fork`, `session/rewind` (+ `session_rewound`) | — | `session/fork`, `session/rewind` |
| Archive / status / options | — | `session/archive`, `session/unarchive`, `session/status`, `session/options` | — | same |
| Fine-grained cancel | — | — | `tool_call/cancel`, `terminal/cancel` | — |
| Slash commands | `available_commands_update` (`AvailableCommand {name, description, input}`) | — | `available_commands_update` | `skill` command entries plus a `skill` ContentBlock (`PromptSkillCapabilities`, `CommandsSkillCapabilities`), all marked UNSTABLE |
| Steering / queue | **Not in spec**: `session/prompt` resolves at turn end | — | **Async prompt**: response = `messageId` on insertion ("Acceptance means adding a logical user message … not receipt or queueing"); `state_update` reports running/idle/requires_action; `idempotencyKey`. Steer vs queue semantics are left to the agent | — |
| Subagents | `subagent_update` | — | `subagent_update` | — |
| Compaction | `compaction_update`, `compaction_summary_chunk` | — | same | — |
| Usage | `usage_update {used, size, cost{amount, currency}}` | `quota/status`, `quota/status_update` | `usage_update` | `quota/*` |
| Plans | `plan`, `plan_update`, `plan_removed` | — | `plan_update`, `plan_removed` | — |
| MCP | `session/new.mcpServers`; `mcpCapabilities {http, sse}` | `mcp/message` (MCP-over-ACP) | `session.mcp` capability | `mcp/message` |
| Client FS / terminal | `fs/read_text_file`, `fs/write_text_file`, `terminal/*` | — | **Removed** (terminals become agent-reported `terminal_update`/`terminal_output_chunk`) | — |
| Elicitation | `elicitation/create`, `elicitation/complete` | — | same | — |
| Providers (LLM keys) | — | `providers/list|set|disable` | — | same |
| Other updates | `notice`, `session_info_update`, `session_message(_chunk)`, `current_mode_update` | `cursor_update`, `prompt_suggestions_update` | `agent_message`, `agent_thought`, `user_message`, `tool_call_content_chunk`, `state_update`, `replay_complete` | `cursor_update`, `prompt_suggestions_update` |
| Hooks | — | — | — | — |
| Permission requests | `session/request_permission` | — | `session/request_permission` | — |
| Images / audio | `promptCapabilities {image, audio, embeddedContext}` | — | `session.prompt {image, audio, embeddedContext, skill}` | — |

**T3's ACP policy.** T3 negotiates v2 preview with v1 fallback (`docs/user/providers-acp.md:5`). Generic agents follow the spec strictly with no vendor workarounds (`docs/internals/03_providers.md:14-21`). Generic ACP capabilities are `AcpProviderCapabilitiesV2` (`packages/provider-acp/src/server/adapter.ts:1048-1142`): no active steering (interrupt-restart instead), no conversation rollback (a fresh session gets the kept history, `providers-acp.md:45`), `enforcement: "client-boundary"`. Negotiated upgrades from `agentCapabilities` are in `negotiatedCapabilities` (`:1194-1233`): model switch if a model config option exists, fork if `sessionCapabilities.fork`, snapshot read if `loadSession`, steer if the flavor's `steersWithPrompt`. The config option roles mapped are `thought_level`, `model`, `mode`, and `collaboration_mode` (`sessionConfig.ts:34-157`).

### 5.1 Per-agent ACP facts

| Agent | Proto | `agentCapabilities` / session caps | Config options | Commands | Notes / source |
|---|---|---|---|---|---|
| agy 1.5.28 (probe) | v1 | `loadSession`; `promptCapabilities {image, audio, embeddedContext}`; `sessionCapabilities {resume, close, load, list, additionalDirectories, fork}`; `mcpCapabilities {http}`; `auth.logout`; `_meta.antigravity {tier, systemPrompt.append, autoReview}`; auth methods `oauth-personal, oauth-business, gemini-api-key, agent-platform` | `model`, `thought_level` (`low, high`), `mode` (`default, accept-edits, plan`); also legacy `models` / `modes` | `goal, compact, schedule, browser, plan` + skills | Emits `usage_update` right after `session/new`. A concurrent prompt steers from 1.5.0 (`AntigravityAcpSupport.ts:83-91`) |
| Gemini CLI (main) | v1 (SDK `PROTOCOL_VERSION`) | `loadSession: true`, `sessionCapabilities {close}`, `promptCapabilities {image, audio, embeddedContext}`, `mcpCapabilities {http, sse}` (`acpRpcDispatcher.ts:80-104`) | Modes via `setSessionMode`; model via `unstable_setSessionModel` (an older unstable method absent from the v1.38 schema) | ACP registry `about, extensions, help, init, memory, restore` | Proxied FS (`docs/cli/acp-mode.md`) |
| FreeHand 0.1.5 | v1 only | `session/new, prompt, cancel, load`; no list/fork, no v2, no client fs/terminal, no permission requests | None ("not exposed in this version") | Not advertised (#362) | A second prompt on a busy session is rejected; 64 sessions/process (`microsoft/FreeHand docs/acp.md`) |
| opencode | v1 ("using ACP protocol version 1", `opencode.ai/docs/acp`; verified) | load, list, resume, fork, close, delete; images; MCP stdio+http (no SSE, no MCP-over-ACP) | `model`, `effort` (variants), `mode` | `/compact`, directory commands, skills | A second `session/prompt` while active errors; resume/fork don't replay (`opencode.ai/docs/acp`) |
| Copilot CLI | v1 (public preview) | load (server-start settings "applie[d] as the initial configuration for every session it creates or loads"); MCP in `session/new` | Config options not described on the page; effort fixed at server start (`--effort`/`--reasoning-effort`) | `available_commands_update`, sent after create/load and whenever the set changes; "authoritative, always-current set". Built-ins listed: `/compact /context /usage /env /model /mcp /plan /review /research /session /rename`; `/context` and `/usage` answered without the model | Interactive `/diff /resume /theme /settings /login /help /tasks /undo` not handled; a `/cmd` absent from the list is sent to the model as an ordinary prompt; stdio = "a single client"; `--acp --port` = TCP mode (`docs.github.com/en/copilot/reference/copilot-cli-reference/acp-server`, re-fetched by verifier) |
| Cursor `agent acp` (legacy) | v1 | `loadSession` version-dependent; auth `cursor_login` | Modes "same core modes as the CLI" | ? | Extensions `cursor/ask_question`, `cursor/create_plan`, `cursor/update_todos`, `cursor/task`, `cursor/generate_image` (third-party cheatsheet, UNVERIFIED). `cursor.com/docs/cli/acp` now 308-redirects to `docs.grok.com/build/cli/headless-scripting#acp` |
| Grok Build `grok agent stdio` | ? | example shows `initialize, authenticate (xai.api_key, cached_token), session/new, session/prompt, session/update` | ? | ? | `docs.grok.com/build/cli/headless-scripting` |
| claude-agent-acp | v1 + v2 preview (`CLAUDE_AGENT_ACP_PROTOCOL=auto|v1|v2`) | v2: new/list/resume (replay)/close/prompt/cancel/delete/fork/status/options/set_title; config options (mode is one); `/mcp` and `/plugin` emulated because "Claude Code refuses them in SDK mode" | Mode, model, effort, Ultracode | Custom slash commands | Requires a CLI ≥2.1.328 for MCP/settings over stdin (README) |

---

## 6. pi RPC (`docs/rpc.md`, `docs/rpc-commands.md` in `@earendil-works/pi-coding-agent` 1.10.0)

- **Records:** stdin commands `{id?, type, …}`; stdout `{type:"response", command, success, data|error}`, session events, and `extension_ui_request`/`extension_ui_response`.
- **Lifecycle:** `prompt` returns `disposition` (`started`/`queued`/`handled`). The client must wait for `agent_settled`, not `agent_end`.
- **Framing:** split on LF only. Node `readline` is unsafe because it also splits on U+2028/9.

| Group | Commands |
|---|---|
| Prompting | `prompt {message, images[], streamingBehavior}`, `steer`, `follow_up`, `abort`, `clear_queue`, `new_session {parentSession?}` |
| State | `get_state` (probe keys: `autoCompactionEnabled, followUpMode, isCompacting, isStreaming, messageCount, model, pendingMessageCount, sessionId, steeringMode, thinkingLevel`), `get_messages` |
| Model | `set_model {provider, modelId}`, `cycle_model`, `get_available_models` |
| Thinking | `set_thinking_level`, `cycle_thinking_level`, `get_available_thinking_levels` |
| Queue modes | `set_steering_mode`, `set_follow_up_mode` |
| Compaction | `compact {customInstructions?}`, `set_auto_compaction` |
| Retry | `set_auto_retry`, `abort_retry` |
| Bash | `bash`, `abort_bash` |
| Session | `get_session_stats`, `export_html`, `switch_session`, `fork {entryId}`, `clone`, `get_fork_messages`, `get_entries {since?}`, `get_tree`, `get_last_assistant_text`, `set_session_name` |
| Commands | `get_commands` (extension, prompt, skill; built-in TUI commands excluded) |

- **Interactive-only (`docs/slash-commands.md`):** `/settings /scoped-models /login /logout /llama /resume /session /tree /trust /mcp /reload /hotkeys /changelog /quit /copy /export /share /bug /import`. Several have RPC equivalents (`switch_session`, `get_session_stats`, `get_tree`, `export_html`); `/login`, `/trust`, `/mcp`, `/reload`, and `/share` have none.
- **T3 pi capabilities** (`packages/provider-pi/src/server/adapter.ts:119-212`): runtime-mode switch false (a mode change restarts and resumes the session; `providers-pi.md:28`), steering true, rollback and fork true, `enforcement: "client-boundary"`.

## 7. opencode HTTP (T3 usage)

T3 calls these `@opencode-ai/sdk` methods (grep of `packages/provider-opencode/src/server/**/*.ts`, excluding tests): `session.{get,update,abort,create,prompt,promptAsync,messages,fork,command,summarize,compact,move,delete,children,active,status,switchModel,switchAgent,interrupt,revert.stage,revert.commit,form.list|cancel|reply,instructions.entry.put}`, `provider.list`, `model.list`, `skill.list`, `command.list`, `agent.list`, `app.skills|agents`, `permission.list|reply`, `question.reply`, `mcp.add|remove|status`, `event.subscribe`, `config.get`, `shell.list|output`, `server.info`, `rpc.call`. Raw paths it uses: `/api/event`, `/api/command`, `/api/skill`, `/api/provider`, `/api/info`, `/api/experimental/usage/limits`.

Capabilities (`packages/provider-opencode/src/server/v2/adapter.ts:141-232`): steering true, runtime-mode switch true, rollback and fork true, native goals from 2.2.5 (`:921`), `enforcement: "native"`, `supportsMcpTools: false`. The full endpoint list of the 2.x "HttpApi" (215 operations) is on `opencode.ai/docs/server`; this pass read only about 27% of that page (UNVERIFIED beyond what is listed above).

## 8. Copilot SDK (`microsoft/copilot-sdk`, formerly `github/copilot-sdk`)

- **Architecture:** all SDKs drive the Copilot runtime over "protocol-4 JSON-RPC". By default the native Rust runtime is loaded in-process through a C ABI; it can also be spawned over stdio/TCP or run standalone as `copilot-runtime --server` (`README.md` §Architecture).
- **Rust crate:** `copilot-sdk` 2.0.13 (MIT, MSRV 1.94, features `bundled-cli, bundled-in-process, in-process, local-runtime, runtime, …`). The older crate name `github-copilot-sdk` is at 1.0.35.
- **Generated RPC surface** (`nodejs/src/generated/rpc.ts`, 3.0 MB) includes, among others: `session.send|abort|interruptMainTurn`, `session.queue.{appendSteering,sendNow,insertAt,removeAt,clear,…}`, `session.model.{list,switchTo,setReasoningEffort,setServiceTier,getCurrent}`, `session.mode.get|set`, `session.permissions.{setMode,setApproveAll,modifyRules,pendingRequests,…}`, `session.plan.read|update|delete`, `session.commands.{list,execute,invoke,enqueue}`, `session.skills.*`, `session.mcp.*`, `session.history.{compact,rewind,listRewindPoints,truncate,setCompactionConfig,summarizeForHandoff}`, `session.tasks.*`, `session.fleet.start`, `session.usage.getMetrics`, `session.quota.get`, `sessions.{list,fork,import,delete,…}`, `models.list`, `account.getQuota`.
- **Coverage vs Copilot's own ACP server:** this is the broadest programmatic surface of any harness surveyed, much wider than its own ACP server.

## 9. Amp stream-json (`ampcode.com/docs/cli/streaming-json`)

- **Output:** `system/init {cwd, session_id, tools, mcp_servers, agent_mode?, subagents}`, `system/subagent_finished`, `assistant` (Anthropic-shaped, with `usage`), `user`, and `result` (`success | error_during_execution | error_max_turns`, `usage`, `permission_denials`, no cost).
- **Input (`--stream-json-input`):** `{type:"user", steer?:bool, message:{role, content:[text|image]}}`.
- **Not documented:** control messages, model/mode switching, slash commands. Background subagents outlive the process.
- **Third-party ACP wrapper:** `amp-acp` 0.13.0 (in the ACP registry; Toad uses `npx -y amp-acp`).

## 10. FreeHand `-p --json` (`microsoft/FreeHand docs/usage.md` §Headless runs)

- **Events (schema 1):** `session, model_call, text, reasoning, tool_start, tool_end, context_edit, compaction_start|compaction|compaction_failed, retry, result {status, summary, session, model, usage}`.
- **Exit codes:** 0 ok, 1 error or usage limit, 2 could not start, 130 interrupted.
- **Flags:** `-c`/`--resume ID` continue a session; `--model`/`--effort` apply per run.
- **Headless limits:** only message-type slash commands work; mid-turn steering is interactive-only.
- **No permission system** at all: "no sandbox and no approval prompt" (README:207).

---

## 11. T3 capability declarations per provider (source of truth for what T3 achieves)

| Flag | Claude | Codex | generic ACP | Antigravity | fx | opencode 2 | pi | Grok Build (cursor pkg) | Muse |
|---|---|---|---|---|---|---|---|---|---|
| Model switch in session | T | T | negotiated | T | T | T | T | T | T |
| Runtime mode switch in session | F | T | F | T | (base F) | T | F | F | F |
| Rollback thread | T | T | T (files only, fresh session) | (base) | (base) | T | T | T | F |
| Fork thread | T | T | if `session.fork` | (base) | (base) | T | T | F | F |
| Interrupt | T | T | T | T | T | T | T | T | T |
| Active steering | T (`priority:"next"`) | T (`turn/steer`) | F, or T if flavor `steersWithPrompt` | ≥1.5.0 | `_meta.fx.steering` (0.0.18+) | T | T | T (text only) | T |
| Steer by interrupt-restart | F | T | T | T | T | T | F | T | F |
| Proposed plan | T | T | F | (base) | (base) | F | F | T | F |
| Structured questions | T | T | T | (base) | (base) | T | T | F | T |
| Subagents | T | T | F | T | T | T | T | T | T |
| Provider conversation rollback | T | T | F | (base) | (base) | T | T | T | F |
| Enforcement | native | native | client-boundary | (base) | (base) | native | client-boundary | native | native |

Sources: `ClaudeAdapterV2.ts:792-900`; `CodexAdapterV2.ts:373-468`; `provider-acp/src/server/adapter.ts:1048-1142,1194-1233`; `AntigravityAdapterV2.ts:75-91`; `provider-fx/src/server/adapter.ts:54-90`; `provider-opencode/src/server/v2/adapter.ts:141-232`; `provider-pi/src/server/adapter.ts:119-212`; `provider-cursor/src/server/adapter.ts:88-186`; `provider-muse/src/server/adapter.ts:112-203`. "(base)" means inherited from `AcpProviderCapabilitiesV2`.

Rules that shape these flags (`docs/internals/03_providers.md`):
- Never emulate missing permission modes (`:47-50`).
- Hide plan mode unless the provider produces proposed-plan cards (`:51`).
- Wait for lazy config advertisement (`:95-97`).
- `"Default"` is a sentinel, not a model ID (`:98-99`).
- Gate Stop on the turn-started signal (`:100-101`).

User-visible permission differences are in `docs/user/permission-modes.md:24-38`.

---

## 12. Toad and Zed

| Client | Version / date | Protocol | Model / effort | Modes | Commands | Sessions | Source |
|---|---|---|---|---|---|---|---|
| **Toad** (batrachianai/toad, Python/Textual) | v0.6.20, 2026-05-26 (last push 2026-05-26) | ACP **v1 only** (`PROTOCOL_VERSION = 1`, `src/toad/acp/agent.py:32`) | **No config-option handling**: no `config`/`model` references in `acp/agent.py` | `session/set_mode` plus `current_mode_update` (`:343, :855-870`) | Renders `available_commands_update` (`:338-341`) | `session/new`, `session/load` (`:745-808`); `usage_update` shown (`:346`) | Agent TOMLs: Claude via `claude-agent-acp`, Codex via `npx @zed-industries/codex-acp` (that repo is archived and moved to `agentclientprotocol/codex-acp`), Gemini `gemini --experimental-acp`, Copilot `copilot --acp`, Cursor `agent acp`, Grok Build `grok agent stdio` (`grok.x.ai.toml`, added in v0.6.20 "Added support for Grok Build"), opencode `opencode acp`, Amp `npx -y amp-acp` (`src/toad/data/agents/*.toml`; 21 agent TOMLs on main) |
| **Zed** (main, 2026-12-14) | `agent-client-protocol = "=5.8.0"` with features `schemars, unstable, unstable_protocol_v2` (`Cargo.toml:520`) | v1 **and** v2 connections (`crates/agent_servers/src/acp/{v1,v2}.rs`) | `config_options` / `set_config_option`, initial config options and per-agent `default_config_options` (`acp.rs:143,474-510`; `v2.rs:847-885,1876,2069-2077`) | As a config option | Rendered (docs don't cover it) | `list_sessions`, load, resume, fork, close, delete, `cancel_tool_call`, `cancel_terminal` (`v2.rs:1537-1996`) | Docs: "those controls appear in the message composer" when an agent offers them (`zed.dev/docs/ai/external-agents`) |

**Cursor → Grok Build.** Now verified against the official post `grok.com/news/cursor-is-now-grok-build` (dated "30 Nov 2026"): "The Grok Build TUI becomes its companion terminal product", "Command-line and API automations calling `agent` will keep working as written", and Grok Build TUI imports Claude Code settings via `/import-claude`; the post does not mention ACP. Note that a separate xAI "Grok Build" CLI predates the merger (Toad added it on 2026-05-26; registry `grok-build` = `npx @xai-official/grok agent stdio`), so "renamed" is really Cursor's products folded into xAI's existing Grok Build brand. Consistent with it: `cursor.com/docs/cli/*` 308-redirects to `docs.grok.com/build/...`, and T3's own `docs/user/cursor.md` says "Cursor's T3 Code integration is now Grok Build".

---

## 13. Rust crate options per protocol (crates.io API, 2026-12-14)

| Protocol | Crate | Version / updated | Maintainer / status | Notes |
|---|---|---|---|---|
| ACP | `agent-client-protocol` | **5.9.0**, 2026-12-11; 7.6M downloads | Official, `agentclientprotocol/rust-sdk` (pushed 2026-12-14) | Apache-2.0, MSRV 1.88. Features: `unstable`, `unstable_protocol_v2`, `unstable_session_fork`, `unstable_session_rewind`, `unstable_session_options`, `unstable_session_status`, `unstable_session_archive`, `unstable_session_cursors`, `unstable_agent_skills`, `unstable_prompt_suggestions`, `unstable_quota`, `unstable_llm_providers`, `unstable_mcp_over_acp`, `unstable_end_turn_token_usage`, `stdio`, `process`, `wasm_js`. Zed pins 5.8.0 |
| ACP schema | `agent-client-protocol-schema` | 1.25.0, 2026-12-11 | Official, same repo as the spec | Types only, plus `unstable_proxy_chains` |
| Claude stream-json / control | **No official Rust SDK.** `claude-agent-sdk` 0.1.1 (2025-09-30) names `github.com/anthropics/claude-agent-sdk-rust`, which **does not resolve** (`gh repo view` fails), so its provenance is UNVERIFIED | — | — | — |
| | `claude-codes` | 2.1.348, 2026-12-12; 34k recent downloads | `meawoppl/rust-code-agent-sdks` (30★, pushed 2026-12-12) | Version-pinned to the CLI it is tested against (2.1.346) with drift warnings. `src/io/control.rs` covers `can_use_tool`, `interrupt`, `apply_flag_settings`, and usage/rate limits; full coverage of the 41 subtypes is UNVERIFIED |
| | `claude-agent-sdk-rs` | 0.6.4, crate 2026-02-09 | tyrchen (79★, repo pushed 2026-10-04) | Crate release ≥10 months old |
| | `cc-sdk` | 0.8.1, 2026-04-03 | ZhangHanDong/claude-code-api-rs (179★) | Mainly an OpenAI-compatible gateway |
| | `claude-code-sdk-rust` | 0.5.1, 2026-11-27 | PandelisZ (1★) | — |
| | `claude-code-agent-sdk` 0.1.39 (2026-02), `anthropic-agent-sdk` 0.2.75 (2025-12), `claude-agent-rust-sdk` 0.3.1 (2026-12-03, 123 recent downloads) | — | Low adoption |
| Codex app-server | Upstream `codex-app-server-protocol` (git dep on `openai/codex`, not on crates.io) | tracks main | OpenAI | Or generate with `codex app-server generate-json-schema --experimental` (or `generate-ts`) and run a JSON-Schema→Rust tool such as typify (UNVERIFIED suitability) |
| | `codex-codes` | 0.169.33, 2026-12-12 | meawoppl | "Tested against Codex CLI 0.177.3" |
| | `codex-app-server-protocol` / `codex-protocol` | 0.63.0, 2025-12-11 | namastexlabs fork | Stale |
| opencode HTTP | `opencode-codes` 1.19.6 (2026-11-17, meawoppl); `opencode_rs` 0.13.5 (2026-09-04); `opencode-sdk` 0.1.7 (2026-02-12) | — | — | Or generate from `/docs/openapi.json` (OpenAPI 3.1) |
| pi RPC | `pi-codes` 1.10.0 (2026-12-12, meawoppl) | — | Tested against pi 1.10.0 | `pi_agent_rust` 0.9.0 is a Rust port of pi, not a client |
| Copilot | `copilot-sdk` **2.0.13** (2026-12-14, official Microsoft, MIT) | — | Official | Bundles the native runtime |
| Antigravity | Use the ACP crate for `agy acp`. `antigravity-codes` 0.1.25 (meawoppl) targets the `google-antigravity` Python harness (protobuf-JSON over WebSocket), a different surface | — | — | — |
| Muse | `muse-codes` 1.4.28 (meawoppl) | — | — | Not a target harness, listed for completeness |
| Amp, FreeHand | None found. FreeHand has a community Rust *port* (`Xanawer/FreehandR`), not a client | — | — | — |
| Multi-harness | `oneharness` 0.40.2 (2026-12-14; nickderobertis, 1★) | — | — | "One CLI + Rust, Python and TS SDKs across many agentic coding harnesses"; maturity UNVERIFIED |

---

## 14. Interactive-only features and the resulting headless parity gap

| Harness | Interactive-only (no headless/programmatic route found) | Partial routes | Net gap for a wrapper TUI |
|---|---|---|---|
| **Claude Code** | Refused in SDK mode: `/mcp reconnect|enable|disable` and `/plugin` (claude-agent-acp README says "Claude Code refuses them in SDK mode"); the wrapper must use `mcp_*` controls or shell `claude plugin …`. TUI-only per the §3.6 diff: `/login /logout /resume /rewind /permissions /hooks /memory /status /cost /stats /export /copy /diff /theme /vim /keybindings /terminal-setup /ide /add-dir /cd /fork /branch /btw /tasks /skills /help /exit /teleport /remote-control /voice /sandbox /schedule /tui …` | `/resume` → spawn `--resume`; `/rewind` → `rewind_files` plus `--resume-session-at`/`forkSession`; `/permissions` → `list_permission_rules` (read-only) and `set_permission_mode`; `/cost`/`/stats`/`/usage` → `get_usage`, `get_session_cost`; `/hooks` → `get_hooks_listing`; `/add-dir` → `register_repo_root`, `--add-dir`; `/skills` → `commands`, `reload_skills`; `/tasks` → `stop_task`, `get_task_output`; `/btw` → side_question (`control_request_progress` mentions it; request shape not in the public d.ts, UNVERIFIED) | Smallest gap of the stdio harnesses. Login, theme, IDE, and remote-control flows stay CLI-only. Session list/fork are host-side JS functions over transcript files that a Rust client must reimplement |
| **Codex** | TUI built-ins that are UI-only: `Keymap Vim Theme Statusline Pets Tui Copy Raw Dot Side Btw Ps Daemon Rc Warnings DebugConfig TestApproval` | `Model/Presets/Permissions/AutoReview` → `turn/start` overrides; `Review` → `review/start`; `Compact` → `thread/compact/start`; `Fork/Resume/New/Archive/Delete/Rename` → `thread/*`; `Goal` → `thread/goal/*`; `Mcp/Apps/Plugins/Skills/Hooks` → RPCs; `Usage/Status` → `account/*`; `Logout` → `account/logout`; `Feedback` → `feedback/upload`; `Diff` → `turn/diff/updated`, `gitDiffToRemote` | Small. Commands are not enumerable, so a wrapper must hard-code the RPC-backed equivalents |
| **Antigravity** | `agy` subcommands `login`, `plugin`, `install`, `remote-control`, `mic-serve` (CLI, not ACP); `conversations clean|compact` CLI | ACP advertises `goal, compact, schedule, browser, plan` + skills; `usage` via `agy usage` CLI | Moderate. Advertised commands and config options cover model, effort, mode, fork, list, and resume. Pause/resume/clear for goals is unsupported (`providers-antigravity.md:37`) |
| **Gemini CLI** | Almost all interactive slash commands (only `about, extensions, help, init, memory, restore` exist in ACP) | Model via unstable method; modes include plan and yolo | Large. No effort, fork, list, steering, or compaction over ACP (UNVERIFIED for compaction) |
| **pi** | `/settings /scoped-models /login /logout /llama /trust /mcp /reload /hotkeys /changelog /share /bug /import /quit` | RPC covers model, thinking, compaction, fork, tree, sessions, stats, export | Small for agent control. No native permission/approval: it must be injected as an extension (T3 does this) |
| **FreeHand** | `/model /effort /thinking /theme /resume /context /skills /diff /undo /copy /fork /vim /mouse /export /status /usage /new /rename /mcp /login /logout /help` | ACP: prompt, cancel, load, session MCP, images; `-p --model/--effort` per run | Large over ACP: no model/effort/mode selectors, commands, list, fork, steering, or approvals. Approvals are impossible because the harness has none |
| **opencode** | TUI-only items not verified in this pass (UNVERIFIED) | HTTP API covers sessions, model, agent, commands, skills, permissions, MCP, compaction, fork, revert | Small via HTTP. Larger via ACP (no concurrent prompts, so no steering) |
| **Cursor → Grok Build** | ACP surface undocumented beyond the basics on docs.grok.com | `@cursor/sdk` covers model, steering, rollback, subagents, MCP, skills (per T3) | UNVERIFIED for ACP. T3 avoids ACP and uses the SDK; T3 reports no approval requests (`supportsCommandApproval: false`) |
| **Copilot** | ACP: `/diff /resume /theme /settings /login /help /tasks /undo`; no documented model/mode config option (but `/model` is an advertised ACP command, so model switching via the command may work; behaviour UNVERIFIED); effort fixed at server start | Copilot SDK exposes model, effort, mode, permissions, queue/steer, rewind, compaction, commands, skills, MCP, quota, sessions, fork | Large via ACP, **near-zero via the SDK** (official Rust crate) |
| **Amp** | Model and mode switching, slash commands, interrupt, permissions (none exist), compaction, rewind | Steering (`steer:true`), subagent events, usage tokens, thread continue | Large. Stream-json is a one-shot/stdin-loop surface with no control channel |

Cross-cutting facts:
- ACP v1 has no steering primitive.
- v2's async `session/prompt` enables it but leaves the semantics to the agent.
- `session/fork` and `session/rewind` remain **unstable** in both v1.38 and v2 beta.7.
- Hooks have no ACP representation in any version.
- No surveyed protocol except Claude's `initialize.commands[].builtin` and pi's `get_commands.source` distinguishes built-in from custom commands. ACP v2 unstable adds a `skill` command type.

## 15. UNVERIFIED items (collected)

- The Claude ExitPlanMode tool name in 0.3.347, and the side_question request shape (not in public typings).
- Completeness of the `claude-codes` control coverage.
- Provenance of the crates.io `claude-agent-sdk` 0.1.1.
- Codex subagent notification names (item type `collabAgentToolCall` and `subAgent*` session sources are verified in the T3 pin).
- Gemini CLI effort/compaction over ACP; Gemini hooks surface; the headless `gemini -p --output-format stream-json` schema (not checked).
- Grok Build / Cursor ACP feature surface; the `cursor/*` ACP extension methods. (The Cursor→Grok Build announcement is now verified, §12.)
- Amp interrupt, model, and mode switching; Amp hooks.
- opencode 2.x full HttpApi list (page only partly read) and its TUI-only commands. (opencode ACP protocol version 1 is now verified.)
- FreeHand hooks; any relationship between T3's `fx` provider (`fx.sh`) and Microsoft FreeHand.
- Copilot SDK hook API names.
- Suitability of typify or similar for Codex JSON Schema → Rust.
- `oneharness` maturity.

---

## Verification (adversarial pass, 2026-12-14)

Each claim was re-checked against the cited primary source. Local sources: T3 `v0.1.16` checkout (`git describe` = `v0.1.16`), the unpacked SDK `/tmp/rp6-sdk/package` (version 0.3.347, `claudeCodeVersion` 2.1.347), ACP release schemas `/tmp/rp6-acp/*`, and the probe outputs `/tmp/rp6-scripts/*.jsonl` (re-parsed). Remote sources: crates.io API, the GitHub API (`gh`), the live ACP registry JSON, and the official vendor docs pages.

### Claims checked

| # | Claim | Result |
|---|---|---|
| 1 | T3 pins `claude-agent-sdk ^0.3.321`, `@cursor/sdk 1.5.5`, `@opencode-ai/sdk ^1.3.15` at `apps/server/package.json:37,39,93` | Confirmed |
| 2 | ACP codegen pin is v2 `schema-v2.0.0-alpha.3` / v1 `schema-v1.35.0` from `schema.unstable.json`; Codex pin is `687a119f…` | Confirmed (`generate.ts:16-17,99`; codex `generate.ts:16`) |
| 3 | Codex client→server method count is 110 | **Wrong: 108.** Server→client requests = 10 (confirmed). Notifications are 85, not "about 90" |
| 4 | `SDKControlRequestInner` has 41 subtypes, and the §3.3 table lists them all | Confirmed: 41 union members and 41 table rows. Directions for `can_use_tool`, `elicitation`, `hook_callback`, `mcp_message`, `request_user_dialog` match the d.ts |
| 5 | `PermissionMode` = `default, acceptEdits, bypassPermissions, plan, dontAsk, auto` (`sdk.d.ts:2805`) | Confirmed |
| 6 | Base spawn args `--output-format stream-json --verbose --input-format stream-json`; `--permission-prompt-tool=stdio`; other flag literals | Confirmed in `sdk.mjs` (all 16 sampled flags present) |
| 7 | Claude probe: 49 commands, models `default, opus, fable, sonnet, haiku` with `low..max`, 6 agents, 12 capabilities | Confirmed. 48 are `builtin`; the 49th is a plugin skill |
| 8 | `pending_*_requests` are on the initialize reply | Confirmed, with a placement correction (envelope level, not inner payload) |
| 9 | T3 Claude steering uses `priority: "next"` (`ClaudeAdapterV2.ts:16509-16510`) and calls `setModel`/`applyFlagSettings`/`setPermissionMode`/`setMcpServers`/`stopTask`/`getContextUsage` at the cited lines | Confirmed |
| 10 | §11 capability matrix (9 providers × 12 flags) | Confirmed flag by flag against each adapter's capability object. `providerCanRollbackConversation` is false only for generic ACP and Muse |
| 11 | Pi rejects plan mode (`provider-pi/src/server/adapter.ts:520-521`) and always injects a permission extension (`:538`) | Confirmed |
| 12 | ACP v1.38 vs v2 beta.7 method sets (no `session/load` and no `set_mode` in v2; `fs/*` and client `terminal/*` removed; `tool_call/cancel` and `terminal/cancel` added; fork/rewind unstable in both) | Confirmed from `meta.json`/`meta.unstable.json`. `SessionConfigOptionCategory` = `mode, model, model_config, speed, thought_level` confirmed. `UsageUpdate {used,size,cost{amount,currency}}` confirmed |
| 13 | agy 1.5.28 probe: v1, caps incl. `fork`, `mcpCapabilities {http}`, 8 models, `thought_level` `low,high`, modes `default, accept-edits, plan`, 4 auth methods | Confirmed |
| 14 | Gemini ACP: `loadSession`, `sessionCapabilities {close}`, `mcpCapabilities {http, sse}`, modes `default, autoEdit, yolo, plan` (plan only if enabled), `unstable_setSessionModel` | Confirmed against the fetched source copies (`gem-rpc.ts:85-110,227`; `gem-utils.ts:268-295`) |
| 15 | pi probe: 438 models; thinking levels `low, medium, high`; `get_state` keys; doc quote that "Built-in TUI commands … are not included"; LF-only framing (U+2028/9) | Confirmed (`rpc-commands.md:834`, `rpc.md:54,67-69`). The 35 RPC commands in §6 match the doc headings exactly |
| 16 | Toad is ACP v1 only with no config-option handling; uses `set_mode`, `available_commands_update`, `usage_update` | Confirmed (`PROTOCOL_VERSION = 1` at `agent.py:32`; no "config" string in `agent.py`). **Missing:** the Grok Build TOML; added |
| 17 | Zed pins `agent-client-protocol =5.8.0` with `schemars, unstable, unstable_protocol_v2` (`Cargo.toml:520`); `acp/{v1,v2}.rs` exist | Confirmed |
| 18 | ACP registry entries and versions (11 harness-related ids; FreeHand absent) | Confirmed against the live registry (46 agents total) |
| 19 | FreeHand ACP: no model/mode selectors; no list/fork, v2, client fs/terminal or permission requests; a busy second prompt is rejected; 64 sessions per process; README "no sandbox and no approval prompt"; latest tag v0.1.5 | Confirmed (`microsoft/FreeHand` `docs/acp.md:27,98-104,128`; README:207) |
| 20 | Copilot ACP: "Model: not covered" | **Wrong.** The phrase is not on the page, and `/model` is among the advertised ACP built-ins. Rows corrected |
| 21 | Copilot SDK RPC names (`session.queue.appendSteering`, `session.model.setReasoningEffort`, `session.history.rewind`, `session.fleet.start`, …) | All 28 sampled names present in `copilot-rpc.ts`. `copilot-sdk` 2.0.13 (MIT, MSRV 1.94, 2026-12-14) confirmed. The crates.io repository field still says `github/copilot-sdk`, which redirects to `microsoft/copilot-sdk` |
| 22 | Amp stream-json: `steer?: boolean` input; `system/init`, `subagent_finished`; no cost field; nothing on model/mode/slash | Confirmed (`ampcode.com/docs/cli/streaming-json`) |
| 23 | opencode ACP: one prompt at a time (second errors); stdio+HTTP MCP, no SSE, no MCP-over-ACP; audio ignored; `available_commands_update` with directory commands, `compact`, skills | Confirmed, protocol v1 |
| 24 | Codex TUI `enum SlashCommand` list; `app-server --listen stdio://|unix://|ws://`; `generate-ts`/`generate-json-schema`/hidden `generate-internal-json-schema` | Confirmed (68 variants). The listen values also include `unix://PATH` and `off` (`codex-main.rs:592-602`) |
| 25 | Crates: `agent-client-protocol` 5.9.0 (MSRV 1.88, feature list), `-schema` 1.25.0, `claude-codes` 2.1.348, `codex-codes` 0.169.33, `pi-codes` 1.10.0, `oneharness` 0.40.2, `claude-agent-sdk` 0.1.1 → `anthropics/claude-agent-sdk-rust` unresolvable, `codex-app-server-protocol` 0.63.0 (namastexlabs) | All confirmed via the crates.io API and `gh repo view` |
| 26 | Cursor → Grok Build rename (was "secondary sources only") | Now confirmed from the official grok.com post dated 30 Nov 2026 |
| 27 | `claude-agent-acp` README: `/mcp reconnect/enable/disable` and `/plugin` are refused in SDK mode; CLI ≥ 2.1.328 | Confirmed (README lines 21-22, 51) |
| 28 | Antigravity steering from 1.5.0 (`AntigravityAcpSupport.ts:83-91`); goal pause/resume/clear unsupported (`providers-antigravity.md:37`) | Confirmed |

### Corrections made in place

1. §4: Codex client methods 110 → **108**; notifications "about 90" → **85**; noted T3 reaches `thread/sample` and `thread/backgroundTerminals/*` with raw requests outside the pin.
2. §2a Codex subagents: replaced the UNVERIFIED `thread/start.multiAgentMode` claim with verified facts. The item type is `collabAgentToolCall` and the session sources are `subAgent*`. `multiAgentMode` exists only on upstream main, not in T3's pin.
3. §2b, §5.1, §14 Copilot: "Model: not covered" was not on the source page. `/model` is an advertised ACP built-in. Added the documented built-in list, the fallback that sends unknown commands to the model, and TCP mode with `--port`.
4. §5.1 opencode: protocol "v1 (assumed)" → verified v1.
5. §12 Toad: added the missing Grok Build agent (`grok agent stdio`).
6. §1/§12/§15: Cursor → Grok Build is now verified from the official post. Added the nuance that xAI's Grok Build CLI predates the merger.
7. §2a Claude rewind: added the undocumented `rewind_conversation` control request, whose existence is shown by capability `rewind_replaces_restart_v1`.
8. §3.2: `pending_*_requests` sit on the control_response envelope, not inside `response`.
9. §2a: the 49 probe commands are 48 built-in plus 1 plugin skill.

### Residual doubts

- The `rewind_conversation` and `side_question` control request shapes are not in the public typings.
- The T3 docs say to disable claude-agent-acp v2 with `CLAUDE_AGENT_ACP_EXPERIMENTAL_V2=0` (`docs/user/providers-acp.md:5`). The adapter README documents `CLAUDE_AGENT_ACP_PROTOCOL=auto|v1|v2`. Whether both are honoured was not checked.
- Not re-checked: Gemini nightly version `v0.75.0`, `claude-codes` download counts and coverage, FreeHand issue numbers `#350`/`#362`, and the Zed `v2.rs` line ranges.
- Copilot `/model` over ACP: it is advertised, but whether it switches the model of a running ACP session (versus printing info) is undocumented.

### Missing areas (noted, briefly filled where possible)

- **Headless one-shot JSON for Gemini** (`gemini -p --output-format stream-json`) is still unchecked.
- **The upstream Codex surface is ahead of T3's pin.** Upstream `codex-rs/app-server-protocol` already has `multiAgentMode` and more methods. A Rust client built from upstream main would target a newer API than T3 v0.1.16 uses.
- **The Toad agent catalogue** is wider than this file's harness list. It has 21 TOMLs on main, including goose, kimi, kiro, openhands, vibe (Mistral) and Docker, which a "toad-like" wrapper may be compared against.
