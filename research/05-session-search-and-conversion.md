# 05 — Unified session search and cross-harness conversion (FACTS)

Scope: facts only, no decisions. Gathered 2026-12-14.
- T3 source: `/tmp/t3code-research/repo` at tag `v0.1.16`. "T3:" paths below are relative to that root.
- Local harnesses inspected: Claude Code 2.1.346, agy 1.5.28 (run through T3's managed profile), pi 1.10.0. Codex, Gemini CLI, opencode, Cursor, Copilot, Amp and FreeHand are not installed here.
- Local inspection read structure and field names only. No conversation text or secret values were read or recorded. `~/.t3/userdata/providers/antigravity/<hash>/antigravity-acp/` holds an OAuth token file. It was not opened.
- Third-party repos were shallow-cloned read-only into `/tmp/rp-clones/` (session-migrate, coding_agent_session_search, franken_agent_detection, FreeHand, cross_agent_session_resumer).
- UNVERIFIED marks anything not confirmed from a primary source or locally.

---

## 1. How T3 Code carries a conversation across providers, models, versions and machines

T3 has **seven** separate mechanisms, one per row of the table below. (An earlier draft said five.) `thread-migration.md` covers only V1→V2 database migration, not provider migration.

### 1.1 Summary table

| Mechanism | Trigger | What is carried | Representation in the target | Source |
|---|---|---|---|---|
| **V1→V2 DB migration** ("thread migration") | First V2 launch copies `state.sqlite` → `statev2.sqlite` | Thread metadata (title, project, provider/model, modes, branch/worktree, archive/settle/snooze/pin, linked PR), user/assistant messages, timestamps, supported attachments. **Not** carried: live provider sessions, run records, checkpoints/diffs, tool activity, approvals, plan history | Rows in T3's own DB. The first message after migration starts a **fresh provider session** through the portable-handoff budget | T3: `docs/user/thread-migration.md:1-12` |
| **Portable handoff** (provider switch, portable restart, fork the provider can't resume natively, context overflow) | `decideProviderSessionTransition` returns `create_with_handoff` | Budgeted selection of T3 turn items: user/assistant messages, `command_execution` (command, exit code, output tail ≤2,000 chars), `error`, `run_interrupt_result`, `file_change` (paths only), `proposed_plan`. **Not** carried: reasoning traces, raw tool-call state, attachments | Codex: native `thread/inject_items` with Responses-API items. Everyone else: **inline text** prepended to the next prompt (`<context>\n\nUser message:\n<text>`) | T3: `docs/user/portable-handoffs.md:1-20`; `packages/provider-core/src/server/handoffBudget.ts:153-226`; `apps/server/src/orchestration-v2/ContextHandoffDelivery.ts:27-29,160-200`; `apps/server/src/orchestration-v2/Adapters/CodexAdapterV2.ts:9662-9690` |
| **Native fork** (same provider) | Thread fork / checkpoint fork | The provider's own history | Provider fork API (table 1.4) | T3: `apps/server/src/orchestration-v2/ThreadForkService.ts:169` ("Only native forks retain this context; portable handoffs rebuild it.") |
| **Agent session import** (Welcome page / Settings → Projects "Import projects and their threads") | User picks projects | **Claude, Codex and Pi only.** Reads each harness's on-disk transcript directly. Keeps the first user prompt plus the most recent visible user/assistant messages, ≤200 total. Tool activity and attachments are omitted. The thread is then **bound to the native session id**, so continuing it **resumes natively**: no handoff, no conversion | T3 thread with `historyOrigin: "v1_import"`, plus a provider-thread row holding `nativeThreadRef = {nativeId: <session id or, for Pi, the file path>}` | T3: `docs/user/welcome-page.md:34-47`; `apps/server/src/project/AgentSessionImporter.ts:226-273,353-418`; `apps/server/src/project/AgentSessionScanner.ts` |
| **ACP native session list/import** | Provider card → **List sessions** | History replayed by ACP `session/load`, captured from the adapter snapshot | Run-less user/assistant/reasoning messages; the thread is bound to the ACP session id | T3: `docs/user/providers-acp.md:30`; `apps/server/src/project/AgentSessionImporter.ts:513-603` (`importNativeHistory`); `packages/provider-acp/src/server/AcpSessionRuntime.ts:2824-2839` (`session/list`) |
| **Cross-machine thread move** ("Continue on another machine") | User or agent request; the thread must be idle | Conversation plus git state (unpushed commits and uncommitted edits as `t3code/moved/…` branches, bundle ≤50 MB). The target thread starts with a continuation prompt | Peer-to-peer over linked environments. Linking takes an address plus a pairing code (`t3 environment link <address> --pairing-code <code> --access <mode>`), so it does **not** require T3 Connect (`docs/user/remote-access.md:95-103`). The target receives the thread through the `t3_thread_import` MCP tool, which is offered only to linked callers (`apps/server/src/mcp/toolkits/project/tools.ts:209-227`). Ignored files such as `.env` stay behind. Subagent threads stay on the source machine. | T3: `docs/user/remote-access.md:111-127`; `apps/server/src/peer/handoff/ThreadHandoff.ts` (`DEFAULT_CONTINUATION`) |
| **Outside agents** | External MCP clients (Claude Code, Codex, ChatGPT) connect to `https://<env>/mcp` | Nothing is converted. Outside agents **read and drive** T3 threads through MCP tools (`t3_thread_list/read/launch/send/wait/search`, …). T3 also offers `t3 thread start/send/show/configure/list` host scripts | MCP tools and events | T3: `docs/user/outside-agents.md:1-60` |

### 1.2 Portable handoff internals (exactly what goes over)

- **Decision** (T3: `apps/server/src/orchestration-v2/ProviderSessionTransitionPolicy.ts:87-142`). Possible outcomes are `reuse`, `switch_model_in_session`, `restart_and_resume`, `create_with_handoff` and `reject`.
  - A different driver or continuation key gives `create_with_handoff`.
  - A model change on the same instance follows the adapter's own `selectionTransition`: `apply_on_next_turn` keeps the session, while `restart_session` restarts and resumes natively.
  - A change of instance, runtime mode or workspace gives `restart_and_resume`.
- **Strategies** (T3: `apps/server/src/orchestration-v2/ContextHandoffService.ts`):
  - `delta_since_target_last_seen` / `full_thread_summary` (`prepareProviderHandoff`, :511-592).
  - `fork_delta_summary` (merge-back, :441-509).
  - `manual_context` for legacy V1 import (:380-439; summary text ≤32,000 chars, :315-371).
  - `manual_context` for side chats (≤8,000 chars of parent digest, :275-309).
- **Budget** (T3: `packages/provider-core/src/server/handoffBudget.ts`):
  - `T3CODE_CONTEXT_HANDOFF_TOKEN_CAP` defaults to 16,000 and is clamped to 1,024–64,000. The byte cap is min(64,000, tokenCap×4) (:15-20, :109-111).
  - The fallback window is 128k. When the provider has **not** reported context usage, the work reserve is max(16k, window/4), capped at window/2. When usage is measured, the reserve is min(16k, window/2), because "a measured native session keeps compacting on its own" (:114-141, verified).
  - Selection priority: latest user message, latest assistant message, first user message, latest tool/activity item, then other conversation newest-first, then everything else newest-first (:298-305).
  - Each historical message is rendered as `[Historical <role>; <kind>; thread=…; run=…; item=…; provider-thread=…; status=…]\n<text>` (:198-200).
  - A header names the coverage and tells the agent to recover omitted items with `t3_thread_read({threadId, view:"activity", itemId, …})` (:318-328). In other words, **omitted history stays reachable by a tool call**, not by replay.
- **Delivery** (T3: `apps/server/src/orchestration-v2/ContextHandoffDelivery.ts:32-200`):
  - The adapter may implement `injectHistory`. Only Codex does: `thread/inject_items`, whose params are "Raw Responses API items to append to the thread's model-visible history" (T3: `packages/effect-codex-app-server/src/_generated/schema.gen.ts:54456-54465`).
  - Otherwise the history is inlined before the user text.
  - Slash-command-looking words in the history are neutralised with U+2060 because "agy runs a known command found anywhere in the prompt" (:15-20).
  - Delivery state moves through `pending` → `injected` | `inline`. An ambiguous delivery forces a fresh native thread (`ContextHandoffDeliveryUncertainError`).
- **Conclusion:** T3's cross-provider conversion is **(a) transcript rendered into the first prompt (or Codex item injection)**. It never synthesises a native session file in another harness's format.

### 1.3 Agent session import internals (closest T3 analogue to "unified session browse")

| Aspect | Fact | Source (T3) |
|---|---|---|
| Sources | `AgentSessionSource = "claudeAgent" \| "codex" \| "pi"` | `packages/contracts/src/agentSessions.ts:5` |
| Claude discovery | `<CLAUDE_CONFIG_DIR or ~/.claude>/projects/**`. The id must be a UUID, otherwise the session is "unresumable" | `apps/server/src/project/AgentSessionScanner.ts:1618-1632`; `AgentSessionImporter.ts:50-51,245-253` |
| Codex discovery | `<CODEX_HOME>/sessions/YYYY/MM/DD/rollout-*.jsonl[.zst]`, newest first. Project roots come from `state_5.sqlite` (`threads JOIN project_roots`). Titles come from `session_index.jsonl` (`{id, thread_name}`). History bases come from `archived_sessions/` | `AgentSessionScanner.ts:203-213,1596-1616,1712-1760,2354-2400` |
| Pi discovery | `PI_CODING_AGENT_SESSION_DIR` → `PI_CODING_AGENT_DIR/sessions` → `~/.pi/agent/sessions`. **Pi resumes by session file path** | `packages/provider-pi/src/server/usage.ts:175-187`; `AgentSessionImporter.ts:255-257` |
| Record fields parsed | `type,id,parentId,name,timestamp,cwd,sessionId,aiTitle,customTitle,isSidechain,isMeta,isCompactSummary,message{role,content,model},attachment,payload{id,session_id,type,role,message,model,cwd,history_base,content,…}` | `AgentSessionScanner.ts:111-162` |
| Hidden / skipped | Claude records with `isSidechain`, `isMeta` or `isCompactSummary`. Codex rollouts whose `session_meta.payload.source` has `subagent`/`subAgent`. Pi: only the active branch (leaf→root via `parentId`) | `AgentSessionScanner.ts:365-367,566-585,939-970` |
| Limits | Recent window 30 days; ≤200 messages kept (first user message plus the newest 199); skip files >4 GiB, >32 MiB kept text or >100,000 records; ≤100 transcripts per pass; ≤5,000 transcripts per source scanned | `AgentSessionScanner.ts:75-94,716,851`; `docs/user/welcome-page.md:41-47` |
| Identity / dedup | Stores `{provider, providerInstanceId, providerSessionId, filePath, size, mtimeMs, device, inode, birthtimeMs}` per imported transcript. Re-import updates messages until the thread has its own runs | `packages/contracts/src/agentSessions.ts:8-20`; `AgentSessionImporter.ts:288-351` |
| Worktree attribution | A session whose cwd is a linked worktree of the project gets `branch` and `worktreePath` set | `AgentSessionImporter.ts:199,271,371-372` |
| Continuation | `resumeCursor = {threadId, resume:<claude session id>}` for Claude, `{threadId: <nativeId>}` otherwise, so **native resume**. Nothing is converted | `AgentSessionImporter.ts:258-273` |

### 1.4 Native fork / continuation APIs T3 uses per driver

| Driver | Fork | Read history | Source (T3) |
|---|---|---|---|
| Claude (Agent SDK `^0.3.321`) | SDK `forkSession` (+ `resumeSessionAt` to cut at a message uuid) | `getSessionMessages`, `getSubagentMessages` | `apps/server/package.json:37`; `apps/server/src/orchestration-v2/Adapters/ClaudeAdapterV2.ts:55-75,1965-1989,2518-2555` |
| Codex app-server | `thread/fork` (params include `threadId, lastTurnId, excludeTurns, cwd, model, ephemeral…`) | `thread/read`, `thread/turns/list`, `thread/items/list`. `thread/resume` description: resume "By thread_id … By history: instantiate the thread from memory … By path" | `CodexAdapterV2.ts:10823-10829`; `packages/effect-codex-app-server/src/_generated/schema.gen.ts:54209-54226,55054` |
| ACP agents (incl. agy) | `session/fork` when negotiated ("can only fork the current session head") | `session/load` replay (agy prefers `session/resume` because "Loading history replays tool calls; resume avoids replay") | `packages/provider-acp/src/server/adapter.ts:13917-13929,13794-13804`; `apps/server/src/orchestration-v2/Adapters/AntigravityAdapterV2.ts:315-318` |
| Pi | CLI `--fork <sessionFile>` (`--session-dir`) | Pi session file | `packages/provider-pi/src/server/adapter.ts:3186-3225,3344,4874-4917` |
| opencode | Server API fork | — | `packages/provider-opencode/src/server/v2/adapter.ts:5969-5993` |
| Cursor | **Fails**: "Cursor Agent SDK does not expose native agent forks." | — | `packages/provider-cursor/src/server/adapter.ts:3908-3915` |

### 1.5 T3 already writes Claude transcripts directly (evidence that native synthesis is viable)

In background compaction, T3:
1. forks the Claude session;
2. has the copy `/compact`;
3. **appends** the source's tail to the copy's `.jsonl`.

Each appended line gets fresh `uuid`s, a relinked `parentUuid`, the new `sessionId`, `forkedFrom: {sessionId, messageUuid}`, rewritten `sourceToolAssistantUUID`, and a trailing `last-prompt` record with `leafUuid`. Claude then resumes the spliced file. The code comment says it "Reads Claude Code's undocumented session transcript. Anything this does not recognize makes the callers give up".

Source (T3): `apps/server/src/orchestration-v2/Adapters/claudePreparedCompaction.ts:1-5,94-118,280-376`; `ClaudeAdapterV2.ts:16990-17040` (`fileSystem.writeFileString(copyTranscript.path, …, {flag:"a"})`).

### 1.6 T3 thread search (its own DB, not harness files)

- An SQLite **FTS5** contentless table `orchestration_v2_message_search(text, content='', contentless_delete=1, tokenize='trigram remove_diacritics 1')`, kept in sync by triggers.
- It falls back to scanning when the SQLite build lacks the trigram options.
- It excludes archived, deleted, subagent, side-chat, workflow-step, delegated and departed threads (`messageSearchIndex.ts:22-39`). It indexes only finished `assistant` messages and `user` messages whose `createdBy` is `user` (`:46-57`). Tool activity, reasoning and command output are **not** searchable.
- On this server (t3-host, verified 2026-12-14), only **3 of 835** live threads pass that filter. 393 are workflow steps and 437 are subagents. T3's own search therefore covers almost none of the automated work.
- Source (T3): `apps/server/src/persistence/Migrations/069_ThreadMessageSearch.ts:11-50`; `apps/server/src/orchestration-v2/messageSearchIndex.ts:22-60`; `apps/server/src/orchestration-v2/ThreadSearch.ts:84,366,477`.
- The prior GUI inventory lists it as "Command palette & cross-Environment thread search (`orchestration.searchThreads`)" (`origin/research/gui-feature-inventory:research/04-gui-feature-inventory.md:261`).

---

## 2. Per-harness on-disk session storage

### 2.1 Master table

| Harness | Path | Container / format | Resume by id | External creation (write files → harness resumes) | Source license |
|---|---|---|---|---|---|
| **Claude Code** | `${CLAUDE_CONFIG_DIR:-~/.claude}/projects/<cwd with every non-alnum char → '-'>/<session-uuid>.jsonl`. Subagents: `<uuid>/subagents/agent-<id>.jsonl` + `.meta.json`. Workflows: `<uuid>/subagents/workflows/wf_*/…`. Also `<uuid>/tool-results/*.txt`, `<uuid>/custom-title.json` | JSONL, UUID graph (`uuid`/`parentUuid`) | `claude --resume <uuid>` / `-c`; `--fork-session`; `--session-id <uuid>` | **Yes (verified by third parties and by T3).** Placing a valid transcript at the native path was enough for `claude --resume <uuid>`; no index file is needed (session-migrate `docs/format-compatibility.md`, "Claude Code"). T3 appends to transcripts (§1.5). The format is undocumented and changes between versions | Proprietary; `anthropics/claude-code` has no SPDX license (GitHub API `license: none`) |
| **Codex CLI** | `${CODEX_HOME:-~/.codex}/sessions/YYYY/MM/DD/rollout-YYYY-MM-DDTHH-MM-SS-<uuid>.jsonl`. Older rollouts are zstd-compressed `.jsonl.zst`. Rewound rollouts are named `<threadId>_<rolloutId>`. Also `archived_sessions/`, `session_index.jsonl` (titles), `state_5.sqlite` (derived index: `threads`, `project_roots`) | JSONL envelope stream `{timestamp, [ordinal], type, payload}` | `codex resume [SESSION_ID or session name] [--last] [--all] [--include-non-interactive]` and `codex fork` (picker by default, `--last`) (verified on `openai/codex` main, `codex-rs/cli/src/main.rs:203-225,355-369`, 2026-12-14). App-server `thread/resume` by id, path or history; `thread/fork` | **Yes.** "Explicit UUID resume fell back to scanning rollout files and repaired its state without a pre-created database row." Writers emit only the rollout (session-migrate `docs/format-compatibility.md`, "Codex CLI"). Codex 0.147+ "root paginated" rollouts use a different authority (see 2.3) | Apache-2.0 (`openai/codex/LICENSE`) |
| **Antigravity CLI (agy)** | Default root `~/.gemini/antigravity-cli/`. T3-managed root `~/.t3/userdata/providers/antigravity/<hash>/antigravity-acp/` (verified locally). Contents: `conversations/<uuid>.db` (+`-wal`/`-shm`), `conversation_summaries.db` (picker index), `jetbox_summaries_proto.pb` (summary cache), `brain/<uuid>/.system_generated/logs/transcript.jsonl` and `transcript_full.jsonl` (+ `chunks/`), `brain/<uuid>/.system_generated/{messages,subagents,steps/<n>/output.txt}`, `jetski_state.pbtxt` | **One SQLite DB per conversation holding protobuf blobs.** Also a readable JSONL mirror in `brain/` | `agy --conversation <id>` (aliases `-r`, `--resume`); `-c/--continue`; `agy conversations list\|clean\|compact`; ACP `session/load`/`session/resume` (`agy --help`, local 1.5.28) | **Yes, with build pinning.** session-migrate built DBs from scratch with a clean-room protobuf encoder. They loaded in the real TUI and were resumed with `agy --conversation … --print` on exact builds 1.1.16 and 1.4.12 (Linux x86_64). 1.4.12 also needs registration in `jetbox_summaries_proto.pb` "for reliable cold discovery". Other builds are unsupported, and the installer verifies the executable's size, digest and version (session-migrate `docs/antigravity-format.md:8-21`). session-migrate targets the default root `~/.gemini/antigravity-cli/`. A T3-managed agy instance uses a different root, so the target would have to be the T3 profile path. UNVERIFIED for 1.5.x | Proprietary binary (no public source repo found; UNVERIFIED) |
| **Gemini CLI** | `~/.gemini/tmp/<project_hash>/chats/session-*.json` (newer also `.jsonl`; delegated: `chats/<parent>/<agent>.jsonl`). Manual saves `~/.gemini/tmp/<hash>/<tag>.json`. Checkpoints `~/.gemini/tmp/<hash>/checkpoints`, shadow git `~/.gemini/history/<hash>` | JSON (one object per session) / JSONL | `gemini --resume [latest\|<index>\|<uuid>]`, `--list-sessions`, `/resume` | casr lists Gemini as a write target (casr README). Not verified here (UNVERIFIED) | Apache-2.0 (`google-gemini/gemini-cli`) |
| **pi** | `${PI_CODING_AGENT_SESSION_DIR \| PI_CODING_AGENT_DIR/sessions \| ~/.pi/agent/sessions}/--<cwd: leading sep removed; / \ : → ->--/<timestamp>_<session-id>.jsonl` | JSONL, v3 **tree** (`id`/`parentId`) with a header line | `pi --session <path\|id>`, `-c/--continue`, `-r/--resume`, `--fork <path\|id>`, `--session-id <id>`, `--session-dir <dir>`; in-app `/import <path>` | **Yes, officially.** `/import <path>` imports "a JSONL session, preserving its ID and working directory". The SDK has `SessionManager` and `AgentSessionRuntime.importFromJsonl()`; "Restore external history by constructing the session with a manager containing those entries" (pi `docs/slash-commands.md:31`, `docs/sdk.md:38-58`) | MIT (`earendil-works/pi`) |
| **Microsoft FreeHand** | `${FREEHAND_HOME:-~/.freehand}/sessions/<YYYYmmdd-HHMMSS-hex6>/` holding `session.json` (id, cwd, project, created, interactive, worktree{branch,base}), `config.json`, `prompt.md`, **`transcript.json`**, `log/journal.jsonl`, `log/outputs/`, `.state/meta.json`, `messages.json`, `images/`, `snapshots.json`, `snapshots.git`. Call trace kept outside the tree. Trash `~/.freehand/trash`. Workspaces `~/.freehand/workspaces/<id>/` | JSON / JSONL. `transcript.json` is "the input items sent to the model … an edited file replaces the in-memory transcript before the next call", in the native API format of `provider` (`openai-responses \| anthropic \| openai-chat`) | `freehand --resume ID`, `-c`, `--resume ID --fork`, `freehand sessions [--all]`, `sessions export`, `freehand acp` (v0.1.4) | **Likely trivially yes.** The transcript is a plain editable list of provider API input items that the runtime re-reads each turn (FreeHand `src/freehand/runtime/agent.py:1-18`; `src/freehand/session.py:1-5,574-603`). Not tested (UNVERIFIED) | MIT (`microsoft/FreeHand`) |
| **opencode** | ≥1.2: `~/.local/share/opencode/opencode.db` (SQLite tables `session`, `message`, `part`, JSON in `data` columns). 2.x: `session_v2`, `session_message`, and from 2.4 `session_part`. Pre-1.2: `~/.local/share/opencode/storage/{session/<projectID>/<id>.json, message/<sessionID>/<msgID>.json, part/<msgID>/<partID>.json}` | SQLite with JSON blobs (current) / JSON files (legacy) | `opencode --session <id>` (partly verified: the unreleased Rust client `opencode-native` builds its reopen command as `<cli> --session <id> [--standalone]`, `anomalyco/opencode` `packages/cli-rs/crates/tui/src/features/program_resume.rs:31-41`; the TS CLI flag itself was not re-read); official `opencode export [id] --pure` / `opencode import <file> --pure` (1.17.x); `opencode session import/export --standalone` (2.0.x) | **Yes, via the official importer**, not by writing the DB. session-migrate uses only public import/export and "never writes either SQLite database" (`docs/opencode-v2.md`; `docs/format-compatibility.md`) | MIT (`anomalyco/opencode`, formerly `sst/opencode`) |
| **Cursor CLI** (`agent`, symlinked as `cursor-agent`) | `<CURSOR_CONFIG_DIR \| $XDG_CONFIG_HOME/cursor \| ~/.cursor>/chats/<md5(abs workspace path)>/<chat-uuid>/store.db` (+`meta.json`). ACP sessions `~/.cursor/acp-sessions/<id>/store.db`. IDE chats are separate (`state.vscdb`, `cursorDiskKV` keys `composerData:<id>`, `bubbleId:<composer>:<bubble>`). Readable JSONL under `~/.cursor/projects` is **not** the resume store | SQLite (`PRAGMA user_version=1`; `blobs(id TEXT PK = sha256 hex of bytes, data BLOB)`, `meta(key,value)` with hex-encoded JSON in key `0`), **content-addressed protobuf graph** | `agent --resume [chatId]`, `--continue`, `agent ls` (interactive only), `create-chat` | **Experimental, text only, single build.** session-migrate's clean-room encoder is pinned to `2026.03.20-44cb435` (Linux x86_64) and moves only user/assistant text (`docs/cursor-format.md`) | Proprietary |
| **GitHub Copilot CLI** | `${COPILOT_HOME:-~/.copilot}/session-state/<uuid>/events.jsonl` (+ `workspace.yaml`, `session.db`, `checkpoints/`, `files/`). Global `session-store.db` is a derived index. Legacy `~/.copilot/history-session-state/<id>.json`; before v1.0.11, flat `session-state/*.jsonl` | Append-only JSONL event log (schema version 1). Schema shipped as `copilot-sdk/generated/session-events.d.ts` from `session-events.schema.json` | `copilot --resume[=<id>]`, `-r`, `--continue`, `/resume` | **Yes.** session-migrate lists Copilot as a native target pinned to 1.0.70. Resume is fragile to malformed lines (issues #2649, #2012) | No OSS license (`github/copilot-cli`: SPDX NOASSERTION) |
| **Amp** | Authoritative threads live **server-side** (ampcode.com, `https://ampcode.com/threads/T-<uuid>`). A local cache is probed at `${XDG_DATA_HOME:-~/.local/share}/amp/threads/T-<uuid>.json` and VS Code `globalStorage/sourcegraph.amp` (franken_agent_detection `src/connectors/amp.rs:40-76,790-811`) | JSON (`messages[]`, roles labelled `human`/`agent` per connector comment :710) | `amp threads continue [T-id]`, `threads fork`, `threads export`, `threads compact` | **No credible path.** Threads are server-synced; the model and effort are pinned per thread at creation. Write paths exist in casr but are not verified (UNVERIFIED) | Proprietary |

### 2.2 Record schema: where each concept lives

| Concept | Claude Code (local 2.1.346) | Codex rollout | agy | pi v3 | FreeHand | Copilot CLI | Gemini CLI | opencode | Cursor CLI |
|---|---|---|---|---|---|---|---|---|---|
| User msg | `type:"user"`, `message:{role,content}` (string or blocks) | `response_item` `{type:"message",role:"user",content:[{type:"input_text"}]}` + `event_msg` UI mirror; 0.147+ paginated: `event_msg.item_completed` `UserMessage` TurnItem | step type `14` USER_INPUT, payload field `19` (text in field `2`); JSONL `type:"USER_INPUT"`, `source:"USER_EXPLICIT"` | `type:"message"`, `message.role:"user"` | provider-native input items in `transcript.json` | `user.message` (`content`, `transformedContent`) | `messages[].type:"user"` | `message`/`part` rows | protobuf blob (text) |
| Assistant msg | `type:"assistant"`, `message:{model,id,role,content,stop_reason,usage,…}` | `response_item` message `output_text` | step `15` PLANNER_RESPONSE, payload field `20` (text field `1`, msg id `6`); JSONL `PLANNER_RESPONSE` with `model,input_tokens,cache_read_tokens,output_tokens` | `role:"assistant"` with `api,provider,model,responseModel,usage,stopReason` | native items | `assistant.message` | `type:"gemini"` with `model,tokens` | part types | blob |
| Thinking | content block `thinking` (1,876 local); `thinkingDurationMs`, `thinkingDisplay` | reasoning response items (encrypted content possible) | planner fields for visible/raw thinking + signatures; JSONL `thinking` string | block `{type:"thinking",thinking,thinkingSignature,redacted}` | native | `reasoningText` (portable), `reasoningOpaque`/`encryptedContent` (session-bound) | `thoughts` | reasoning parts | — |
| Tool call | block `tool_use{id,name,input}` | `function_call{call_id,name,arguments(JSON string)}` | planner repeated field `7` `{1:id,2:name,3:args JSON}`; JSONL `tool_calls[{name,args}]` | block `toolCall` | native | `assistant.message.toolRequests`, `tool.execution_start` | `toolCalls` | tool parts | not portable |
| Tool result | `type:"user"` with block `tool_result{tool_use_id}` + rich `toolUseResult` object | `function_call_output{call_id,output}` | step `132` GENERIC (field `140`); JSONL `GENERIC` with `content,error,media` | `role:"toolResult"{toolCallId,toolName,content,isError}` | native + `log/outputs/` | `tool.execution_complete` | inside `toolCalls` | tool parts | — |
| Compaction | `system` `subtype:"compact_boundary"` (+`compactMetadata.preservedMessages`, `logicalParentUuid`) + user `isCompactSummary:true` (T3 `claudePreparedCompaction.ts:26-28,371-376`; not present in local sample) | `compacted{message \| replacement_history}` (may end in an encrypted `compaction` item) + `event_msg.context_compacted` | JSONL `CHECKPOINT` step type (11 local); "no proven compaction record" for writing (session-migrate) | `type:"compaction"{summary,firstKeptEntryId,tokensBefore,systemMessage}` | `runtime/compaction.py` (format UNVERIFIED) | `session.compaction_complete` | UNVERIFIED | compaction parts (v2) | — |
| Subagent / sidechain | separate file `subagents/agent-<id>.jsonl`, every record `isSidechain:true`, `agentId`; `.meta.json` keys `agentType, description, finished, isBuiltIn, model, modelNotNamed, pickedEffortModel, requestNonInteractive, requestShape, spawnDepth, toolUseId` | separate rollout with `session_meta.payload.source.subagent`, `parent_thread_id`, `agent_nickname/role/path`, `subagent_history_start_ordinal` | `brain/<id>/.system_generated/subagents/<uuid>.json` `{conversationId, spawnStepIndex, state, subagentDescriptor, workspaceUris}`; summaries `parent_conversation_id`, `nesting_depth` | not built in (extension `subagent/`); `usage` entries `kind:"subagent"` | — | events carrying `agentId` | delegated `chats/<parent>/<agent>.jsonl` | child sessions | subagent chats skipped by readers |
| Branching | `parentUuid` graph; `last-prompt{leafUuid}` = active leaf; `forkedFrom{sessionId,messageUuid}` | `session_meta.forked_from_id`, `history_base{thread_id,end_byte_offset}` | `parent_references` table (empty locally) | tree via `parentId`; `branch_summary`; header `parentSession` | `fork()` copies dir, journal `kind:"rewind"` | — | — | fork API | — |
| Model / effort | per record: `message.model`, `requestedModel`, `effort`, `perTurnEffort` (local: all `high`); `mode` records (`permissionMode` `bypassPermissions`/`plan`); `cost-state.modelUsage` | `turn_context{model, effort, summary, cwd, approval_policy, …}`; `session_meta{model_provider, effort, …}` | planner `model`; agy flags `--model`, `--effort none…max` | `model_change{provider,modelId}`, `thinking_level_change{thinkingLevel}`; assistant `thinkingLevel` | `config.json` (model/effort; `/model`, `/effort`) | `session.model_change` | per message `model` | message metadata | — |
| cwd / project / branch | **every** record carries `cwd`, `gitBranch`, `version`, `entrypoint` (local value `t3-code`), `sessionId`; dir name = encoded cwd (lossy, collisions possible); `pr-link{prNumber,prUrl,prRepository}` | `session_meta{cwd, git{commit_hash,branch,repository_url?}}`; Codex app moves keep the rollout cwd and record the project only in `state_5.sqlite` `project_roots` (T3 `AgentSessionScanner.ts:209-210`) | summaries `workspace_uris`, `project_id`; blob field `1`/`7` workspace file URI, `18` project | header `cwd`; dir encodes cwd; **no git branch field** in the documented format | `session.json` `cwd`, `project`, `worktree{branch,base}` | `workspace.yaml` | `projectHash` (hash of root) | project table | dir = md5(workspace) |
| Title | `custom-title{customTitle}`, `aiTitle`, `agent-name`; `<uuid>/custom-title.json {at,by,customTitle}` | `session_index.jsonl {id,thread_name}`, `thread_name_updated` | summaries `title`, `preview` | `session_info{name}` | `session.json` / rename | `session.title_changed`, `workspace.yaml` | — | session title | meta |

Notes on local Claude 2.1.346 (keys only, `~/.claude/projects`, 125 main + 131 subagent files; 134 on the verification recount):
- Top-level record `type`s observed: `assistant, user, api-request, attachment, api-request-route, last-prompt, custom-title, atis-latch, api-request-blob, tools-used, queue-operation, mode, api-request-shape, system, cost-state, agent-name, pr-link`. Subagent files add `started`, `launched` and `result`. (The earlier draft missed `result`.)
- All 21,822 records that carry `entrypoint` have the value `t3-code`. Every local Claude session was driven by T3, so none is an interactive `claude` session.
- Of the 128 project dirs, 120 are T3 worktrees (`-home-dev--t3-worktrees-<project>-t3-<hash>`). Grouping sessions by "project" therefore needs worktree→repo mapping, not just the dir name.
- Most of these are newer than the formats documented by third parties (session-migrate pinned Claude 2.1.209). Writers must expect format drift.

Notes on local agy 1.5.28 (T3-managed profile, 573 conversations):
- Per-conversation DB tables: `trajectory_meta(trajectory_id,cascade_id,trajectory_type,source)`, `steps(idx,step_type,status,has_subtrajectory,metadata,error_details,permissions,task_details,render_info,step_payload,step_format)`, `gen_metadata`, `executor_metadata`, `parent_references`, `trajectory_metadata_blob`, `battle_mode_infos`.
- Blobs are raw protobuf. The payload starts with field 1 = step type. They are **not** zstd.
- In the largest DB, `trajectory_meta` = type `4`, source `17`, and step types were 132, 15, 14, 23 and 101. This matches session-migrate's field map.
- The binary embeds the enum names `CORTEX_STEP_TYPE_*` (e.g. `USER_INPUT`, `PLANNER_RESPONSE`, `RUN_COMMAND`, `VIEW_FILE`, `CHECKPOINT`, `TASK_BOUNDARY`, `BRAIN_UPDATE`) from `exa.cortex_pb` (T3 `apps/server/src/provider/acp/AntigravityChildWork.ts:30`).
- `conversation_summaries.db` columns: `conversation_id,title,preview,step_count,last_modified_time,workspace_uris,status,source,project_id,agent_name,parent_conversation_id,nesting_depth,battle_id,winning_conversation_id,not_fully_idle,killed,last_user_input_time,last_user_input_step_index,app_data_dir,raw_summary,group_id`. There were 576 rows; status values `CASCADE_RUN_STATUS_IDLE|RUNNING`.
- The `brain/.../logs/transcript.jsonl` mirror has record keys `step_index, source, type, status, created_at, content, model, input_tokens, cache_read_tokens, output_tokens, tool_calls[{name,args}], thinking, error, media, truncated_fields`. Types: `GENERIC, PLANNER_RESPONSE, SYSTEM_MESSAGE, USER_INPUT, CHECKPOINT, ERROR_MESSAGE`. This is the easiest agy **read** path (cass reads it too: cass README :499).

Notes on pi (no local sessions dir exists; schema from the installed package docs `@earendil-works/pi-coding-agent@1.10.0/docs/session-format.md`):
- Entry types: `session` header `{version:3,id,timestamp,cwd,parentSession?}`, `message`, `model_change`, `thinking_level_change`, `usage`, `compaction`, `context_edit`, `branch_summary`, `custom`, `custom_message`, `label`, `session_info`.
- System messages patch `sections` and carry `toolsAdded`/`toolsRemoved`.
- The active context comes from `buildContextEntries()` walking leaf→root (:209-248).

### 2.3 Codex rollout structure (primary source)

- `RolloutLine = {timestamp, ordinal?, ...RolloutItem}` (`openai/codex` `codex-rs/history/src/lib.rs:701-707`).
- `RolloutItem` variants: `SessionMeta, DynamicToolsUpdated, ResponseItem, InterAgentCommunication, InterAgentCommunicationMetadata, Compacted, TurnContext, TokenUsageRecord, WorldState, SecurityRiskScore, RetainedContext, EventMsg` (same file, `pub enum RolloutItem`).
- Wire tags observed by T3 and session-migrate: `session_meta`, `response_item`, `event_msg`, `compacted`, `turn_context`, `world_state`.
- `SessionMeta` fields include `session_id, id, forked_from_id, parent_thread_id, timestamp, cwd, runtime_workspace_roots, originator, cli_version, source, thread_source, agent_nickname/role/path, model_provider, base_instructions, dynamic_tools, history_mode, history_base, subagent_history_start_ordinal, effort, summary`, plus `git: GitInfo{commit_hash, branch, …}` (`codex-rs/protocol/src/protocol.rs:3625-3700,3745-3750,3989-3995`, main as of 2026-12-14).
- `TurnContextItem` includes `turn_id, cwd, approval_policy, permission_profile, model, …` (:3804-3829).
- session-migrate notes that legacy rollouts treat `response_item` as canonical model history. 0.147+ "root paginated" rollouts make `event_msg.item_completed` TurnItems authoritative and require contiguous `ordinal`s. `history_base` forks and paginated subagents "remain fail-closed" (`docs/format-compatibility.md`, "Codex rollout model").

---

## 3. Feasibility

### 3.1 Unified full-text search: indexing approaches (facts and prior art)

| Approach | Facts |
|---|---|
| SQLite FTS5 | T3 uses FTS5 `trigram remove_diacritics 1` contentless tables with triggers, and falls back to a scan when unavailable (§1.6). Trigram matches 3+ char substrings case- and accent-insensitively (T3 migration comment `069_ThreadMessageSearch.ts:11-14`) |
| Tantivy | Lucene-like Rust library. There is no primary key: updates are `delete_term(id_term)` + `add_document`, visible after `commit()`. Readers default to `ReloadPolicy::OnCommitWithDelay` (directory watch), or use `Manual` + `reload()` (tantivy `src/indexer/index_writer.rs`, `src/reader/mod.rs`, `ARCHITECTURE.md` "Deletes", via Context7 `/quickwit-oss/tantivy`) |
| Hybrid (cass) | "SQLite is the source of truth for indexed conversations … All derived assets (lexical index, semantic vectors…) can be rebuilt". Lexical layer is Tantivy (frankensearch), with an SQLite FTS fallback. Optional local MiniLM embeddings with lexical fail-open. Uses the `notify` crate for watch mode and `zstd` for Codex `.jsonl.zst` (cass `README.md:102-118,236-267`; `Cargo.toml:52,58,110,167,182`) |
| Incremental change detection | T3 keys transcripts by `(device, inode, size, mtimeMs, birthtimeMs)` (`agentSessions.ts:8-20`). Amp "never bumps mtimes", so oversized threads are re-read (franken `amp.rs:472`). agy and Cursor need WAL-aware snapshots (SQLite backup API) because DBs are live (session-migrate `docs/antigravity-format.md` "Reading and installation"). Claude/Codex/pi/Copilot are append-mostly JSONL, so tail-offset reads are possible. Codex compresses older rollouts, which changes file identity (T3 `AgentSessionScanner.ts:205-208`) |
| Per-format read complexity | Easy (JSON/JSONL): Claude, Codex, pi, Copilot, Gemini, FreeHand, agy `brain/*.jsonl`, Amp cache. Medium (SQLite + JSON): opencode. Hard (SQLite + undocumented protobuf): agy `conversations/*.db`, Cursor `store.db` |

### 3.2 Conversion strategies

| Strategy | Fidelity | Works for | Facts / evidence |
|---|---|---|---|
| **(a) Transcript rendered into the first prompt** (T3 portable handoff, cli-continues, agent-session-resume) | Lossy. The model sees history as quoted text, not real turns. Budget-limited (T3: ≤64 kB). No tool-call structure, reasoning or prompt-cache continuity | Every harness, including Amp, Cursor and agy, with no version pinning | T3 §1.2; cli-continues "generates a structured context doc and injects it"; T3 even neutralises slash commands for agy (`ContextHandoffDelivery.ts:15-20`) |
| **(a′) Native history injection** | Better: real role-typed items | Codex only (`thread/inject_items`, Responses items); Codex `thread/resume` "By history" | §1.2; `schema.gen.ts:54456-54465,55054` |
| **(b) Native session synthesis** (write the target format, then `--resume`) | High for text + tools. Thinking is **never** portable (provider signatures / encryption). Compaction is lossy | Claude, Codex, pi, Copilot, FreeHand (likely), opencode (via official import), agy and Cursor (build-pinned, clean-room protobuf) | session-migrate (18 harnesses, 324 routes, MIT, Python); casr (Rust); resume-from (pi/Claude/Codex); reseat; session-bridge. Claude "placing a valid transcript at the native path was sufficient" |
| **(c) ACP `session/load` / fork APIs** | Within one agent only. Load replays history to the *client*; it does not import foreign history. `session/fork` forks the agent's own session | Agents with ACP (agy, FreeHand `acp` v0.1.4, Cursor ACP, Copilot/opencode/Claude via ACP adapters) | ACP: `session/list` stabilized 2026-03-09; `session/resume` stabilized 2026-04-22 (no replay; capability `sessionCapabilities.resume`); `session/close` stabilized 2026-04-23; `session/fork` is still a draft behind `unstable_session_fork`/`unstable_session_cursors` (RFD last revised 2026-12-10). ACP v2 was published as Draft on 2026-07-20 and moved to **Preview on 2026-11-20** (https://agentclientprotocol.com/updates; https://agentclientprotocol.com/rfds/session-fork). The claim that v2 makes list/resume/close baseline is UNVERIFIED: neither page states it. claude-agent-acp issue #1110: since v0.71.0 `session/fork` returns only an id, so call `session/load`/`resume` afterwards |
| **(c′) Harness-native fork with an injected prefix** | High within a harness | Claude SDK `forkSession`/`resumeSessionAt`; Codex `thread/fork{lastTurnId}`; pi `--fork`; Amp `threads fork`; FreeHand `--fork` | §1.4 |

### 3.3 Which pairs allow lossless-ish native synthesis (from third-party native validation)

session-migrate legend: *Supported* = meaning and linkage retained; *Lossy* = useful but something dropped.

| Pair | Status | Evidence |
|---|---|---|
| Claude ⇄ Codex | User/assistant text and tool name/input/ID/text results **Supported**. Tool error flag, model metadata, timestamps (Codex→Claude) **Lossy**. Thinking **Unsupported by design**. Subagents and inactive branches **Unsupported** | session-migrate `docs/format-compatibility.md` route table (validated Claude 2.1.209 / Codex 0.144.4) |
| pi → anything, anything → pi | Full portable adapter. pi keeps images, tool calls/results and compaction; pi is MIT with an official `/import` | session-migrate; pi docs |
| Claude/Codex/pi ⇄ Copilot | Full portable adapter (Copilot 1.0.70). `reasoningOpaque` dropped | session-migrate `docs/copilot-source-format.md` |
| X → opencode | Via official importer. v2 keeps text, linked tools, images and compaction summaries | session-migrate `docs/opencode-v2.md` |
| X → agy | Text + tool call/result as generic-tool steps. Thinking, compaction, system messages and images omitted. **Build-pinned** (1.1.16, 1.4.12) | session-migrate `docs/antigravity-format.md` |
| X → Cursor | **Text only**, one build | session-migrate `docs/cursor-format.md` |
| X → Amp | No known verified path. Threads are server-side | — |
| X → FreeHand | Plausible: `transcript.json` is raw provider input items (`anthropic`/`openai-responses`/`openai-chat`). Untested (UNVERIFIED) | FreeHand `runtime/agent.py:1-18,231` |
| X → Gemini CLI | casr claims a writer. Unverified here | casr README |

Cross-cutting facts:
- Session IDs are regenerated on the target.
- Same-format migration "creates a new independent session".
- Auth, hooks, MCP, permissions, live processes and model caches never move.
- Secrets inside transcripts *are* copied, because there is no redaction (session-migrate `docs/format-compatibility.md`, "What resumable means").

---

## 4. Prior art

| Tool | Kind | Lang / license | Coverage | Notes |
|---|---|---|---|---|
| **cass** — `Dicklesworthstone/coding_agent_session_search` | Search TUI/CLI | Rust; "MIT with OpenAI/Anthropic Rider" (SPDX NOASSERTION); 1,352★ | 30+ connectors incl. Claude, Codex, Gemini, Cursor, Copilot CLI, Amp, opencode, pi, Antigravity (IDE+CLI), Kimi, Qwen, Devin | SQLite (frankensqlite, FTS5) as the source of truth, Tantivy lexical, optional MiniLM semantic, `notify` watch, robot/JSON mode, `cass resume` |
| **franken_agent_detection** | Connector library used by cass | Rust; MIT | ~40 connectors | The best single reference for paths and parsers (`src/connectors/*.rs`) |
| **casr** — `Dicklesworthstone/cross_agent_session_resumer` | Converter via canonical IR | Rust; MIT + rider; 131★ | cc, codex, gemini (read+write), cursor (IDE `state.vscdb`), opencode (legacy plural-table DB read+write; 1.x and 2.x read only, "casr never writes into them"), agy (read only), amp (read+write via `amp threads continue --execute "Continue from @<id>"`, a prompt-handoff rather than file synthesis), grok (read+write, round-trip verified), + cline, aider, pi-agent, kiro… (casr `README.md:85-109`) | IR: Session{session_id, provider_slug, workspace, title, started_at, ended_at, messages, metadata, source_path, model_name}; Message{idx, role, content, timestamp, author, tool_calls, tool_results, extra}. Atomic write + read-back verify + rollback |
| **session-migrate** (`smigrate`) — `xhluca/session-migrate` | Converter | Python 3.11+, Linux; MIT; 208★ | 18 harnesses, 324 routes, all native-tested against pinned binaries with fake localhost model endpoints | The most rigorous format documentation available (docs/*.md). Content-free loss manifest |
| **resume-from** — `alexei-led/resume-from` | Converter plugin | TypeScript; MIT | pi, Claude, Codex | Strips tool-result bodies and vendor-only state, then writes a native target |
| **reseat** — `vuplea/reseat` | Converter | TypeScript; MIT | Claude ⇄ Codex ⇄ pi | Bidirectional sync-back. Checked against 100 Codex / 222 Claude / 70 pi real sessions (README per search) |
| **session-bridge** — `FacuVCanale/session-bridge` | Converter | Python; no license | Claude ⇄ Codex | Maps Claude-only tools to shell equivalents |
| **cli-continues** — `yigitkonur/cli-continues` | Prompt-handoff | TypeScript; MIT; 1,625★ | 16 agents | Strategy (a): context doc injected into the target |
| **agent-session-resume** — `hacktivist123/agent-session-resume` | Skill | Python; MIT; 246★ | Claude, Codex, Cursor, Antigravity, opencode, Copilot | Strategy (a) |
| **aichat-search** (in `pchalasani/claude-code-tools`) | Search TUI | Rust core (Tantivy); repo MIT, Python; 2,045★ | Claude, Codex | — |
| **sessionwiki** — `youdie006/sessionwiki` | Search + file→session provenance | Rust; MIT | Claude, Codex, Cline, opencode, Gemini CLI + 12 | Its README claims Google retired Gemini CLI for personal accounts on 2026-06-18 in favour of Antigravity CLI (UNVERIFIED) |
| **aise** — `ahundt/ai-session-search` | Search lib/CLI/MCP | Rust; Apache-2.0 | (does not list opencode) | — |
| **agent-sessions** — `jazzyalex/agent-sessions` | macOS session browser | Swift; MIT; 971★ | Claude, Codex, Gemini, Copilot, … | Has storage-location guides |
| **cv-search** (clustervision) | Search + port | Rust (lib.rs) | 23 harnesses | GitHub repo not found via API (UNVERIFIED) |
| **T3 Code itself** | Import (Claude/Codex/Pi) + own-DB FTS5 search + portable handoff | TS | 3 sources | §1 |

---

## 5. UNVERIFIED / open items

- ~~Codex CLI subcommand spellings~~: verified on main (§2.1). Which released version first shipped `fork` was not checked.
- opencode resume flag: `--session <id>` is partly verified (§2.1). The `-s` short form was not checked.
- Gemini CLI JSON field names beyond those inferred from the franken connector (`sessionId, projectHash, startTime, lastUpdated, messages[{id,timestamp,type:"user"|"gemini",content,thoughts,tokens,model,toolCalls}]`). Also whether Gemini CLI is retired for personal accounts.
- Amp local cache layout and whether a written cache file would ever be resumed. Threads are server-authoritative.
- FreeHand external session creation. Format facts come from source; behaviour is untested.
- agy 1.5.x native synthesis. Only 1.1.16 and 1.4.12 are validated by session-migrate.
- Claude compaction record shape on 2.1.346. No `compact_boundary` exists in the local sample; the shape comes from T3 code and session-migrate.
- Antigravity CLI license (no public source repo found).

---

## 6. Missing area filled during verification: where *this user's* sessions actually live

| Store | Facts (t3-host, 2026-12-14) | Source |
|---|---|---|
| T3 `statev2.sqlite` | 835 threads, about 52k turn items (`orchestration_v2_projection_turn_items`, typed `command_execution`, `dynamic_tool`, `reasoning`, `file_change`, `assistant_message`, `user_message`, `subagent`, …, payload in `payload_json`). This is the only store that ties sessions to projects, workflow runs, linked issues and PRs, and provider switches. | `~/.t3/userdata/statev2.sqlite` (read-only); file 04 §4 |
| Claude transcripts | 125 main sessions. **Every** record's `entrypoint` is `t3-code`, and 120 of 128 project dirs are T3 worktree paths | §2.2 notes |
| agy conversations | 573 `.db` / 576 summary rows, all under the **T3-managed** root `~/.t3/userdata/providers/antigravity/<hash>/antigravity-acp/`. `~/.gemini/antigravity-cli/` also exists but is the CLI default. A per-instance root means one root per configured agy instance (the work profile has two). | local `ls` / sqlite; file 04 §2.2 |
| pi | No local sessions dir | §2.2 notes |

Consequences, as facts rather than decisions:
- A cross-harness search that reads only harness-native stores would find this user's sessions, but would lose T3's thread/project/workflow metadata.
- A replacement that drops T3 needs either a one-off import of `statev2.sqlite` threads, or acceptance that this history is left behind. T3's V1→V2 migration (§1.1) is the only precedent in T3 for bulk DB-to-DB thread migration.
- Harness discovery has to take configurable per-instance roots, not just each harness's default path. T3 itself resolves agy's root per provider instance.

---

## Verification

Adversarial pass on 2026-12-14 against T3 `v0.1.16` source, the local harness stores (structure and keys only), the local clones in `/tmp/rp-clones/`, GitHub API and agentclientprotocol.com.

### Claims checked (26)

| # | Claim | Result |
|---|---|---|
| 1 | "T3 has five mechanisms" | **Corrected**: the table has seven rows |
| 2 | V1→V2 migration carries and drops the stated items (`thread-migration.md:1-12`) | Confirmed |
| 3 | Handoff token cap default 16,000, clamp 1,024–64,000, byte cap min(64,000, cap×4) | Confirmed (`handoffBudget.ts:15-20,109-111`) |
| 4 | Work reserve formula | **Refined**: it depends on whether usage is measured (§1.2) |
| 5 | Command output tail ≤2,000 chars; carried kinds | Confirmed (`HANDOFF_COMMAND_OUTPUT_CHARS = 2_000`; `command_execution`, `error`, `run_interrupt_result`, `file_change`, `proposed_plan`) |
| 6 | Inline format `<context>\n\nUser message:\n<text>`; U+2060 slash-command neutralising for agy | Confirmed (`ContextHandoffDelivery.ts:17-30`) |
| 7 | Only Codex implements `injectHistory` (`thread/inject_items`) | Confirmed: `injectHistory` appears only in `CodexAdapterV2.ts` (:9663) and the `ProviderAdapter` interface. Schema description confirmed (`schema.gen.ts:54456-54465`). |
| 8 | States `pending`/`injected`/`inline`, `ContextHandoffDeliveryUncertainError` | Confirmed (:101,140,168) |
| 9 | `AgentSessionSource = claudeAgent\|codex\|pi`; import identity fields | Confirmed (`agentSessions.ts:5-20`) |
| 10 | Import limits (30 days, 200 messages, 4 GiB, 32 MiB, 100k records, 100 per pass, 5,000 per source) | Confirmed (`AgentSessionScanner.ts:75-94`; `welcome-page.md:34-47`) |
| 11 | Claude needs a UUID id; Pi resumes by file path; resume cursor shapes | Confirmed (`AgentSessionImporter.ts:245-273`) |
| 12 | Pi dir resolution order | Confirmed (`provider-pi/src/server/usage.ts:175-187`) |
| 13 | FTS5 `trigram remove_diacritics 1`, contentless, scan fallback, exclusions | Confirmed. Added the indexed-roles detail and the local coverage figure (3 of 835). |
| 14 | `orchestration.searchThreads` RPC | Confirmed (`contracts/src/orchestrationV2.ts:4570`; `rpc.ts:2346`) |
| 15 | Claude SDK `^0.3.321`; `forkSession`, `resumeSessionAt`, `getSessionMessages`, `getSubagentMessages` | Confirmed (`apps/server/package.json:37`; `ClaudeAdapterV2.ts:59-64,1116,1391`) |
| 16 | Claude transcript append with `{flag:"a"}`; "undocumented session transcript" comment | Confirmed (`ClaudeAdapterV2.ts:17036`; `claudePreparedCompaction.ts:3-4`) |
| 17 | Cursor fork fails | Confirmed (`provider-cursor/src/server/adapter.ts:3908-3915`) |
| 18 | ACP "can only fork the current session head"; agy prefers resume; `session/list` | Confirmed (`provider-acp/src/server/adapter.ts:13929`; `AntigravityAdapterV2.ts:315`; `AcpSessionRuntime.ts:2835-2839`) |
| 19 | agy flags `--conversation`/`-r`/`--resume`, `-c`, `--effort none…max`, `conversations list\|clean\|compact`, `acp` | Confirmed (`agy --help`, 1.5.28) |
| 20 | agy 573 conversations, 576 summary rows, the summary columns, the per-conversation DB tables, IDLE/RUNNING statuses | Confirmed (574 IDLE, 2 RUNNING) |
| 21 | Claude record types, no local `compact_boundary` | Confirmed. **Added** subagent `result` type. Main file count is 125. Subagent files now number 134 (drift). |
| 22 | pi `/import`, SDK `importFromJsonl`, session-format v3 entry types, path encoding, MIT | Confirmed (installed `@earendil-works/pi-coding-agent@1.10.0` docs; `package.json` license) |
| 23 | Codex `RolloutLine` (`history/src/lib.rs:701-707`) and the `RolloutItem` variant list | Confirmed against `openai/codex` main via `gh api` (enum at :453). Codex is Apache-2.0. |
| 24 | session-migrate: 18 formats, 324 routes, Claude "sufficient", agy 1.1.16/1.4.12, Cursor `2026.03.20-44cb435`, Copilot 1.0.70, never writes `opencode.db` | Confirmed in the local clone (`README.md:129`; `docs/format-compatibility.md:65,98,321`; `docs/antigravity-format.md:8-21`; `docs/cursor-format.md:14`; `docs/additional-target-formats.md:12,114`) |
| 25 | Licenses and stars (Claude Code none; Copilot NOASSERTION; Gemini Apache; FreeHand, opencode and pi MIT; cass 1,352★ / NOASSERTION; casr 131★; session-migrate 208★; cli-continues 1,625★; claude-code-tools 2,045★) | Confirmed via the GitHub API (cass is now 1,353). `sst/opencode` resolves to `anomalyco/opencode`. |
| 26 | ACP stabilisation dates and fork status | **Corrected/extended**: added `session/close` (2026-04-23) and v2 Preview (2026-11-20). The "v2 baseline" claim is now marked UNVERIFIED. |

### Corrections made
Rows 1, 4, 21 and 26, plus: Codex resume/fork verified (UNVERIFIED removed); opencode `--session` partly verified; casr coverage corrected (Gemini and Amp write paths exist, and Amp's is prompt-handoff style); the cross-machine move does not need T3 Connect (pairing-code links) and goes through `t3_thread_import`; session-migrate's agy writer targets the default root, not T3's managed root. New §6 added.

### Residual doubts
- FreeHand, Gemini CLI, Copilot, Cursor and Amp facts were not re-verified beyond the license/repo checks (not installed locally).
- Line numbers inside very large generated files (`CodexAdapterV2.ts`, `schema.gen.ts`, `provider-acp/adapter.ts`) were spot-checked, not all re-checked.
- The ACP v2 baseline-method set and the opencode TS CLI flags need a direct read of the v2 spec and the opencode CLI source.
- The sessionwiki claim that Gemini CLI was retired for personal accounts (2026-06-18) remains UNVERIFIED.
