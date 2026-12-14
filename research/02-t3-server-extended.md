# 02 — T3 Code extended features (beyond the core agent loop)

Facts only, for planning a Rust-only reimplementation. Source: T3 Code `v0.1.16` cloned at `/tmp/t3code-research/repo` (all paths below are relative to that root unless they start with `/`). Gathered 2026-12-14. LOC counts are non-test `.ts` lines (`find <dir> -name '*.ts' ! -name '*.test.ts' | xargs cat | wc -l`), so they include comments and are approximate. Server-wide LOC per directory is in the [appendix](#appendix-a-server-loc-by-directory).

Prior research reused, not repeated:
- GUI feature inventory (162 features, which client each runs in, and whether it is Electron-only): `git show origin/research/gui-feature-inventory:research/04-gui-feature-inventory.md`, sections 10–14. The **Electron-only** and **client-only** labels below agree with it.
- Client runtime / vendoring / OpenTUI: branches `research/client-runtime-on-bun`, `research/vendor-t3-client-packages`, `research/opentui-capabilities` (not about this area).

Conventions: **Server** means the feature runs in the environment server (`apps/server`). **Client** means web/desktop/mobile UI only. **Electron** means it needs the desktop shell (`apps/desktop`). **UNVERIFIED** means I could not confirm it from source or a primary URL.

## 0. Cross-cutting facts that every feature below relies on

| Fact | Evidence |
| --- | --- |
| The server is TypeScript on **Effect 4.2.0**, plus a 4,085-line local patch to `effect`'s MCP server code (events extension, protocol `2026-07-28`, webhooks). | `pnpm-workspace.yaml:79` (`effect: 4.2.0`), `pnpm-workspace.yaml:308`, `patches/effect@4.2.0.patch` (diffs `ai/McpSchema`, `ai/McpServer`, `ai/internal/mcpEvents`, `ai/internal/mcpWebhooks`, `ai/internal/mcpProtocol/v2026_07_28`) |
| All state is in one SQLite DB, `<t3-home>/userdata/statev2.sqlite`. There are 135 numbered migrations plus an `OrchestrationV2/` set. | `apps/server/src/config.ts:153-157`; `apps/server/src/persistence/Migrations/` |
| Derived paths: `settings.json`, `keybindings.json`, `themes/`, `secrets/`, `attachments/`, `browser-artifacts/`, `logs/server.trace.ndjson`, `anonymous-id`, `environment-id` (all under `userdata/`). `workflows/` and `worktrees/` sit directly under `<t3-home>`. | `apps/server/src/config.ts:158-184` |
| Client↔server RPC is the Effect RPC protocol over WebSocket: **251** `WS_METHODS` (corrected from 252 by recount) plus 23 `ORCHESTRATION_V2_WS_METHODS` = 274 `WsRpcGroup` members. There are also HTTP routes (Effect `HttpRouter`/`HttpApi`). | `packages/contracts/src/rpc.ts:519-790`, `packages/contracts/src/orchestrationV2.ts:4566`; inventory doc header |
| Settings live in `settings.json` (`packages/contracts/src/settings.ts`, 2,572 lines). The schema has 285 `optionalKey`/`optional` *occurrences* across every struct in the file (client, nested and driver structs too), not 285 settings. `ServerSettings` has **99** top-level keys and `t3 policy settings` lists 117 manageable dot-paths; see `03-t3-settings-surface.md`.. Managed policy can lock any of them (see §17). | `packages/contracts/src/settings.ts` |
| The `t3` CLI drives workflows through the server's **own MCP tool** (`t3_workflow`) over a local MCP session. The CLI and the MCP tool surface are therefore one API. | `apps/server/src/cli/workflow.ts:69,96,418` (`tools.call("t3_workflow", …)`) |

---

## 1. Workflows engine (Labs)

**Purpose.** Durable TypeScript scripts. They chain code steps, agent threads, human questions, signals, sleeps, child workflows and triggers into runs that survive restarts (`docs/user/workflows.md:3`). Off by default: Settings → Labs → Workflows, or `"workflowsEnabled": true` (`docs/user/workflows.md:9`). Runs only advance while the server that started them is online (`docs/user/workflows.md:90`).

**Where it runs.** Server only. Clients get an inbox and run monitor (web, desktop and mobile `WorkflowsScreen`) plus a definition editor. Saving or deleting from the app needs the `terminal:operate` scope (`docs/user/workflows.md:16`).

### 1.1 Durable execution model

| Aspect | Fact | Evidence |
| --- | --- | --- |
| Engine | Effect's `effect/workflow` (`Workflow`, `Activity`, `DurableDeferred`, `DurableClock`) runs on `effect/cluster`'s `ClusterWorkflowEngine` with `SingleRunner.layer({ runnerStorage: "sql" })`. With no definitions it falls back to `WorkflowEngine.layerMemory`. | `apps/server/src/workflows/workflow.ts:15`, `WorkflowEngine.ts:4-12,1696-1702` |
| Replay semantics | The body is **re-executed from the top** after every wait or restart. Completed named primitives return their journaled values. Side effects, clock reads, randomness and store reads must sit inside `step`/`agent`. | `skills/t3-workflows/SKILL.md:363` |
| Journal keys | Every named primitive (`step`, `agent`, `ask`, `wait`, `sleep`, `invoke`, `pullRequests.wait`) needs a unique name per run. Reserved names: `onEnd`, `x/start` for invoke, `title/N`, `tags/N`, `subject/N`, and the `@pool:` prefix. | `SKILL.md:364`, `SKILL.md:227` |
| Serialization | Every journaled value is JSON, encoded through an Effect `Schema` codec. A value that fails to encode fails the step. | `SKILL.md:367`; `workflow.ts:195-238` (`journaled`) |
| Engine storage | The cluster engine creates its own journal tables on first start (names not listed in T3's migrations: **UNVERIFIED**). T3 adds its own view and coordination tables (below). Ended runs' engine journals are pruned (`engine_pruned_at`). | `persistence/Migrations/110_Workflows.ts:3-4,30`; `WorkflowEngine.ts:923-953` |
| Sweep loop | Every **15 s**: timeouts, `resumeAfter` auto-resumes, cancel recovery, schedule triggers, pruning of skipped runs. So timeouts can fire up to 15 s late. | `WorkflowEngine.ts:88` (`SWEEP_EVERY = 15s`), `:956-1023`; `SKILL.md:94,150` |
| Retries | A code `step` runs once by default. `retry: { times, schedule }` is opt-in. A failed step **pauses** the run. Paused runs auto-resume after `resumeAfter` (default `["5 minutes","20 minutes","80 minutes"]`) unless their agent gave up. Manual `resume` re-runs only the failed step. | `SKILL.md:94,149,390`; `docs/user/workflows.md:88` |
| Run states | `running`, `waiting` (agent, signal, question, PR wait, sleep, or queue), `paused`, `completed`, `stopped`, `skipped`, `cancelled`. `retired: true` means the run's version was removed. | `SKILL.md:389-391` |
| `onEnd` | Cleanup hook that runs once on complete, stop, skip or cancel (not on pause). On normal end it retries 3×. On cancel it retries up to 5× at 5 m / 20 m / 80 m / 5 h. Cancelled runs' `onEnd` runs outside the engine. | `SKILL.md:101-126`; `WorkflowEngine.ts:877-912` |

### 1.2 DSL surface (globals `T3`, `Effect`, `Schema`, `Option`, `Duration`, `Schedule`)

Exported from `apps/server/src/workflows/api.ts:4-27`.

| Primitive | Where callable | Behaviour | Evidence |
| --- | --- | --- | --- |
| `workflow(name, {version, payload, returns?, resumeAfter?, triggers?, asks?, concurrency?, onEnd?}, body)` | top level | Registers `(name, version)`. Options are strictly checked because files are not type-checked. | `workflow.ts:1004-1062`; `options.ts:45-55` |
| `step(name,{returns,retry?},effect)` / `step.try` | body | Journaled code step. `.try` returns `{outcome:"done"\|"failed"}` instead of pausing. | `workflow.ts:277`; `SKILL.md:134-135` |
| `agent(name,{brief, project?\|thread?, returns?, model?, workspace?, runtimeMode?, interactionMode?, title?, environment?, issue?, timeout?, quiet?})` / `agent.try` | body | Runs a real (sidebar-hidden) thread. With `returns` it waits for `t3_submit_output` and allows ≤2 correction prompts. A dead turn auto-retries once. Can run on a **linked environment**. | `workflowAgent.ts` (670 LOC); `SKILL.md:155-188` |
| `ask(name,{title, choices, kind?, data?, links?, timeout?})` | body | Puts a question in the human "Needs you" queue. Returns `Option<{choice, reason?}>` with `answeredAt`/`answeredBy`. Choices can be objects with `requireReason`. | `workflowAgent.ts` (exports `ask`); `docs/user/workflows.md:67-68` |
| `wait(name,{returns, timeout?, channel?})` | body | Durable wait, woken by `signal` addressed `{runId, wait}` or `{workflow, channel}`. | `workflow.ts:682`; `SKILL.md:139` |
| `sleep(name, duration)` | body | Durable timer. | `workflow.ts:376` |
| `invoke(name, def, payload, {key?})` | body | Child run. Waits for it (including while it is paused). Cancelling the parent cancels the child. | `workflow.ts:923-988`; `SKILL.md:214` |
| `within(pool,{limit},body)` | body | Named server-wide semaphore. FIFO queue shown as `waiting`/`queue <pool>`. A resumed run re-acquires all its places atomically. `limit:1` is a lock. | `workflow.ts:700-779`; `SKILL.md:221-254` |
| `concurrency: N` | option | Whole-run cap via a pool named after the workflow, shared across versions. | `SKILL.md:229`; `workflow.ts:1020` |
| `title`, `tags`, `subject` | body | Run metadata for lists and filters. `subject` links an Issue, PR, thread or URL. | `workflow.ts:793-865` |
| `stop(reason)`, `skip(reason)` | body | Deliberate end. Skipped runs are hidden from lists, and up to 500 are kept per workflow (`workflowSkippedRunsKept`). | `workflow.ts:781-791`; `docs/user/workflows.md:89` |
| `store.entry/entries/transaction`, `entry.update` | inside `step`/`onEnd` | Durable server-wide KV shared by all workflows. Atomic read-modify-write. | `stepServices.ts` (556 LOC); `SKILL.md:256-289` |
| `signal(addr, value, {id?, ttl?})` | inside `step`/`onEnd` | Wakes one wait, or **buffers** it for up to the TTL (default 7 days). Deduplicates by signal id. | `SKILL.md:266`; `110_Workflows.ts` `workflow_mail`, `workflow_signals` |
| `signalAll({channel, workflow?}, value)` | inside `step`/`onEnd` | Wakes all current waiters. No buffering. | `SKILL.md:267` |
| `start(def,payload,{key,subject?})` | inside `step`/`onEnd` | Fire-and-forget start. The key deduplicates across versions. | `SKILL.md:215` |
| `runs({...})`, `cancel(runId, reason)` | inside `step`/`onEnd` | Query and cancel other runs. | `SKILL.md:216-217` |
| `issues.list/read/comment/setState/create`, `pullRequests.list/read/comment/act` | inside `step`/`onEnd` | Use the project's issue tracker / git host credentials (GitHub, GitLab, Linear, Jira, etc.). | `forgeApi.ts` (109), `WorkflowForge.ts` (623); `SKILL.md:291-343` |
| `pullRequests.wait(name, pr, {until:"checks"\|"merged"\|"closed", timeout?})` | body | Polls about once a minute. | `SKILL.md:306,329` |

### 1.3 Triggers

| Trigger | Payload | Semantics | Evidence |
| --- | --- | --- | --- |
| `every(interval)` | `Tick {scheduledAt}` | Minimum 1 minute. The first run comes one interval after load. Downtime collapses into one run. | `triggers.ts:109-121`; `SKILL.md:351` |
| `daily("HH:MM",{weekdays?})` | `Tick` | Server local time. Skipped if missed by more than 10 minutes. | `triggers.ts:146-173` |
| `webhook(name,{key?})` | `WebhookRequest {method, headers, query, body}` | Secret path from `t3 workflow hooks` (`/api/hooks/wf-<workflow>.<hook>/<token>` pattern seen in tests). Dedupes by `X-GitHub-Delivery`, `Idempotency-Key`, `webhook-id`, Gitea, GitLab and Linear headers, or by `key()`. Body cap 1 MiB. 60 runs/min (otherwise `429`). Blocked by policy `webhookTasks:false`. **Signature verification is the workflow's job** (inside a step). | `triggers.ts:175-186`; `docs/user/workflows.md:80`; `SKILL.md:353,357`; `110_Workflows.ts` `workflow_hooks` |
| `issues.opened({project, labels?, query?})` | `Issue` | Polls the tracker about once a minute. Only issues opened after first load count. Labels are all-of. | `triggers.ts:220-233`; `122_WorkflowOpenedRunReceipts.ts` |
| `pullRequests.opened({project, query?})` | `PullRequest` | Same, for PRs. | `triggers.ts:235-245` |
| Manual | any | `t3 workflow start <name> --input --key`, the `t3_workflow` MCP tool `start`, or `start`/`invoke` from another run. | `docs/user/workflows.md:46` |

"GitHub events" means either a webhook trigger (GitHub delivery headers are deduplicated) or polling via `issues.opened`/`pullRequests.opened`. Nothing subscribes to GitHub App events.

### 1.4 Versioning and loading from `~/.t3/workflows`

| Fact | Evidence |
| --- | --- |
| Folder: `<t3-home>/workflows` or `T3CODE_WORKFLOWS` (a folder or a single file). Watched recursively with a 300 ms settle and a 15 s retry for held changes. | `WorkflowRuntime.ts:43-52`; `config.ts:170` |
| Filenames match `^[A-Za-z0-9_][\w.-]*\.(ts\|mts\|js\|mjs)$`. Dotfiles and subfolders are not definitions, but imported helpers in subfolders are tracked for reload. | `WorkflowRuntime.ts:53`; `docs/user/workflows.md:40` |
| Loading uses **Node's own module loader and type stripping**: `NodeModule.registerHooks` for resolve/load tracking, then a dynamic `import()` of the file. Globals are injected with `Object.assign(globalThis, …)` from `api.ts`. Only erasable TypeScript is allowed. Files must not import `effect` (that would load a second runtime copy). | `WorkflowRuntime.ts:119-189`; `api.ts:1-3`; `SKILL.md:16-18` |
| A bad edit keeps the last good version running and logs `A workflow definitions file was not loaded`. A change that duplicates a `(name, version)` or removes a version that still has unfinished runs is rejected. | `SKILL.md:372` |
| A run keeps the version it started with. Triggers, CLI and webhooks use the highest version. `start`/`invoke` use the definition object passed. Keys deduplicate across versions (`UNIQUE (workflow, idempotency_key)`). | `workflow.ts:1000-1003`; `SKILL.md:365`; `110_Workflows.ts:36` |

### 1.5 "Needs you" queue

- **What it is:** open `ask` waits (`workflow_waits.request_json IS NOT NULL AND signalled_at IS NULL`). Kinds come from `asks:{kind:"Label"}`. Answering is a `signal` with `{choice, reason?}`, and `withdraw` makes `ask` return `None` (`WorkflowStore.ts:635`; `docs/user/workflows.md:61-62,67`).
- **Surfaces:** web `components/workflows/WorkflowInbox.tsx` and `workflowInbox.logic.ts`, mobile `features/workflows/*`, CLI `t3 workflow questions [--kind]`, and MCP `t3_workflow action=questions`.
- **RPCs:** `workflows.counts` (badge), `workflows.answer`.
- **Not the same queue:** T3's own docs (AGENTS.md of this repo) use "Needs You" for Protected-Path approvals. In T3 itself the term only means workflow `ask`s.

### 1.6 Persistence (T3-owned tables)

`workflow_runs`, `workflow_steps`, `workflow_waits`, `workflow_mail` (buffered signals), `workflow_marks`, `workflow_signals` (dedupe), `workflow_triggers` (next due), `workflow_hooks` (hook tokens), `workflow_store` (KV), `workflow_run_references` (issues/PRs a run touched), `workflow_pool_places`, `workflow_run_result_previews`, `workflow_opened_run_receipts`. Sources: `persistence/Migrations/110_Workflows.ts:9-148`, `118_WorkflowPools.ts`, `122_…`, `131_…`. Plus the engine's own journal tables.

### 1.7 RPCs / CLI / MCP

- **WS:** `workflows.subscribe`, `workflows.counts`, `workflows.get`, `workflows.about`, `workflows.answer`, `workflows.resume`, `workflows.cancel`, `workflows.getDefinition`, `workflows.saveDefinition`, `workflows.deleteDefinition` (`packages/contracts/src/rpc.ts`, WS_METHODS lines ~684-693).
- **CLI:** `t3 workflow start|list|show|resume|cancel|questions|signal|withdraw|hooks|store list|set|delete` (`docs/user/workflows.md:45-58`; `apps/server/src/cli/workflow.ts`, 520 LOC).
- **MCP:** `t3_workflow` with actions `start/list/read/questions/hooks/store/store_set/store_delete/signal/withdraw/resume/cancel` (`mcp/toolkits/workflow/tools.ts:18-40`). Outside agents need **Full access** (`docs/user/outside-agents.md:32`).
- **Do not confuse with:** `orchestration.getWorkflowScript`/`orchestration.stopWorkflow` and MCP `t3_workflow_stop`. Those are about **Claude Code's native "workflow" subagents** inside a thread (`mcp/toolkits/orchestrator/tools.ts:136`: "Stop a running Claude workflow in a thread"), not T3 workflows.

**LOC.** `apps/server/src/workflows/` is about 9,514 (largest files: `WorkflowStore.ts` 1,997, `WorkflowEngine.ts` 1,708, `workflow.ts` 1,237, `WorkflowRuntime.ts` 1,102). Tests are about 6,123. Plus `effect/workflow` and `effect/cluster` from the library. Bundled skill `skills/t3-workflows/SKILL.md` is 392 lines.

**External deps.** Effect cluster/workflow, Node module hooks and type stripping, SQLite, and issue-tracker/source-control packages (`packages/source-control-*`, `issue-tracker-jira`, `issue-tracker-linear`).

**Rust hard parts.**
1. **Authoring language.** Workflow files are TypeScript executed in-process and rely on Effect generator semantics (`yield*`). A Rust server must either embed a JS/TS runtime (deno_core, QuickJS or boa, with an Effect-compatible shim, which is large), define a new DSL (Rust, WASM, Lua or Starlark), or drop compatibility with existing `~/.t3/workflows/*.ts`.
2. **Deterministic replay** with named-step journaling, durable timers, deferreds, child workflows, pool re-acquisition on resume, and signal buffering/dedupe. Embeddable Rust options as of Dec 2026: [microsoft/duroxide](https://github.com/microsoft/duroxide) (SQLite provider, durable timers, KV, *preview* status), [durare](https://docs.rs/durare/latest/durare/) (DBOS-style, SQLite), [smol-workflow-engine](https://docs.rs/smol-workflow-engine/latest/smol_workflow_engine/) (QuickJS + SQLite). [Obelisk](https://www.everydev.ai/tools/obelisk) is a standalone server (WASM components, AGPL per a mirror: UNVERIFIED). None replicate T3's DSL.
3. The `agent` step is a cross-cutting dependency on the whole orchestration layer: threads, `t3_submit_output` schema validation, the `quiet` idle detection, and linked environments.

---

## 2. Scheduled tasks (single-prompt automation)

**Purpose.** Run one prompt on a schedule or a webhook, either in a new thread each time or continuing one thread (`docs/user/workflows.md:5`; inventory §12).

| Aspect | Fact | Evidence |
| --- | --- | --- |
| Schedule types | `interval` (min 60 000 ms), `fixed_time` (`timeOfDay` + optional weekdays, server IANA zone), `once` (`runAt` ISO with offset), `webhook`. | `packages/contracts/src/scheduledTask.ts:25-75,171-228` |
| Thread modes | `new_thread`, `continue`, `fresh_session` (same thread, new provider session). | `scheduledTask.ts:240-252` |
| Gate script | Optional shell command. The run starts only if it exits 0. | `scheduledTask.ts:275-276`; migration `135_ScheduledTaskGateScript.ts` |
| Task fields | Title, prompt, project, workspaceStrategy, modelSelection, runtimeMode, interactionMode, createdBy, next/last run, status, runCount, `blockedByPolicy`. | `scheduledTask.ts:254-280` |
| Persistence | `scheduled_tasks`, `scheduled_task_webhook_deliveries`, `scheduled_task_webhook_relay_deliveries`, `scheduled_task_webhook_replay_keys`, `scheduled_task_webhook_pending`. | `Migrations/OrchestrationV2/ScheduledTasks.ts:8`, `057`, `058`, `067` |
| WS RPCs | `scheduledTasks.subscribe/upsert/setEnabled/delete/runNow/rotateWebhookToken/listWebhookDeliveries/getWebhookDelivery`. | `rpc.ts` WS_METHODS |
| MCP | `schedule_task`, `list_scheduled_tasks`, `delete_scheduled_task`, `run_scheduled_task_now`. | `mcp/toolkits/orchestrator/tools.ts:178-215`, `thread/tools.ts:243` |
| LOC | `scheduledTasks/` about 3,880 (`ScheduledTaskService.ts` 3,020). `scheduling/` (shared due-time scheduler) about 92. | — |

## 3. Webhooks (scheduled-task webhooks, workflow hooks, relay forwarding)

| Aspect | Fact | Evidence |
| --- | --- | --- |
| Route | `POST /api/hooks/<taskId>/<token>` (a URL-path token). Workflow hooks use the same prefix. | `scheduledTasks/ScheduledTaskService.ts:430-445`; `webhookRoute.ts` |
| Public URL | `webhook.url` is non-null **only when a T3 Connect relay hook base exists** (`origin?.relayHookBaseUrl`). Otherwise only `path` is shown, and the user must expose the server themselves. `schedule_task` returns `webhookUrl` only "with T3 Connect and run permission". | `ScheduledTaskService.ts:434-444`; `mcp/toolkits/orchestrator/tools.ts:180` |
| Body cap | 1 MiB, enforced by both the server and the relay. | `webhookRoute.ts:20-21` |
| Signature | Optional HMAC-SHA256 over the raw body: header name, `hex\|base64` encoding, prefix (for example `sha256=`). Secret stored server-side or supplied via a `request_secret` ref. | `scheduledTask.ts:76-90,181-200`; `webhookVerification.ts` (51) |
| Filters | Up to 16 per task: `equals/notEquals/startsWith/exists` on `headers.*`/`body.*` paths, with `[]` array wildcards. | `scheduledTask.ts:132-170`; `webhookFilter.ts` |
| Templating | Prompt may use `{{body.path}}`, `{{headers.x}}`, `{{query.x}}`, `{{body}}`, `{{request}}`. | `scheduledTask.ts:198-200`; `webhookTemplate.ts` (217) |
| Dedupe / coalesce | `replayKey`/`coalesceKey` templates. Coalesce window 10–3600 s (default 120). | `scheduledTask.ts:94-130`; `webhookDedupe.ts` |
| Offline hold | The T3 Connect relay can hold requests up to **24 h** in a per-link Durable Object (`HookInboxObject`). `maxDeliveryAgeMinutes` (≤1440) skips stale ones. On reconnect, `HeldHooksWaker` asks the relay to redeliver. Relay headers are trusted only with a mint-key-signed proof (max age 25 h). | `docs/internals/06_t3-connect.md:7-12`; `scheduledTask.ts:91-100`; `relay/HeldHooksWaker.ts`; `scheduledTasks/RelayDeliveryProof.ts:1,19-20` |
| Policy | `limits.webhookTasks: false` disables scheduled-task **and** workflow webhooks. | `docs/user/managed-policy.md:112` |
| Rust hard parts | Mostly straightforward HTTP plus HMAC. The stable public URL and offline holding depend on T3 Connect. Without Connect, a Rust server must document "bring your own ingress" (Tailscale Funnel, reverse proxy, etc.) and needs no hold queue unless one is built. | — |

---

## 4. Triage ("Triage an issue")

| Aspect | Fact | Evidence |
| --- | --- | --- |
| Purpose | Opens a no-project thread with a T3 **bug-triage playbook** so the user's own agent can read local logs and state, clone T3's source at the installed tag, check known issues and draft a GitHub issue. It asks before acting. | `docs/user/triage.md:3-7` |
| Where | Server (`server.prepareTriage` RPC) plus CLI `t3 triage [--agent claude\|codex\|antigravity] [--model]` for when the app won't start. | `docs/user/triage.md:11-20`; `rpc.ts` `server.prepareTriage` |
| Implementation | `TriageService.ts` (217) writes session files and clones T3 source at the release tag, or `main` if the build has no tag. Git runs with no TTY and an empty `GIT_ASKPASS`. `triagePrompt.ts` (325) holds `TRIAGE_PLAYBOOK`, kept byte-identical to `.github/triage/PLAYBOOK.md`. `triageSession.ts` includes the relay client log path. | `apps/server/src/triage/*.ts`; `triage/triageSession.ts:83` |
| LOC | about 643 server, plus `cli/triage.ts` 312. | — |
| Rust note | Specific to T3's own repo and issue tracker. A pivot would point the playbook at its own repo. Trivial to port. | — |

## 5. Secrets

| Aspect | Fact | Evidence |
| --- | --- | --- |
| Local secret store | One file per secret: `<userdata>/secrets/<name>.bin`. Directory mode `0700`, files `0600`, atomic temp-file write. Names may not contain path separators. Holds MCP OAuth tokens, webhook secrets, the MCP OAuth signing key, agent-saved MCP keys and secret-request answers. | `auth/ServerSecretStore.ts:171-189,273`; `config.ts:184` |
| Secret references | Settings credential fields (provider env vars, source-control tokens, usage keys, device host tokens, text-generator keys, voice keys) take either a literal **Value** or a provider reference such as `op://vault/item/field`. They are resolved on demand, and a check button verifies them (`server.checkSecretSource`). | `docs/user/secrets.md:14-20`; `apps/server/src/secrets/SecretResolver.ts`, `SecretCheck.ts` |
| Provider plug-in model | `packages/secret-provider-core` (driver interface + resolver, 251), `secret-provider-definitions` (registry), `secret-provider-onepassword` (161). **Only 1Password exists.** | `packages/secret-provider-*/src` |
| 1Password driver | Shells out to the `op` CLI: `op read --account=<acct> --no-newline <ref>` (and `inject`). Reads time out after 45 s. | `packages/secret-provider-onepassword/src/server/driver.ts:13,35`; `docs/user/secrets-1password-connect.md:27` |
| 1Password Connect | Environment `OP_CONNECT_HOST` + `OP_CONNECT_TOKEN` on the server. `op` then talks to the self-hosted Connect REST API (only `op read`; no `op vault list`). Do not also set `OP_SERVICE_ACCOUNT_TOKEN`. | `docs/user/secrets-1password-connect.md:7-27` |
| 1Password service account | Environment `OP_SERVICE_ACCOUNT_TOKEN` on the server. Read access to chosen vaults only. Do not set the Connect variables. | `docs/user/secrets-1password-service-account.md:7-25` |
| Agent-scope caveat | Agents inherit the server environment, so they can read any vault that token can reach. | both 1Password docs, "Agent scope" |
| `request_secret` (agent→user) | The agent opens a private card. The user types a value or picks a 1P ref. The answer goes to the secret store behind a one-use `secret-ref:<32 hex>` (TTL 24 h). Alternatively `delivery:"file"` writes an owner-only file for the agent's shell, readable about 24 h. Orchestration records only request status, never the value. | `secrets/SecretRequests.ts:1-4,34-39`; `docs/user/secrets.md:22-27`; `mcp/toolkits/orchestrator/tools.ts:217-230` |
| RPCs | `secrets.answerRequest`, `server.checkSecretSource`, settings `secretProviders`. Orchestration commands `secret_request`, `secret_request.record`. | `rpc.ts`; `orchestrationV2.ts:2026,4483` |
| LOC | `secrets/` about 565, `ServerSecretStore.ts` 377, `settingsSecrets.ts`, `mcpServerSecrets.ts`, packages about 418. | — |
| Rust hard parts | 1Password has **no official Rust SDK** (official SDKs: JS, Go, Python). Options: shell out to `op` (T3's approach, which covers all three auth modes), call the Connect REST API directly (Connect tokens only), or use community crates (`corteq-onepassword`, `opcore` with service accounts). Sources: [1Password build-integrations](https://www.1password.dev/get-started/build-integrations), [corteq-onepassword](https://docs.rs/corteq-onepassword/latest/corteq_onepassword/), [sunfmin/opcore](https://github.com/sunfmin/opcore). The secret card is client UI, so the TUI needs a masked-input card. | — |

## 6. Usage tracking and usage-limit sources

| Aspect | Fact | Evidence |
| --- | --- | --- |
| Purpose | Token/cost/cache dashboards (24 h/7 d/30 d/90 d) across Codex, Claude Code, Grok Build, OpenCode, Antigravity, Pi and Muse, plus pooled subscription quotas. Estimates use API-equivalent prices. | `docs/user/usage.md:3-16` |
| Where | Server scans **each agent's local history files** and aggregates. Clients render. `/usage-limits` composer command. Mobile widget. | `docs/user/usage.md`; inventory §13 |
| History sources | Agent data dirs, honouring `CODEX_HOME`, `CLAUDE_CONFIG_DIR`, `GROK_HOME`, `PI_CODING_AGENT_DIR`/`PI_CODING_AGENT_SESSION_DIR`, `OPENCODE_DATA_DIR`, `ANTIGRAVITY_DATA_DIR`, `XDG_DATA_HOME` (Muse). Per-agent opt-in ("Usage access"). | `docs/user/usage.md:12,15` |
| Persistence | JSON scan cache `usage-scan-cache-v18.json` (earlier versions cleaned up), `usage-model-rates.json` (stateDir), `usage-host-id` (baseDir). Retention defaults to 92 days (`usageHistoryRetentionDays`). | `usage/usageScanCache.ts:21-29`; `usage/UsageService.ts:462,478`; `docs/user/usage.md:13` |
| Pricing | LiteLLM `model_prices_and_context_window.json` from GitHub, plus user overrides (`usagePriceOverrides`, `usageModelAliases`, `usageModelFilter`). | `usage/UsageService.ts:86-88`; `docs/user/usage.md:18-30` |
| Limit sources, built in | Claude: SDK control `get_usage` (`rate_limits`) and `https://api.anthropic.com/api/oauth/usage` for reset credits. Codex: app-server rate-limit snapshots. Antigravity: `agy usage` (≥1.5.22). Grok Build: `CURSOR_AUTH_TOKEN`/`CURSOR_API_KEY`. OpenCode Go: `OPENCODE_API_KEY`. Muse: in-session only. | `provider/claudeUsageLimits.ts:96-130`, `provider/claudeResetCredits.ts:15,216`, `provider/codexUsageLimits.ts:118-126`; `docs/user/usage.md:38-43` |
| Limit sources, external | `kind: "cliproxy" \| "http"` (`providerUsageLimits.ts:111`). **CLIProxyAPI hub**: URL plus a management key (credential field name only), pools Codex/Claude/Grok accounts and redeems Codex resets (`usage/cliproxyApi.ts`, 650). CLIProxyAPI's management API sits under `/v0/management` and `/v8/management` with a Bearer management key ([management-api-v8.md](https://github.com/router-for-me/CLIProxyAPI/blob/main/docs/management-api-v8.md), [help.router-for.me](https://help.router-for.me/management/api)). **HTTP quota source**: GET returning `{version:1, accounts:[{id,label,providerInstanceId,windows:[{id,kind,label,usedPercent,resetsAt}]}]}`, with `kind ∈ session\|weekly\|monthly\|other`. | `docs/user/usage.md:46-76`; `packages/contracts/src/providerUsageLimits.ts:15,111` |
| RPCs | `server.getUsageSummary`, `server.refreshUsageRates`, `provider.consumeResetCredit`, `server.getProviderRuntimeModeLimits`, settings `usageLimitSources`. | `rpc.ts` |
| LOC | `usage/` about 5,924 (`UsageService.ts` 2,414). Per-provider limit probes in `provider/*UsageLimits*.ts` about 1,431. | — |
| Rust hard parts | Parsing seven vendors' transcript formats (JSONL/SQLite, changing often). Claude limits come through the TS `claude-agent-sdk` control channel. Reset-credit redemption calls undocumented vendor endpoints (UNVERIFIED that these are public APIs). Directly relevant to the pivot's "unified session search across harnesses", which needs the same per-harness readers. | — |

## 7. Text generation

| Aspect | Fact | Evidence |
| --- | --- | --- |
| Purpose | Background LLM tasks: thread titles, branch names, commit messages, PR title/body, voice transcript cleanup. | `docs/user/text-generation.md:3` |
| Default | A coding agent session per request (Codex/Claude/Antigravity/OpenCode2 drivers). | `textGeneration/{Codex,Claude,Antigravity}TextGeneration.ts`, `OpenCode2TextGeneration.fixture.ts` |
| Dedicated generators | `TextGeneratorKind = "openaiCompatible" \| "anthropic"` (OpenAI, OpenRouter, Ollama and LM Studio are all openaiCompatible). Stored per environment in `textGenerators`. Keys support secret refs. | `packages/contracts/src/settings.ts:1014-1043,1707`; `docs/user/text-generation.md:9-15` |
| Limits | Review guides need a coding agent. A policy that restricts providers also disables text generators. | `docs/user/text-generation.md:19-20` |
| RPCs | `server.listTextGeneratorModels`, settings. | `rpc.ts` |
| LOC | about 2,573. | — |
| Rust | Easy: plain HTTP chat-completions clients. Agent-backed generation reuses the harness layer. | — |

---

## 8. MCP

### 8a. The MCP server T3 exposes to agents (and to outside clients)

**Transport and identity.** One Streamable-HTTP MCP endpoint at `/mcp` on the environment server, built on Effect's `McpServer` (`mcp/McpHttpServer.ts`, 1,956 LOC). The server name is reserved as `t3-code`. Codex also gets `t3-code-direct` for tools kept out of Codex "Code Mode" (`packages/contracts/src/agentTools.ts:29-32`; `orchestration-v2/Adapters/CodexAdapterV2.ts:1846-1847`). ACP agents that only support stdio MCP reach it through `AcpMcpStdioBridge.ts` (456), a verbatim JSON-RPC relay run as `t3 … acpMcpBridge` (`cli/acpMcpBridge.ts`).

**Tool exposure modes.** Clients that defer tools (Claude Code ToolSearch, Antigravity, Pi) list only `orchestrator_capabilities`, `delegate_task`, `task_status`, `tool_search` (plus `tool_call` for proxy mode) and discover the rest by search. Search results are capped at 10 and proxy schemas at 8 KB because Antigravity truncates around 10 KB (`mcp/McpToolExposure.ts:5-22`). `send_to_user` and `request_secret` carry `anthropic/alwaysLoad` meta (`toolkits/message/tools.ts:36`, `toolkits/orchestrator/tools.ts:226`).

**Gating.** `McpSchema.EnabledWhen = hiddenFromOutsideClients` hides tools that act *as a running T3 thread* from outside OAuth clients. Documented as `delegate_task`, `create_threads`, `request_secret`, `html_render`, `preview_*`, `device_*`, `t3_worktree_handoff` (`docs/user/outside-agents.md:37`). Preview tools are gated through a helper (`toolkits/preview/tools.ts:49,55`), so the per-tool column below under-reports them. Per-tool access and permission checks: `mcp/McpToolAccess.ts` (532), `resolveAgentTools.ts`, `threadAccess.ts`.

**MCP Events extension.** The server implements `io.modelcontextprotocol/events` (`events/list`, `events/poll`, `events/stream`, `events/subscribe`, `events/unsubscribe`, `notifications/events/*`) through the local `effect` patch. Events are "milestones": turn, approval, guest, PR-watch and workflow events. 1,000 are buffered in memory. Webhook leases last up to 1 hour. `T3CODE_MCP_WEBHOOK_ALLOWED_HOSTS` allows local receivers for testing (`patches/effect@4.2.0.patch`; `milestones/MilestoneEvents.ts:22-24`, `MilestoneHub.ts`; `mcp/McpWebhookTransport.ts`; `docs/user/outside-agents.md:41`). Upstream this is SEP-3415, Final as of Nov 2026, extension in Beta, requiring protocol `2026-07-28` ([SEP-3415](https://modelcontextprotocol.io/seps/3415-events-extension), [ext-events](https://github.com/modelcontextprotocol/ext-events)).

**Complete tool list (102 tools: 101 `Tool.make` definitions plus `tool_call`).** Extracted mechanically from `apps/server/src/**/*.ts`. Descriptions are the tool's own `description` strings, truncated.

| Tool | Toolkit | Readonly annotation | Outside-client gate | Purpose (from the tool description) | Source |
| --- | --- | --- | --- | --- | --- |
| `t3_attachment_discard` | attachment | not annotated as read-only | no per-tool gate found | Discard a pending upload (not a sent attachment). | `apps/server/src/mcp/toolkits/attachment/tools.ts:44` |
| `t3_attachment_prepare_upload` | attachment | not annotated as read-only | no per-tool gate found | Get an upload URL. POST the file's exact bytes to `uploadUrl` (else this server's `relativeUrl`), then send via `t3_thread_send_attachments` with the returned `attachmentId`. | `apps/server/src/mcp/toolkits/attachment/tools.ts:34` |
| `t3_thread_send_attachments` | attachment | not annotated as read-only | no per-tool gate found | Send uploaded attachments as a new message to a thread. No retry key. Target modes cannot exceed yours. Success does not mean the provider read them or finished. | `apps/server/src/mcp/toolkits/attachment/tools.ts:50` |
| `device_close` | device | mutating | inside-only (per-tool `hiddenFromOutsideClients`) | Remove a device from this thread's Device panel. `shutdown=true` also turns it off. | `apps/server/src/mcp/toolkits/device/tools.ts:88` |
| `device_list` | device | read-only | inside-only (per-tool `hiddenFromOutsideClients`) | List iOS Simulators and Android Emulators on every device host, what each host can run, and what is open in this thread's Device panel. Call before `device_open` when you do not know a device id. | `apps/server/src/mcp/toolkits/device/tools.ts:30` |
| `device_open` | device | mutating | inside-only (per-tool `hiddenFromOutsideClients`) | Open a simulator or emulator for this thread. Pass `deviceId` and `hostId` from `device_list`. Boots it if needed and shows it in the user's Device panel. Returns the `agent-device` CLI call … | `apps/server/src/mcp/toolkits/device/tools.ts:51` |
| `device_screenshot` | device | read-only | inside-only (per-tool `hiddenFromOutsideClients`) | Get a PNG of an open device's screen. For taps and text, use the `agent-device` CLI. | `apps/server/src/mcp/toolkits/device/tools.ts:73` |
| `t3_environment_preferences_update` | environment | not annotated as read-only | no per-tool gate found | Update environment-wide preferences. Live full-access or default caller thread only. Omitted fields are unchanged; `customInstructions: ''` clears it. | `apps/server/src/mcp/toolkits/environment/tools.ts:85` |
| `t3_environment_read` | environment | read-only | no per-tool gate found | Read this server's identity, preferences and current machine load. To pick the least loaded machine, read each linked environment and compare `machine`. Providers and models: … | `apps/server/src/mcp/toolkits/environment/tools.ts:68` |
| `t3_mcp_server_update` | environment | not annotated as read-only | no per-tool gate found | Add, replace or remove (`server: null`) an MCP server this environment gives agents. Live full-access or default caller only. `command` (+ `args`, `env`) or `url` (+ `headers`, `oauth` for a … | `apps/server/src/mcp/toolkits/environment/tools.ts:139` |
| `t3_mcp_servers_read` | environment | read-only | no per-tool gate found | List the MCP servers this environment gives agents, or with `projectId` that project's own entries. A secret shows as `{ stored }`. | `apps/server/src/mcp/toolkits/environment/tools.ts:125` |
| `t3_feedback` | feedback | not annotated as read-only | no per-tool gate found | Send feedback to the T3 team: a T3 tool or `t3` command that misbehaved, a confusing instruction, a missing capability, or anything about T3 Code the user asks you to send. Not the user's own … | `apps/server/src/mcp/toolkits/feedback/tools.ts:25` |
| `html_preview` | html | read-only | inside-only (per-tool `hiddenFromOutsideClients`) | Check HTML before html_render. Returns PNG, contentHeight, and console output. … Theme and layout rules are in html_render. | `apps/server/src/mcp/toolkits/html/tools.ts:28` |
| `html_render` | html | read-only | inside-only (per-tool `hiddenFromOutsideClients`) | Show a finished HTML page (chart, diagram, mockup) inline in this thread, above your final reply. Do not announce or restate the page. Frame fits height to Npx. On mobile, content past the given … | `apps/server/src/mcp/toolkits/html/tools.ts:77` |
| `comment_on_issue` | issues | mutating | no per-tool gate found | Post a comment on an issue. On a Jira Service Management issue it is an internal note the customer never sees unless audience is public. Never resend a refused internal note as public. | `apps/server/src/mcp/toolkits/issues/tools.ts:310` |
| `create_issue` | issues | mutating | no per-tool gate found | File an issue in a project's tracker. | `apps/server/src/mcp/toolkits/issues/tools.ts:284` |
| `link_issue` | issues | mutating | no per-tool gate found | Link an issue to a thread so T3 Code shows it beside the thread. Link every issue you work on or file. | `apps/server/src/mcp/toolkits/issues/tools.ts:351` |
| `list_issues` | issues | read-only | no per-tool gate found | List issues in a project's tracker, newest updated first. Pass the returned nextCursors as cursors for the next page. | `apps/server/src/mcp/toolkits/issues/tools.ts:244` |
| `list_thread_issues` | issues | read-only | no per-tool gate found | List the issues linked to a thread. | `apps/server/src/mcp/toolkits/issues/tools.ts:378` |
| `read_issue` | issues | read-only | no per-tool gate found | Read an issue: body, state, labels, assignees, recent comments and linked pull requests. Pass its url, or its key. | `apps/server/src/mcp/toolkits/issues/tools.ts:270` |
| `set_issue_state` | issues | mutating | no per-tool gate found | Move an issue to one of its states. read_issue lists them under states. | `apps/server/src/mcp/toolkits/issues/tools.ts:333` |
| `unlink_issue` | issues | mutating | no per-tool gate found | Remove an issue link from a thread. The issue itself is not changed. | `apps/server/src/mcp/toolkits/issues/tools.ts:365` |
| `send_to_user` | message | read-only | inside-only (per-tool `hiddenFromOutsideClients`) | Show the user a Markdown message in this thread, exactly as written, before your turn ends. Use it for content the user must read in full mid-turn, such as a draft, a code block, or what a … | `apps/server/src/mcp/toolkits/message/tools.ts:11` |
| `create_threads` | orchestrator | not annotated as read-only | inside-only (per-tool `hiddenFromOutsideClients`) | Create new top-level threads in this checkout. Not delegation. One thread or its own worktree: `t3_thread_launch`. Project, branch, and worktree inherit. | `apps/server/src/mcp/toolkits/orchestrator/tools.ts:232` |
| `delegate_task` | orchestrator | not annotated as read-only | inside-only (per-tool `hiddenFromOutsideClients`) | Start one child agent with only `task`. No parent history. Separate checkout or PR per child: `isolation:'worktree'`. Keep `taskId` for `task_status` and `task_cancel`. No secrets in `task`. | `apps/server/src/mcp/toolkits/orchestrator/tools.ts:94` |
| `delete_scheduled_task` | orchestrator | not annotated as read-only | no per-tool gate found | Delete one scheduled task by `scheduledTaskId`. It stops at once. To pause instead, use `schedule_task` with `enabled=false`. | `apps/server/src/mcp/toolkits/orchestrator/tools.ts:205` |
| `list_scheduled_tasks` | orchestrator | read-only | no per-tool gate found | List scheduled tasks (description is a constant; see file). | `apps/server/src/mcp/toolkits/orchestrator/tools.ts:191` |
| `orchestrator_capabilities` | orchestrator | read-only | no per-tool gate found | List providers, models, options, and runtime modes for `delegate_task`. Short list. `search` finds others. Any catalog model works. | `apps/server/src/mcp/toolkits/orchestrator/tools.ts:80` |
| `request_secret` | orchestrator | not annotated as read-only | inside-only (per-tool `hiddenFromOutsideClients`) |  | `apps/server/src/mcp/toolkits/orchestrator/tools.ts:217` |
| `schedule_task` | orchestrator | not annotated as read-only | no per-tool gate found | Create scheduled work that runs with no turn active, from `prompt` and object `schedule`. `scheduledTaskId` updates only given fields; `enabled=false` pauses. Report next run time or `webhookUrl`; … | `apps/server/src/mcp/toolkits/orchestrator/tools.ts:178` |
| `t3_background_wait` | orchestrator | read-only | no per-tool gate found | Keep thread Working for background shells/Monitors (not subagents, dev servers). `waiting=false` clears. | `apps/server/src/mcp/toolkits/orchestrator/tools.ts:151` |
| `t3_environment_link` | orchestrator | not annotated as read-only | no per-tool gate found | Ask the user to link another machine, in a card. For a machine the user names that is not linked. Pass `hint` from their words, `environmentId` when one names it (already linked: returns … | `apps/server/src/mcp/toolkits/orchestrator/tools.ts:372` |
| `t3_environment_links` | orchestrator | read-only | no per-tool gate found | List linked environments (the user's other machines) and whether each answers now. Pass one's `environmentId` to a tool to act there; `delegate_task` takes `target.environmentId`. Expired: link it … | `apps/server/src/mcp/toolkits/orchestrator/tools.ts:358` |
| `t3_environment_unlink` | orchestrator | not annotated as read-only | no per-tool gate found | Forget a linked environment. Its session on that machine ends too when the machine answers. | `apps/server/src/mcp/toolkits/orchestrator/tools.ts:386` |
| `t3_thread_force_stop` | orchestrator | not annotated as read-only | no per-tool gate found | Force stop a thread's specified run after it ignores Stop. Can kill the thread's agent process. Use only when the user asks to force stop. For a delegate, use `task_cancel`. | `apps/server/src/mcp/toolkits/orchestrator/tools.ts:331` |
| `t3_thread_handoff` | orchestrator | not annotated as read-only | no per-tool gate found | Move THIS thread with its code and edits. Call this even if the destination is unlinked or unknown: the move card handles linking. Stop at a safe point when the user is leaving. `environmentId` … | `apps/server/src/mcp/toolkits/orchestrator/tools.ts:344` |
| `t3_thread_interrupt` | orchestrator | not annotated as read-only | no per-tool gate found | Interrupt a top-level thread's running turn. No `runId`: newest running turn. No effect when idle. For a delegate, use `task_cancel`. | `apps/server/src/mcp/toolkits/orchestrator/tools.ts:319` |
| `t3_thread_list` | orchestrator | read-only | no per-tool gate found | List threads newest first, in one project or with `allProjects`. Page with `cursor`. | `apps/server/src/mcp/toolkits/orchestrator/tools.ts:246` |
| `t3_thread_read` | orchestrator | mutating | no per-tool gate found | Read any thread by id. View `messages` (default) or `activity` (all items). Newest first; older: `beforePosition=earlierPosition`; from the start: `afterPosition=-1`, then `nextPosition`. Cut-off … | `apps/server/src/mcp/toolkits/orchestrator/tools.ts:260` |
| `t3_thread_send` | orchestrator | not annotated as read-only | no per-tool gate found | Message a thread whose modes are within yours; if `readOnly`, message its parent. `mode:'auto'` starts an idle thread, steers a running turn, or queues. `queue`: new turn. `steer`: read between … | `apps/server/src/mcp/toolkits/orchestrator/tools.ts:292` |
| `t3_thread_update` | orchestrator | not annotated as read-only | no per-tool gate found | Rename a thread (`action:'rename'` with `title`) or regenerate its title. Omit `threadId` for this thread. Workspace and branch cannot change here. | `apps/server/src/mcp/toolkits/orchestrator/tools.ts:275` |
| `t3_thread_wait` | orchestrator | read-only | no per-tool gate found | Wait for a thread's run. No `runId`: latest. Idle: at once. On timeout, with `next` end your turn; without, call again. | `apps/server/src/mcp/toolkits/orchestrator/tools.ts:305` |
| `t3_workflow_stop` | orchestrator | not annotated as read-only | no per-tool gate found | Stop a running Claude workflow in a thread. `subagentId`: coordinator from `t3_thread_read` 'activity'. Stops only the workflow, not the thread. | `apps/server/src/mcp/toolkits/orchestrator/tools.ts:136` |
| `task_cancel` | orchestrator | not annotated as read-only | inside-only (per-tool `hiddenFromOutsideClients`) | Stop one delegated task by `taskId`. Stops its running and queued turns, its delegates, and its PR watches, including later runs in its child thread. A finished task keeps its result. | `apps/server/src/mcp/toolkits/orchestrator/tools.ts:123` |
| `task_status` | orchestrator | mutating | inside-only (per-tool `hiddenFromOutsideClients`) | Read one delegated task you started. Do not call it on a running task before its completion wakes you. `workState`: working, waiting_for_children, result_available. A finished turn with live child … | `apps/server/src/mcp/toolkits/orchestrator/tools.ts:108` |
| `preview_act` | preview | not annotated as read-only | no per-tool gate found | Act on the chosen tab. Target with `locator='aria-ref=<ref>'` from `preview_snapshot`; `x` and `y` go together. `timeoutMs` defaults to 15000. click: `button`, `clickCount` 1 to 3. type: literal … | `apps/server/src/mcp/toolkits/preview/tools.ts:169` |
| `preview_dialog` | preview | not annotated as read-only | no per-tool gate found | Answer `preview_status` dialogs with `promptText` for prompts. HTTP sign-in is user-only. Dismiss it with its `authChallengeId`. | `apps/server/src/mcp/toolkits/preview/tools.ts:94` |
| `preview_evaluate` | preview | not annotated as read-only | no per-tool gate found | Run JavaScript in the page. It can change page state. Returns `{value}`, up to 64 KB. Needs your tab, or an unclaimed one. To read a tab the user drives, use `preview_snapshot`. Page tools write … | `apps/server/src/mcp/toolkits/preview/tools.ts:191` |
| `preview_navigate` | preview | not annotated as read-only | no per-tool gate found | Navigate the chosen tab. Pass `url` for a website, or `target:{kind:'environment-port',port}` for a dev server. Exactly one of `url` and `target`. | `apps/server/src/mcp/toolkits/preview/tools.ts:105` |
| `preview_open` | preview | not annotated as read-only | no per-tool gate found | Open a preview tab in this thread and show it. For a dev server, pass `target` instead of `url`. `open=false` keeps it in the background. Reuses your current tab unless `tabId` or … | `apps/server/src/mcp/toolkits/preview/tools.ts:78` |
| `preview_recording_start` | preview | not annotated as read-only | no per-tool gate found | Start recording the chosen tab. | `apps/server/src/mcp/toolkits/preview/tools.ts:213` |
| `preview_recording_stop` | preview | not annotated as read-only | no per-tool gate found | Stop recording the chosen tab. Returns a local path to the recording file (max 50 MiB). | `apps/server/src/mcp/toolkits/preview/tools.ts:227` |
| `preview_resize` | preview | not annotated as read-only | no per-tool gate found | Resize the chosen tab: {mode:'fill'}, {mode:'freeform',width,height}, or {mode:'preset',preset,orientation}. Changes CSS size only, not the user agent. | `apps/server/src/mcp/toolkits/preview/tools.ts:116` |
| `preview_set_appearance` | preview | not annotated as read-only | no per-tool gate found | Set `prefers-color-scheme` for the chosen tab: 'dark', 'light', or 'system' to clear the override. | `apps/server/src/mcp/toolkits/preview/tools.ts:129` |
| `preview_snapshot` | preview | not annotated as read-only | no per-tool gate found | Use it only when the current request asks for browser work, including checking an edit in the browser. Never use it unasked to verify your own edit, or to repeat a snapshot from an earlier turn. … | `apps/server/src/mcp/toolkits/preview/tools.ts:146` |
| `preview_status` | preview | read-only | inside-only (per-tool `hiddenFromOutsideClients`) | Report tab state: owner, dialog, URL, title, loading and viewport. No tab (`tabId:null`): try `preview_open`. `tabs`: thread tabs; `profiles`: logins. Read any tab; act on yours or unclaimed tabs … | `apps/server/src/mcp/toolkits/preview/tools.ts:60` |
| `preview_wait_for` | preview | not annotated as read-only | no per-tool gate found | Wait until all given locator, selector, text, and URL conditions match in the chosen tab. | `apps/server/src/mcp/toolkits/preview/tools.ts:202` |
| `t3_preview_close` | previewControls | not annotated as read-only | inside-only (per-tool `hiddenFromOutsideClients`) | Close one preview tab this thread owns. Use it on a tab you opened for your own check when you finish. | `apps/server/src/mcp/toolkits/previewControls/tools.ts:42` |
| `t3_preview_list` | previewControls | read-only | inside-only (per-tool `hiddenFromOutsideClients`) | List this thread's preview tabs. Only `runtime:'server'` entries can be automated here. Others are in the user's local desktop app. Never pass a non-server `tabId` to a `preview_*` tool. Tell the … | `apps/server/src/mcp/toolkits/previewControls/tools.ts:26` |
| `t3_project_clone` | project | not annotated as read-only | no per-tool gate found | Clone a repository (`destinationPath` new or empty). Register after with `t3_project_create`, with the same `environmentId`. | `apps/server/src/mcp/toolkits/project/tools.ts:122` |
| `t3_project_create` | project | not annotated as read-only | no per-tool gate found | Register a project folder. `createWorkspaceRootIfMissing` creates it; a registered folder is rejected. No `workspaceRoot`: makes a git repo from `title` with README, icon, first commit … | `apps/server/src/mcp/toolkits/project/tools.ts:85` |
| `t3_project_delete` | project | not annotated as read-only | no per-tool gate found | Delete one project. Nonempty needs `force: true`. Folder on disk stays. | `apps/server/src/mcp/toolkits/project/tools.ts:108` |
| `t3_project_list` | project | read-only | no per-tool gate found | List projects. Pages can shift. | `apps/server/src/mcp/toolkits/project/tools.ts:60` |
| `t3_project_read` | project | read-only | no per-tool gate found | Read one project: workspace and saved scripts. | `apps/server/src/mcp/toolkits/project/tools.ts:75` |
| `t3_project_update` | project | not annotated as read-only | no per-tool gate found | Update one project's settings. Omitted fields are unchanged. | `apps/server/src/mcp/toolkits/project/tools.ts:98` |
| `t3_thread_import` | project | not annotated as read-only | no per-tool gate found | Create a thread here that continues a conversation handed off from another T3 Code environment. `messages` become its history; `continuationPrompt` starts its first run. A retry with the same … | `apps/server/src/mcp/toolkits/project/tools.ts:209` |
| `t3_thread_launch` | project | not annotated as read-only | no per-tool gate found | Create a top-level thread in its workspace before starting. Task in `message`. Omit `projectId`, model and modes to inherit yours (outside a thread, pass `projectId` or `scratch`); modes cannot … | `apps/server/src/mcp/toolkits/project/tools.ts:138` |
| `ci_logs` | pullRequests | read-only | no per-tool gate found | Read the tail of a PR's failing check logs, or one named check's. | `apps/server/src/mcp/toolkits/pullRequests/tools.ts:935` |
| `ci_rerun` | pullRequests | mutating | no per-tool gate found | Re-run a PR's failing checks, or one named check. | `apps/server/src/mcp/toolkits/pullRequests/tools.ts:957` |
| `link_pull_request` | pullRequests | mutating | no per-tool gate found | Link a PR to this thread. T3 shows its status. For several PRs, use `link_pull_requests`. | `apps/server/src/mcp/toolkits/pullRequests/tools.ts:397` |
| `link_pull_requests` | pullRequests | mutating | no per-tool gate found | Link several PRs to a thread. Use it instead of one `link_pull_request` per PR. URLs that are not PRs come back in `invalidUrls`. | `apps/server/src/mcp/toolkits/pullRequests/tools.ts:411` |
| `list_thread_pull_requests` | pullRequests | read-only | no per-tool gate found | List a thread's PRs, with last known state and stack order (bottom to top). Not an end-of-work check. | `apps/server/src/mcp/toolkits/pullRequests/tools.ts:461` |
| `pull_request_create` | pullRequests | mutating | no per-tool gate found | Push this thread's branch, or `head` when you work in another worktree, then open its PR and link it, or return its open PR. | `apps/server/src/mcp/toolkits/pullRequests/tools.ts:773` |
| `pull_request_list` | pullRequests | read-only | no per-tool gate found | List PRs in this thread's repository, recently updated first. | `apps/server/src/mcp/toolkits/pullRequests/tools.ts:747` |
| `pull_request_merge` | pullRequests | mutating | no per-tool gate found | Merge a PR. Refuses if the head moved from expectedHeadSha (headSha in pull_request_read). | `apps/server/src/mcp/toolkits/pullRequests/tools.ts:880` |
| `pull_request_read` | pullRequests | read-only | no per-tool gate found | Read a PR's state and check counts. `include` adds detail. | `apps/server/src/mcp/toolkits/pullRequests/tools.ts:724` |
| `pull_request_respond` | pullRequests | mutating | no per-tool gate found | Reply to, resolve, or reopen a review thread. Without reviewThreadId, comment on the PR. | `apps/server/src/mcp/toolkits/pullRequests/tools.ts:826` |
| `pull_request_review` | pullRequests | mutating | no per-tool gate found | Submit a review: approve, request changes, or comment, with optional line comments. Approving needs expectedHeadSha (headSha in pull_request_read). Refuses if the head moved from it. | `apps/server/src/mcp/toolkits/pullRequests/tools.ts:859` |
| `pull_request_update` | pullRequests | mutating | no per-tool gate found | Edit a PR's title, body, labels, or reviewers, close or reopen it, or set ready (false: back to draft). | `apps/server/src/mcp/toolkits/pullRequests/tools.ts:800` |
| `read_pull_request_guide` | pullRequests | read-only | no per-tool gate found | Read a PR's stored review guide and run state. `guide` is null when none exists. Never starts a run. | `apps/server/src/mcp/toolkits/pullRequests/tools.ts:567` |
| `unlink_pull_request` | pullRequests | mutating | no per-tool gate found | Remove a PR link from this thread. Succeeds with `wasLinked=false` when it was not linked. | `apps/server/src/mcp/toolkits/pullRequests/tools.ts:429` |
| `unlink_pull_requests` | pullRequests | mutating | no per-tool gate found | Unlink a thread's PRs whose last known state is in `states`. Use it instead of one `unlink_pull_request` per PR. PRs with no known state stay linked. | `apps/server/src/mcp/toolkits/pullRequests/tools.ts:443` |
| `unwatch_pull_request` | pullRequests | mutating | no per-tool gate found | Stop watching a PR for this thread. It stays linked. | `apps/server/src/mcp/toolkits/pullRequests/tools.ts:505` |
| `watch_pull_request` | pullRequests | mutating | no per-tool gate found | Watch an open PR for this thread, linking it if needed. T3 wakes you on failed checks, passed required checks, new comments or reviews, conflicts, and once on merge or close unless you did it via … | `apps/server/src/mcp/toolkits/pullRequests/tools.ts:490` |
| `write_pull_request_guides` | pullRequests | mutating | no per-tool gate found | Write review guides for up to 20 PRs (the tour in the PR Guide tab). Returns once runs start. Each run takes minutes in a temporary checkout. A run for the same head is joined. Read with … | `apps/server/src/mcp/toolkits/pullRequests/tools.ts:550` |
| `t3_theme_read` | theme | read-only | no per-tool gate found | Read T3 Code's own themes and the guide to restyle it: color roles and CSS selectors. Call before `t3_theme_set`. | `apps/server/src/mcp/toolkits/theme/tools.ts:27` |
| `t3_theme_set` | theme | not annotated as read-only | no per-tool gate found | Restyle T3 Code itself, only when the user asks. With `theme`, publish it as `themeId` (same id updates it) and switch this server's web app and this machine's desktop app to it, not remote … | `apps/server/src/mcp/toolkits/theme/tools.ts:55` |
| `run_scheduled_task_now` | thread | not annotated as read-only | no per-tool gate found | Run one scheduled task now. Needs a full-access or default caller. Returns its thread, or null if not started. Success means started, not finished. | `apps/server/src/mcp/toolkits/thread/tools.ts:243` |
| `t3_pending_request` | thread | not annotated as read-only | no per-tool gate found | Pending user questions in a thread. Omit `threadId` for this thread. list: their ids; approvals are not listed. read: one by `requestId`. respond: answer one with `answers`; this cannot approve a … | `apps/server/src/mcp/toolkits/thread/tools.ts:149` |
| `t3_queue` | thread | not annotated as read-only | no per-tool gate found | Manage a thread's queued messages. Omit `threadId` for this thread. list: send order, paged by `cursor` and `limit`. read: up to 16,000 chars of one. edit: replace its `text`; attachments stay. … | `apps/server/src/mcp/toolkits/thread/tools.ts:104` |
| `t3_submit_output` | thread | read-only | inside-only (per-tool `hiddenFromOutsideClients`) | Return this turn's result as data, when the message asked for one. `json`: JSON text matching the schema it gave. A rejection says what did not fit; fix it and call again. | `apps/server/src/mcp/toolkits/thread/tools.ts:265` |
| `t3_thread_configure` | thread | not annotated as read-only | no per-tool gate found | Read a thread's provider, model, and modes, or set its provider, model, and options with `modelSelection`. Omit `threadId` for this thread. Permission modes stay. Values from … | `apps/server/src/mcp/toolkits/thread/tools.ts:175` |
| `t3_thread_group` | thread | not annotated as read-only | no per-tool gate found | Put a thread in a group, or take it out. Omit `threadId` for this thread. `group` needs `group` {id, name}: threads that share an id form one group across projects and machines. Reuse a group that … | `apps/server/src/mcp/toolkits/thread/tools.ts:82` |
| `t3_thread_organize` | thread | not annotated as read-only | no per-tool gate found | Pin, snooze, settle, archive, or mark a thread unread. Omit `threadId` for this thread. `snooze` needs `snoozedUntil`. Settling this thread applies at turn end. A failed turn or queued message … | `apps/server/src/mcp/toolkits/thread/tools.ts:36` |
| `t3_thread_search` | thread | read-only | no per-tool gate found | Search active threads by title, branch, PR, project, then message text. Skips subagent threads. `projectId`: one project, else yours, else all outside a thread. Not exhaustive. | `apps/server/src/mcp/toolkits/thread/tools.ts:215` |
| `t3_thread_transfer` | thread | not annotated as read-only | no per-tool gate found | Move context between threads. Omit `threadId` for this thread. fork: copy it from `sourcePoint` (default latest stable run) into a new thread with the same setup; no turn runs yet. merge_back: … | `apps/server/src/mcp/toolkits/thread/tools.ts:188` |
| `tool_search` | toolSearch | read-only | inside-only (per-tool `hiddenFromOutsideClients`) | Find T3 Code tools you do not have yet. If tool_call is available, pass it the returned tool's name and your arguments. Otherwise search loads the tools so you can call them by name. Search by … | `apps/server/src/mcp/toolkits/toolSearch/tools.ts:8` |
| `t3_workflow` | workflow | not annotated as read-only | no per-tool gate found | Durable workflow runs on this server. start: `workflow`, `input`, `idempotencyKey` (same key, same run). list: runs, newest first, by `status`, `tag` and `subject` (the web address or thread id a … | `apps/server/src/mcp/toolkits/workflow/tools.ts:18` |
| `t3_worktree_handoff` | worktree | mutating | inside-only (per-tool `hiddenFromOutsideClients`) | Move THIS thread into a new git worktree on a new branch. Runs the setup script by default. A separate agent in a worktree: `t3_thread_launch` with `workspaceStrategy`. Call last in your turn. The … | `apps/server/src/mcp/toolkits/worktree/tools.ts:28` |
| `t3_worktree_list` | worktree | read-only | no per-tool gate found | List branch refs and checkout paths for a thread's workspace. Omit `threadId` for this thread. Detached worktrees with no branch are left out. | `apps/server/src/mcp/toolkits/worktree/tools.ts:63` |
| `t3_worktree_status` | worktree | read-only | inside-only (per-tool `hiddenFromOutsideClients`) | Report this thread's worktree: attached or not, path, branch, project root, and the `startFromOrigin` default. Check before `t3_worktree_handoff`. | `apps/server/src/mcp/toolkits/worktree/tools.ts:44` |
| `tool_call` | (proxy) | n/a | deferring clients only | Proxy that calls a tool found via `tool_search` for clients that cannot load tools dynamically (e.g. Antigravity/Pi); registered directly, not via `Tool.make`. | `apps/server/src/mcp/McpToolExposure.ts:6-16`, `apps/server/src/mcp/McpHttpServer.ts:1739` |

**Tool groups (counted from the table above):** orchestrator 22 (delegation, thread list/read/send/wait/interrupt/force-stop/handoff, scheduling, `request_secret`, environment links, background wait), pullRequests 18, preview 12 + previewControls 2, thread 9, issues 8, project 8 (incl. `t3_thread_launch`, `t3_thread_import`), environment 4, device 4, attachment 3, worktree 3, html 2, theme 2, workflow 1, feedback 1, message 1, toolSearch 1 — 101 — plus `tool_call`. Toolkit code is about 9,108 LOC (`mcp/toolkits/**`). Handlers delegate to `OrchestratorMcpService.ts` (4,368) and other services. `mcp/` as a whole is about 22,677 LOC.

### 8b. MCP server management for agents (servers T3 injects into agent sessions)

| Aspect | Fact | Evidence |
| --- | --- | --- |
| Config | `settings.json` `mcpServers` keyed by name. Names match `^[a-z][a-z0-9_-]{0,47}$`. Entries take `command`/`args`/`env` or `url`/`headers`/`oauth`, plus `enabled:false`. `${NAME}`, `${NAME:-default}` and `${env:NAME}` interpolation reads the server environment **and the login shell** on macOS/Linux. A server whose variable is unset is dropped and logged. Names `t3-code`/`t3-code-direct` are reserved. | `docs/user/tools.md:19-74` |
| Secrets | Values marked Secret go to the secret store. The file shows `"valueRedacted": true`. Keys are stored by server name, so renaming loses them. | `docs/user/tools.md:43-47`; `apps/server/src/mcpServerSecrets.ts` |
| Per project | `projectSettingsOverrides.<projectId>.mcpServers` (add, replace or toggle) and `.disabledSkills`. | `docs/user/tools.md:89-111` |
| Skills hiding | `disabledSkills` is applied only for Claude, Codex and OpenCode. | `docs/user/tools.md:83-87` |
| Discovery | "Found in your agents" **reads** (never writes) the MCP configs of Claude, Codex, Grok Build, Kiro, Antigravity and fx so they can be copied into T3's list. | `docs/user/tools.md:10-14`; `mcp/AgentMcpServers.ts` (358) |
| Injection matrix | Claude, Codex, Grok Build, OpenCode and ACP agents get the servers. ACP agents without URL support get only command servers plus gateway-relayed ones. OpenCode 1.x gets them only when T3 starts the OpenCode server. **Muse and Pi are not supported.** | `docs/user/tools.md:76-81` |
| Agent self-service | MCP tools `t3_mcp_servers_read` and `t3_mcp_server_update` (live full-access or default caller only). Keys are requested via a private card. | `mcp/toolkits/environment/tools.ts:125-139` |
| RPCs | `tools.list`, `tools.agentMcpServers`, `mcpGateway.servers`, `mcpGateway.serverIcons`, settings. | `rpc.ts` |

### 8c. MCP OAuth (two directions)

| Direction | Fact | Evidence |
| --- | --- | --- |
| **T3 as OAuth authorization server** (outside agents → T3 `/mcp`) | Endpoints `/.well-known/oauth-protected-resource[/mcp]`, `/.well-known/oauth-authorization-server`, `/oauth/mcp/{authorize,token,register,revoke,approval,decision}`. Dynamic client registration is **stateless**: client metadata is signed with a server secret named `mcp-oauth-signing-key`. PKCE S256 is required. Codes last 60 s. ≤10 redirect URIs. Scopes are `orchestration:read` and `orchestration:operate`, surfaced as Read only / Supervised / Full access. Sign-ins last 30 days. OAuth needs `https://` or `localhost`. Approval goes through the T3 Connect account (hosted approval page, only when the issuer hostname is the Connect tunnel), an already-authorized browser, or a one-time pairing code. | `auth/McpOAuth.ts:52-101` (671 LOC), `auth/mcpOAuthHttp.ts:74-105` (223); `docs/user/outside-agents.md:11,27-33` |
| **T3 as OAuth client** (agents → third-party MCP servers) | Default behaviour: when an agent's session reports a server needs sign-in, T3 shows a **Sign in** notice and the *agent* keeps the credential (`provider.mcpSignIn.start/complete`). | `mcpApps/McpSignIn.ts:1-4` (839); `docs/user/tools.md:49-53` |
| | **Labs "MCP gateway"**: T3 itself signs in (`McpClientOAuth.ts`, 804) and stores tokens in its secret store. Agents connect to `/mcp/up/<name>` with their T3 session bearer, and T3 adds the upstream token on the last hop. The relay passes bytes verbatim, SSE included. Pre-registered clients are supported via `oauth.clientId/clientSecret` (for example Google). With the gateway off, only Claude and Codex use `oauth`. | `mcp/McpGateway.ts:1-3` (315), `mcp/McpGatewayHttp.ts:1-4` (329); `docs/user/tools.md:49-71` |
| RPCs | `mcpGateway.signIn.start/complete`, `mcpGateway.signOut`, `provider.mcpSignIn.start/complete`. | `rpc.ts` |
| MCP Apps | Interactive UIs from the [MCP Apps](https://github.com/modelcontextprotocol/ext-apps) standard are rendered below tool calls (Codex, and Claude Code 2.1.301+). RPCs `mcpApps.callTool/toolInfo/readResource/updateModelContext`. Table `mcp_app_model_context`. | `docs/user/html-renders.md:13-19`; `mcpApps/` (1,336); `Migrations/059_McpAppModelContext.ts` |

**Rust hard parts (MCP).** The official Rust SDK [`rmcp`](https://github.com/modelcontextprotocol/rust-sdk) (crates.io latest 3.14.0, published 2026-12-14 per `https://crates.io/api/v1/crates/rmcp`; 3.13.0 was the previous release) targets spec 2025-11-25 and 2026-07-28. It offers a Streamable-HTTP server as a Tower service and an `auth` feature for OAuth ([README](https://github.com/modelcontextprotocol/rust-sdk/blob/main/crates/rmcp/README.md)). Unknowns: whether `rmcp` covers the server-side OAuth *authorization server*, stateless DCR, the events extension (SEP-3415) or MCP Apps (all UNVERIFIED). T3 had to patch Effect for events. Codex "Code Mode" split, deferred tool loading (ToolSearch) and the ACP stdio bridge are harness-specific quirks that must be replicated.

---

## 9. Browser / previews (incl. browser import, default browser)

| Aspect | Fact | Evidence |
| --- | --- | --- |
| Purpose | Browser beside a thread for the user and agents: dev servers, annotations, recordings, agent automation via `preview_*`. | `docs/user/browser.md:3` |
| Server side | Streams **headless Chromium** (`chrome-headless-shell`, about 120 MB one-time download from `storage.googleapis.com`, version/hash pinned) for web, mobile and remote clients. Driven by **`playwright-core` 1.64.1** over CDP. Port scanner for discovered dev servers. Preview tunnel (raw TCP over WebSocket to remote loopback ports). | `preview/PreviewBrowser.ts:24,176-180,240`; `preview/ServerBrowserContexts.ts:8-15`; `preview/PortScanner.ts`; `preview/PreviewTunnel.ts:1-2`; `apps/server/package.json` (`playwright-core`) |
| Electron side | Native `<webview>` tabs, element picker and annotations, recordings and screenshots, cookie import (Chrome, Safari, Firefox, Zen, Helium; macOS Full Disk Access; Windows app-bound-encryption limits), macOS default-browser registration, port forwarding. | inventory §10; `docs/user/browser-import.md`, `docs/user/default-browser.md` |
| Agent broker | `PreviewAutomationBroker.ts` (744) arbitrates agent vs human control ("Take control"). | `mcp/PreviewAutomationBroker.ts` |
| RPCs | `preview.open/resize/adjust/close/list/clearProfile/reportProfiles/reportStatus/stopLocalServer`, `subscribePreviewEvents`, `subscribeDiscoveredLocalServers`, HTTP `/api/preview-stream`, `/api/preview/tunnel`. | `rpc.ts`; HTTP route grep |
| Policy | `previewTunnel:false`, `browserCookieImport:false`, setting `enableAgentBrowserAccess`. | `docs/user/managed-policy.md:113-114` |
| LOC | `preview/` about 10,163 server, plus desktop preview code and web components. | — |
| Rust hard parts | No Rust Playwright. CDP crates exist (e.g. `chromiumoxide`, `headless_chrome`; maturity UNVERIFIED for this use). Streaming frames to a **TUI** is a different product: a TUI cannot render a live browser beyond sixel/kitty graphics, so agent-only automation plus screenshots is the realistic TUI scope. | — |

## 10. Devices (iOS Simulator, Android emulator/physical, SSH hosts, Simlock, EAS)

| Aspect | Fact | Evidence |
| --- | --- | --- |
| Purpose | Live stream and drive mobile devices beside a thread. Agents drive them through `device_*` tools and the `agent-device` CLI. | `docs/user/devices.md:3,24-28` |
| Where | Server (device hub process on the host or on an SSH host) plus client video UI. Works over LAN, Tailscale and Connect. Live video needs HTTPS or localhost. | `docs/user/devices.md:32` |
| Pinned tools | `agent-device` 0.22.0, `expo-device-hub` 0.26.1 (Node packages, auto-installed on the host and on SSH hosts, which need Node ≥22.12). | `device/deviceToolVersions.json`; `docs/user/devices.md:39` |
| Host prerequisites | macOS + Xcode (iOS). Android SDK, emulator, AVD, and `ffmpeg` with libx264 (emulators). Platform-tools only for physical devices. | `docs/user/devices.md:14-22` |
| Device sources | Local, SSH (`SshDeviceHost.ts`), Simlock pools (Labs alpha; [Simlock](https://incubator.callstack.com/simlock/) ≥0.9.0, agent token), Expo EAS (`EasDeviceHost.ts`, GraphQL `ExpoApi.graphql`). | `apps/server/src/device/*` |
| RPCs | `device.configure/list/testHost/easAccount/simlockIdentity/open/close/shutdown/detail/action`, `subscribeDeviceState`, HTTP `/api/devices*`, `/api/device-hub/*` proxy. | `rpc.ts`; `device/DeviceHubProxy.ts:273` |
| LOC | `device/` about 9,497. | — |
| Rust hard parts | Everything shells out to Node tools (`agent-device`, `expo-device-hub`), so a Rust server would still need Node on the host or a full rewrite of simulator/emulator control. Video streaming to a TUI is not meaningful; agent-only control plus `device_screenshot` is the TUI-relevant part. | — |

## 11. HTML renders ("visual replies")

| Aspect | Fact | Evidence |
| --- | --- | --- |
| Purpose | Agent publishes a self-contained HTML page (chart, diagram, mockup) shown inline above its reply, theme-aware and sandboxed. | `docs/user/html-renders.md:3-11` |
| Tools | `html_preview` (PNG + content height + console output via headless Chrome) and `html_render` (publish). Inside-only. | `mcp/toolkits/html/tools.ts:28,77` |
| Server | `htmlRender/HtmlRender.ts` (759) validates bytes, inlines local images (path refs only in Full access, otherwise `data:` URI) and writes the HTML under `attachmentsDir`. `headlessChrome.ts` spawns Chrome. `publicProxy.ts` (223) is a SOCKS5 proxy that **blocks private and local IPs** (anti-SSRF, NAT64 aware, fake-IP DNS caveat). | `htmlRender/*.ts`; `HtmlRender.ts:202-240,655-666`; `publicProxy.ts:1-10` |
| LOC | about 1,620. | — |
| Rust / TUI | Server-side rendering to PNG is portable (Chrome via CDP). Displaying the result in a TUI means an image protocol or "open externally". The inventory marks this "open-externally fallback" for v1. | inventory §Answer |

## 12. Guest links

| Aspect | Fact | Evidence |
| --- | --- | --- |
| Purpose | Share one thread with one person in their browser (no account). Live stream. Guest messages wait for host approval. Expires in 24 h. Attachments: ≤4 files / 10 MB per message, 20 MB pending. | `docs/user/guest-links.md:3-20` |
| **Hard Connect dependency** | Requires T3 Connect: the share is valid only while "Connect still serving it" (the check compares the share against `managedEndpoint.inspectConnector` hostname). Unlinking Connect closes all links. Labs flag `guestSharingEnabled`. | `guest/GuestShareService.ts:301-345,649`; `docs/user/guest-links.md:7-8,14` |
| Routes | HTTP under `/api/guest/*` (redeem, submit, stream, session, render, item, history, command-output, attachment, media). Web route `apps/web/src/routes/guest.tsx`. Orchestration commands `thread.guest-share.open/redeem/close`, `thread.guest-message.submit/dismiss`. RPC `guestShare.create`. | `packages/contracts/src/guestShare.ts:119-148`; `guest/http.ts:108-346`; `orchestrationV2.ts:3755-4278` |
| LOC | `guest/` about 1,405, plus `GuestShareDecider.ts` 266. | — |
| Rust | Dropping Connect removes this feature as designed. A replacement would need some public HTTPS ingress, such as Tailscale Funnel (UNVERIFIED fit) or self-hosting. | — |

## 13. Portable handoffs (cross-provider context transfer)

| Aspect | Fact | Evidence |
| --- | --- | --- |
| Purpose | When switching provider mid-thread, forking where the provider can't resume natively, or continuing after a "portable restart", T3 builds a **budgeted history** for the new provider session. | `docs/user/portable-handoffs.md:3-12` |
| Rules | Keep the original request, recent turns and key command outcomes. Never shorten the new prompt. No reasoning, raw tool state or attachments. Omitted history is referenced for retrieval via `t3_thread_read`. Codex gets real historical messages where supported; others get attributed context. | `docs/user/portable-handoffs.md:7-12` |
| Budgets | `T3CODE_CONTEXT_HANDOFF_TOKEN_CAP` default 16,000 (range 1,024–64,000). Imported history capped at 64,000 bytes. Fallback model window 128k, reserving ≥16k tokens or 25%. Estimates: 1 token per UTF-8 byte, 8,192 per image, 4,096 per other attachment. Auto fresh session on overflow. | `docs/user/portable-handoffs.md:18-20` |
| Server | `orchestration-v2/ContextHandoffService.ts` (646), `ContextHandoffDelivery.ts` (175), `modelSwitch.ts`, `ProviderContinuationService.ts` (357). Event `context-handoff.updated`. | `orchestrationV2.ts:2554,3671` |
| Related | Thread migration across machines: `threadHandoff.*` RPCs and the `t3_thread_handoff`/`t3_thread_import` tools (see `docs/user/thread-migration.md`, peer/handoff). | `rpc.ts`; `mcp/toolkits/project/tools.ts:209` |
| Rust relevance | This is the closest existing implementation of the pivot's "convert a session to another harness/model". It works from T3's **own normalized transcript**, not by translating native session files. | — |

## 14. Prompt links

| Aspect | Fact | Evidence |
| --- | --- | --- |
| Purpose | URLs that open a prefilled draft without auto-sending: `https://app.t3.codes/new?prompt=&repo=&provider=&model=&pr=` (prompt ≤8,000 chars) and thread links `https://app.t3.codes/<env>/<thread>?prompt=`. Invisible characters are stripped with a warning. | `docs/user/prompt-links.md:13-39` |
| Where | **Client-only** (hosted web app routing, plus desktop/mobile deep-link handoff). No server RPC. Uses `packages/shared/src/promptLinks.ts` and `apps/web/src/components/promptLinks/*`. | file list; inventory marks it "Partial" Electron |
| Depends on | The hosted `app.t3.codes` origin (not T3 Connect per se) to bounce into desktop/mobile apps. | `docs/user/prompt-links.md:29` |
| LOC | about 1,393 (web + shared). | — |
| Rust/TUI | A TUI could register a URL scheme or accept `t3tui open '<url>'`. The links are hosted-web-centric. | — |

## 15. Voice input (and read-aloud)

| Aspect | Fact | Evidence |
| --- | --- | --- |
| Purpose | Dictation into the composer and comment fields. 5 min max. Optional LLM transcript cleanup. Dictionaries. Microphone ranking. TTS read-aloud is the sibling feature. | `docs/user/voice-input.md`; inventory §11 |
| Where | Choose per client: on-device (Apple Speech in desktop on macOS 26+; on-device iOS/Android), **server-local STT** on a connected environment, or cloud (OpenAI, Grok, OpenRouter with zero-data-retention request, ElevenLabs). | `docs/user/voice-input.md:7-11` |
| Server STT | `transcribe-cpp` 0.6.0 with GGUF models from the `handy-computer/*` catalog (default `handy-computer/parakeet-unified-en-0.6b-gguf`; also Whisper, Canary, Qwen3-ASR, Voxtral and others). Silero VAD. Streaming transcription. GPU/CPU auto. | `speech/model.ts:29`; `speech/catalog.json`; `apps/server/package.json` |
| Server TTS | `onnxruntime-node` (Kokoro, Qwen3-TTS, Piper per composer docs), `speech-rule-engine` for math speech, word alignment. | `speech/LocalSpeechSynthesis.ts`, `MathSpeech.ts`, `SpeechAligner.ts`; `docs/user/composer.md:140` |
| Routes | HTTP `/api/voice/*` (transcribe, models, status, cloud, synthesis, post-process), OpenRouter OAuth callback `/api/voice/cloud/openrouter/callback`. | inventory §11; route grep |
| LOC | `speech/` about 11,426 server, plus `native/apple-speech`, `packages/audio-cpp`, desktop speech. | — |
| Rust | Rust STT/TTS crates exist (whisper-rs, ort for ONNX: UNVERIFIED parity with transcribe-cpp's model set). Capturing a microphone from a TUI is possible (cpal) but unusual. Over SSH the microphone is on the client while the server is remote, which complicates server-side STT. | — |

## 16. Diagnostics (and maintenance)

| Aspect | Fact | Evidence |
| --- | --- | --- |
| Purpose | Live server logs and failures, trace spans, CPU/memory history, child-process list with signal/kill, OTLP export config. Also `t3 trace summary [--since] [--limit]` over rotated `server.trace.ndjson`. | `docs/user/diagnostics.md:15-36` |
| Maintenance | Background activity profiles (Balanced/Performance/Battery saver; git fetch interval, provider health checks), **keep-awake** (`caffeinate` on macOS, `systemd-inhibit` on Linux), continue threads after restart, provider update checks, storage cleanup, DB reclaim. | `docs/user/diagnostics.md:5-13`; `background/KeepAwake.ts:77-88` |
| RPCs | `server.getTraceDiagnostics`, `getProcessDiagnostics`, `getHostResources`, `getProcessResourceHistory`, `getResourceTelemetryHistory`, `retryResourceTelemetry`, `signalProcess`, `checkOtlpEndpoint`, `runStorageCleanup`, `getStorageCleanupReport`, `getDatabaseStorage`, `reclaimDatabaseSpace`, `subscribeResourceTelemetry`. HTTP `/api/observability/v1/traces` (OTLP proxy). | `rpc.ts`; `http.ts:619` |
| LOC | `diagnostics/` 741, `resourceTelemetry/` 5,183, `observability/` 1,368, `background/` 703, `native/resource-monitor`, `cli/trace.ts` 241. | — |
| Rust | Straightforward: `tracing` + `opentelemetry-otlp`, `sysinfo` for process and resource data. | — |

## 17. Telemetry, agent feedback, managed policy

| Feature | Facts | Evidence |
| --- | --- | --- |
| **Product telemetry** | The server sends events to `ingest.t3.codes` under a hashed random install ID (plus a hashed Connect account ID if signed in). Contents: provider, catalog model (or `custom:<driver>`), effort, permission mode, outcomes, durations, token counts. Never prompts or paths. Opt out with `T3CODE_TELEMETRY_ENABLED=false` / `DO_NOT_TRACK=1`. CI disables it by default. Batches carry a UUID and back off. Relay connection traces go to **Axiom** (Connect only). | `docs/user/telemetry.md:5-18`; `docs/internals/08_product-analytics.md`; `telemetry/AnalyticsService.ts` (419); `telemetry/` 1,481 LOC |
| **Agent feedback** | Labs setting Off / When I ask / Automatic. MCP `t3_feedback` sends reports to the T3 team after scrubbing paths, hostnames, remotes and secret-like strings. Optional conversation attachment ≤16 KB after preview. `t3 feedback list`. Table `agent_feedback`. | `docs/user/telemetry.md:20-28`; `feedback/` 1,214; `Migrations/108_AgentFeedback.ts` |
| **Managed policy** | Machine-wide JSON (`/etc/t3code/policy.json` on Linux; macOS profile `com.t3tools.t3code` or `/Library/Application Support/T3Code/policy.json`; Windows GPO/registry or `C:\Program Files\T3Code\policy.json`). `schemaVersion` + `organization` required. `settings.<path>: {value, locked}`. `limits`: `maxRuntimeMode`, `clients` (`desktop`/`local-browser`/`remote`), `connect`, `webhookTasks`, `browserCookieImport`, `previewTunnel`, `worktreeLayoutCommands`, `linkedEnvironments`, `telemetry`, `providers.allowedDrivers`, `providers.instances` (pin env, `binaryPath`, `launchArgs`), `updates.{mode,feedUrl,allowNightly}`. Loaded **at startup only**. The server **refuses to start** on invalid, unknown-key or conflicting policy. CLI: `t3 policy check\|show\|settings\|templates` (generates `.mobileconfig` and ADMX/ADML). | `docs/user/managed-policy.md` (134 lines); `policy/` 2,099 LOC; `cli/policy.ts` 193 |
| Rust | Telemetry is optional and pivot-specific (drop T3's ingest). Policy is a config overlay with locking, easy in Rust. ADMX/mobileconfig generation is niche. | — |

## 18. Outside agents (T3 as an MCP server for external clients)

| Aspect | Fact | Evidence |
| --- | --- | --- |
| Purpose | External clients (Claude Code or Codex in a terminal, ChatGPT, any OAuth MCP client) read projects and threads, launch, message and stop threads, and follow events through `https://<env>/mcp`. | `docs/user/outside-agents.md:3-25` |
| Setup | `claude mcp add --transport http t3 https://<env>/mcp` + `claude mcp login t3`; `codex mcp add t3 --url …` + `codex mcp login t3`. ChatGPT: custom remote MCP with OAuth, no client ID. **Cloud assistants need T3 Connect** (public HTTPS). | `docs/user/outside-agents.md:9-25` |
| Access tiers | Read only; Supervised → Full access (managing workflow runs or approval-skipping modes needs Full). 30-day sign-ins, revocable. | `docs/user/outside-agents.md:29-33` |
| Host scripts | `t3 thread start\|send --wait\|show\|configure\|list` on the server machine without OAuth (`--json`, exit codes 1 = failure/stop, 2 = waiting for input). | `docs/user/outside-agents.md:43-58`; `cli/thread.ts` (1,337) |
| Rust | Same as 8a/8c. The CLI-as-MCP-client pattern (`cli/workflow.ts`, `cli/thread.ts`) means one tool layer serves agents, external clients and the CLI. | — |

## 19. SnapShots (Electron-only)

Desktop global hotkey (default: both Shift keys) captures any OS window plus app name, title and optional accessibility tree, and attaches it to the draft. Runs on macOS (Screen Recording and Accessibility permissions), Windows, and Linux **Wayland only** (GNOME extension, KDE Plasma 6 helper, Hyprland, Niri, portal fallback; X11 unsupported). Client/Electron only, with no server RPC. `apps/desktop/src/snapShot/` about 7,073 LOC plus `native/hyprland-snap-shot`, `native/kde-snap-shot`. Evidence: `docs/user/snap-shot.md`; inventory §14. **Rust/TUI:** out of scope for a TUI. A Tauri desktop app could reimplement it (native capture crates; per-compositor work dominates).

## 20. Custom frontends (Electron-only)

Desktop **View → Use Custom Frontend…** points the Electron window at a Vite dev URL (needs T3's Vite plugin) or a built `apps/web/dist` folder, with hash routing, the desktop bridge supplying the backend address, and Connect sign-in reuse. There is a fingerprint check for LAN/Tailscale dev servers and a **Restore Bundled Frontend** recovery option. `apps/desktop/src/app/DesktopCustomFrontend.ts` (214). Evidence: `docs/user/custom-frontends.md`. **Rust:** specific to the Electron/React architecture. Not applicable to a TUI. The Tauri analogue would be loading a custom web bundle.

## 21. T3 Connect: exactly what depends on it

T3 Connect = Clerk identity + a Cloudflare Worker relay + managed **cloudflared** tunnels (post-quantum mode). The relay brokers links, DPoP-bound bootstrap credentials and tunnel allocations, and is *not* in the data path except for webhook forwarding (`docs/internals/06_t3-connect.md:1-53`; `apps/server/src/cloud/` about 11,545 LOC; `cloud/ManagedEndpointRuntime.ts:57-117`).

| Feature | Dependency on Connect | Evidence |
| --- | --- | --- |
| Remote access with no port-forwarding / public tunnel hostname | **Hard** (it *is* Connect). Alternatives: LAN, Tailscale (incl. Tailscale HTTPS), SSH, VPN, public URL routes. | `docs/user/remote-access.md:5-48` |
| Account-based device discovery ("sign in on other devices, all envs appear"), device approval (`requireConnectDeviceApproval`), host requests (`t3 connect --for`), host count caps (3 free / 10 Pro / 100 Premier via T3 Chat link) | **Hard** | `docs/user/remote-access.md:11-35`; `06_t3-connect.md:27-33,71-86` |
| Hosted web app `app.t3.codes` connecting to a host | Needs HTTPS, from **either** Connect or Tailscale HTTPS. | `docs/user/remote-access.md:41` |
| Mobile push notifications, Live Activities, Agent Activity widget | **Hard**: "direct/Tailscale connections alone do not deliver background push". The server publishes activity to the relay (`AgentAwarenessRelay.ts`, 1,151). Setting "Publish agent activity". | `docs/user/mobile-notifications.md:7-9`; `relay/AgentAwarenessRelay.ts` |
| Guest links | **Hard** (share bound to the Connect hostname). | §12 |
| Stable public webhook URLs; offline hold of webhook deliveries (24 h) | **Hard** for the URL and hold. Without Connect only the path is shown. | §3 |
| Outside agents from **cloud** assistants (ChatGPT, Claude.ai); hosted OAuth approval page | **Hard** for cloud clients (need public HTTPS). Local CLI clients work over `localhost`/`https`. | `docs/user/outside-agents.md:9-11`; `auth/mcpOAuthHttp.ts:86-101` |
| Welcome-page phone setup (QR + Connect sign-in) | **Soft**: pairing-code fallback. | `docs/user/welcome-page.md:32` |
| "Pair directly" routes discovered through Connect | Created *over* a Connect session, then independent. | `docs/user/remote-access.md:48`; `06_t3-connect.md:43-49` |
| Relay connection traces (Axiom); hashed Connect account ID in telemetry | Only when Connect is used. | `docs/user/telemetry.md:7,18` |
| Linked environments, delegation to other machines, thread handoff | **Not inherently**: peer links work over any reachable route (pairing). Codex/remote docs show LAN/Tailscale work. (Whether every peer feature works without Connect: UNVERIFIED in detail.) | `docs/user/remote-access.md:46-131`; `apps/server/src/peer/` |
| Device video streaming | Works over LAN, Tailscale **or** Connect (needs HTTPS or localhost for live video). | `docs/user/devices.md:32` |
| Prompt links | Depend on the hosted `app.t3.codes` site, not Connect. | §14 |
| Policy | `limits.connect:false` disables Connect but keeps LAN/Tailscale. | `docs/user/managed-policy.md:107-108` |

## 22. Welcome page (onboarding)

| Aspect | Fact | Evidence |
| --- | --- | --- |
| Purpose | First-run flow: optional Connect sign-in, **agent setup** (install the vendor CLI with the vendor's installer, sign in, paste code; "Set up all"), phone pairing, **project + conversation import** from Claude Code, Codex and Pi histories. | `docs/user/welcome-page.md` |
| Import limits | Repos active in the last 30 days with ≥3 conversations are preselected. Keeps the first prompt plus recent messages (≤200), no tool activity. Skips files >4 GiB, sessions >32 MiB or >100k records. ≤100 conversations and 4 GiB per project per pass. | `docs/user/welcome-page.md:36-47` |
| Server | `agentSessions.scan/import` → `project/AgentSessionScanner.ts` (2,565), `AgentSessionImporter.ts` (615). `provider.install.*` / `provider.auth.*` → `provider/VendorCliInstallation.ts`, `ProviderAuthService.ts`, per-vendor auth/install files. | `rpc.ts`; `apps/server/src/project/`, `provider/` |
| Client | Web UI only (hosted `app.t3.codes` skips it). | `docs/user/welcome-page.md:8` |
| Rust relevance | The session scanner (reading other harnesses' native histories) is directly reusable knowledge for "unified session search across harnesses". | — |

## 23. Themes (appearance)

| Aspect | Fact | Evidence |
| --- | --- | --- |
| Client themes | Built-in and custom palettes, VS Code theme import, custom CSS, background images, fonts. Client-only (web/desktop). Mobile has its own. | `docs/user/appearance.md:10`; inventory §14 |
| **Environment themes (server)** | JSON files in `<userdata>/themes/<id>.json`, plus an optional same-name image ≤16 MB. The server watches them and publishes them to clients. `t3 theme set\|clear\|show`. Agents in Full access on the same machine can restyle via `t3_theme_read`/`t3_theme_set`. Hosted `app.t3.codes` and remote connections do not apply them. | `docs/user/appearance.md:46-85`; `apps/server/src/environmentTheme.ts` (577); `mcp/toolkits/theme/*` (157); `cli/theme.ts` (596) |
| RPC | `subscribeServerConfig`/`server.getConfig` (`defaultTheme`, `defaultAppearance`), `subscribeHtmlPreviewTheme`. | inventory §14; `rpc.ts` |
| Rust/TUI | CSS-based. A TUI needs its own theme model (terminal palette). Environment themes are not transferable as-is. | — |

## 24. Notifications

| Aspect | Fact | Evidence |
| --- | --- | --- |
| Desktop/web | OS notifications, sounds, dock badge for threads needing approval or input or finished. **Client-only** (`ThreadNotificationCoordinator.tsx`, 543). Reports activity to the server via `server.reportClientActivity` (used by `background/BackgroundPolicy.ts`). | inventory §14; `apps/web/src/components/ThreadNotificationCoordinator.tsx` |
| Mobile | Push, Live Activities, widgets. **Requires Connect** (§21). The server publishes via `AgentAwarenessRelay`, re-publishing within 10 min because the relay marks Live Activities stale. | `relay/AgentAwarenessRelay.ts:1-12` comments; `docs/user/mobile-notifications.md` |
| Server-side signal source | Milestones hub (turn/approval/guest/PR/workflow) also feeds MCP Events. | `milestones/` (670) |
| Rust/TUI | TUI: bell / OSC 9 / OSC 777 (client-side). Mobile push without Connect would need the Tauri mobile app with its own push provider (APNs/FCM) or a self-hosted relay such as ntfy (UNVERIFIED design). | — |

## 25. Question attachments

Files can be attached or pasted into answers to agent questions that accept custom text: ≤100 files per answer set, composer size limits, uploaded to the thread's environment, and the agent receives **saved file paths**. Per-question drafts. Cleaned up on revert or delete. Needs an up-to-date server. Server side reuses the attachment upload path (`attachments.createUploadUrl`, HTTP `/api/attachments/upload`, `http.ts:785`). The rest is client UI. Evidence: `docs/user/question-attachments.md`. Rust: small, reusing attachment storage. In a TUI, attaching means typing a path.

## 26. Delegation / orchestrator (subagents across providers)

| Aspect | Fact | Evidence |
| --- | --- | --- |
| Two kinds | **T3-delegated** (`delegate_task`: any provider or model, optional isolated git worktree, optional linked machine; interactive child thread with its own composer) vs **provider-native subagents** (Claude, Codex, Grok, Antigravity, fx, Pi; read-only, with approvals bubbling to the parent). | `docs/user/subagents.md:5-12` |
| Tools | `orchestrator_capabilities` (providers, models, options, runtime modes), `delegate_task`, `task_status` (`workState`: working / waiting_for_children / result_available), `task_cancel`, `create_threads` (top-level siblings), `t3_thread_launch`, `t3_thread_send` (auto/queue/steer/restart), `t3_thread_wait`, `t3_thread_read`, `t3_background_wait`. | §8a table |
| Rules | A child can never exceed the parent's permission mode. Stopping the parent stops children. Subagents can't watch PRs. Linked-machine delegation runs a regular thread there and wakes the parent on completion. `@model` / `@model:provider` mention hints. | `docs/user/subagents.md:12-21`; `mcp/delegatedTaskModes.ts` |
| Server | `OrchestratorMcpService.ts` (4,368), orchestration commands `delegated_task.request`, `.wake-policy`, `.completion-delivery.*`, `.remote.request/start/complete/stop` inside `Orchestrator.ts` (19,831 total; delegation is a slice of it). `DelegatedTaskQuestionReactor.ts` (280), `NotificationMailbox.ts` (wakes the parent), `NativeChildWorkQuery.ts` (127), `peer/RemoteDelegation.ts` (1,188). | `orchestrationV2.ts:4196-4431` |
| Rust hard parts | Cross-harness delegation needs a uniform child-thread abstraction plus a "wake the parent harness mid-session" mechanism per harness (injecting a message or steer into Claude, Codex and the others). This is the same capability the pivot's harness-wrapper needs. | — |

## 27. Thread search

| Aspect | Fact | Evidence |
| --- | --- | --- |
| Purpose | Search threads by title, branch, PR, project, then message text (command palette `mod+k`; find-in-thread). | inventory §14; `mcp/toolkits/thread/tools.ts:215` |
| Index | SQLite **FTS5** virtual table `orchestration_v2_message_search` with `tokenize = 'trigram remove_diacritics 1'`. Falls back to a scan when FTS5 trigram is unavailable or for 2-character CJK words. Archived, deleted and departed threads are kept out of the index. Webhook URL tokens are stripped from indexed text. | `Migrations/069_ThreadMessageSearch.ts:24-28`; `orchestration-v2/messageSearchIndex.ts:349,404`; `ThreadSearch.ts:84,196-205,366-432,737` |
| RPCs | `orchestration.searchThreads`, `orchestration.searchThread`, `orchestration.searchThreadStream`. MCP `t3_thread_search` (skips subagent threads; "not exhaustive"). | `orchestrationV2.ts:4566+`; `rpc.ts:2330` |
| LOC | `ThreadSearch.ts` 1,019 + `messageSearchIndex.ts` 431. | — |
| Rust | `rusqlite` with bundled SQLite includes FTS5. Trigram tokenizer availability depends on the SQLite version (≥3.34; UNVERIFIED for the bundled feature flags). Searching **across harness-native sessions** (the pivot goal) is a bigger problem: the index must be fed from per-harness readers (see §6 and §22). | — |


---

## 28. Summary table

LOC is approximate server-side non-test TypeScript unless noted. "Connect" means dependency on T3 Connect (which the pivot drops). "TUI-relevant" is a factual note on what a terminal client can display, not a scope decision.

| # | Feature | Server vs client | Key RPCs / routes / tools | Approx LOC | Persistence | External deps | Connect | Rust hard part (main one) |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 1 | Workflows engine | Server (+ inbox UI) | `workflows.*` (10), MCP `t3_workflow`, `t3 workflow …`, `/api/hooks/*` | 9.5k + Effect cluster/workflow | 13 `workflow_*` tables + engine journal (SQLite) | Effect 4.2 `effect/workflow`+`effect/cluster`, Node module hooks/type stripping, trackers | No (hooks' public URL: yes) | TS workflow files executed in-process with deterministic replay; needs an embedded JS runtime or a new DSL; durable engine (duroxide etc. are preview) |
| 2 | Scheduled tasks | Server | `scheduledTasks.*` (8), MCP `schedule_task` etc. | 3.9k | `scheduled_tasks` + 4 webhook tables | none beyond server | No | Easy; gate script, thread modes, timezone-aware fixed times |
| 3 | Webhooks | Server (+ relay) | `POST /api/hooks/<id>/<token>` | in 2/1 (~600 helpers) | dedupe/pending/delivery tables | HMAC | **Yes** for public URL + 24 h offline hold | Ingress without Connect (BYO tunnel) |
| 4 | Triage | Server + CLI | `server.prepareTriage`, `t3 triage` | 0.6k + 0.3k CLI | session files | git, agent CLIs | No | Trivial; T3-repo-specific |
| 5 | Secrets | Server (+ card UI) | `secrets.answerRequest`, `server.checkSecretSource`, MCP `request_secret` | ~1.4k + 0.4k pkgs | `userdata/secrets/*.bin` (0600) | `op` CLI (1Password; desktop, service account, Connect) | No | No official 1Password Rust SDK; shell to `op` or use Connect REST |
| 6 | Usage + limit sources | Server (+ dashboards) | `server.getUsageSummary`, `refreshUsageRates`, `provider.consumeResetCredit` | 5.9k + 1.4k probes | JSON scan cache, rates cache (92-day retention) | 7 vendors' transcript formats, LiteLLM prices, CLIProxyAPI, HTTP sources, Claude SDK `get_usage` | No | Per-harness transcript parsers (shared with cross-harness session search) |
| 7 | Text generation | Server | `server.listTextGeneratorModels`, settings | 2.6k | settings | OpenAI-compatible / Anthropic HTTP, or agent sessions | No | Easy |
| 8a | MCP server for agents | Server | `/mcp` (Streamable HTTP), 102 tools, MCP Events | mcp/ 22.7k (toolkits 9.1k) | sessions in memory; milestones buffer (1,000) | Effect `ai/McpServer` + **local patch** (events, 2026-07-28) | No | rmcp coverage of events/Apps/AS unverified; harness quirks (Code Mode, ToolSearch deferral, ACP stdio bridge) |
| 8b | MCP server mgmt for agents | Server | `tools.list`, `tools.agentMcpServers`, MCP `t3_mcp_server_*` | (in mcp/) | `settings.json` + secret store | reads agents' own MCP configs | No | Per-harness injection matrix (Pi/Muse unsupported) |
| 8c | MCP OAuth (AS + client + gateway) | Server | `/oauth/mcp/*`, `/.well-known/*`, `mcpGateway.*`, `provider.mcpSignIn.*`, `/mcp/up/<name>` | ~2.8k | signing key + tokens in secret store | none | Hosted approval page only | OAuth AS with stateless DCR + PKCE; verbatim MCP proxy |
| 9 | Browser / previews | Hybrid (Electron-heavy) | `preview.*` (9), `/api/preview-stream`, `/api/preview/tunnel`, 12 `preview_*` + 2 `t3_preview_*` tools | 10.2k + desktop | browser profiles/artifacts dirs | chrome-headless-shell (~120 MB), playwright-core | No | No Rust Playwright (CDP crates); a TUI can't show live tabs |
| 10 | Devices | Hybrid | `device.*` (10), `/api/devices*`, `/api/device-hub/*`, `device_*` tools | 9.5k | settings | Node tools `agent-device` 0.22.0, `expo-device-hub` 0.26.1, Xcode/Android SDK/ffmpeg, Simlock, Expo EAS | No | Depends on Node tooling; video is GUI-only |
| 11 | HTML renders | Server (+ sandboxed client view) | `html_preview`, `html_render` | 1.6k | HTML files in attachments dir | headless Chrome, SOCKS5 anti-SSRF proxy | No | Display in a TUI (image protocol or open externally) |
| 12 | Guest links | Server + hosted web | `guestShare.create`, `/api/guest/*` | 1.7k | thread guestShare state | — | **Hard yes** | Removed with Connect; needs a public ingress design |
| 13 | Portable handoffs | Server | (implicit on provider switch/fork), `threadHandoff.*` | ~1.2k | orchestration events | — | No | Budgeted, provider-neutral transcript is the basis for "convert session to another harness" |
| 14 | Prompt links | Client-only | none (URL routing) | 1.4k web/shared | — | hosted `app.t3.codes` | No (hosted web) | URL scheme registration for a TUI |
| 15 | Voice input / TTS | Hybrid | `/api/voice/*` | 11.4k + native | model files | transcribe-cpp (GGUF), onnxruntime-node, Apple Speech, cloud STT/TTS | No | Native ML runtimes; the microphone is on the client, away from the server |
| 16 | Diagnostics / maintenance | Server | `server.get*Diagnostics`, `signalProcess`, OTLP, storage cleanup | ~8k | trace ndjson, resource history | OTLP, caffeinate/systemd-inhibit | No | Easy (tracing/otel/sysinfo) |
| 17a | Telemetry | Server | — (outbound to `ingest.t3.codes`, Axiom) | 1.5k | anonymous-id | T3 ingest | Partly (relay traces) | Drop or replace |
| 17b | Agent feedback | Server | `agentFeedback.answerRequest`, MCP `t3_feedback` | 1.2k | `agent_feedback` table | T3 ingest | No | Drop or replace |
| 17c | Managed policy | Server (+ CLI) | `t3 policy *`, read via config | 2.1k + 0.2k | OS policy file/MDM/registry | — | Can disable Connect | Easy config overlay |
| 18 | Outside agents | Server | `/mcp` + OAuth, `t3 thread …` | (in 8a/8c) + 1.3k CLI | auth sessions | — | **Yes** for cloud assistants | Same as 8a/8c |
| 19 | SnapShots | **Electron-only** | DesktopBridge only | 7.1k desktop + native | — | OS capture APIs per compositor | No | N/A to TUI; Tauri rewrite per platform |
| 20 | Custom frontends | **Electron-only** | DesktopBridge only | 0.2k | — | Vite plugin | Reuses sign-in | N/A to TUI |
| 21 | T3 Connect | Server + cloud relay | `cloud.*`, `/api/connect/*`, `t3 connect` | cloud/ 11.5k + relay infra | link state, keys | Clerk, Cloudflare Worker/Durable Objects, cloudflared | — | Dropped by the pivot; see dependency table §21 |
| 22 | Welcome page | Client UI + server | `agentSessions.scan/import`, `provider.install.*`, `provider.auth.*` | 3.2k scan/import + provider install/auth | imported threads | vendor installers, Claude/Codex/Pi histories | Soft (phone QR) | Reading other harnesses' native histories (shared with session search) |
| 23 | Themes | Client (+ server env themes) | `server.getConfig`, `t3_theme_*`, `t3 theme` | 0.6k + 0.6k CLI | `userdata/themes/*.json` | CSS | No | CSS themes don't map to a terminal palette |
| 24 | Notifications | Client (desktop/web); mobile via relay | `server.reportClientActivity`; relay publish | 1.2k relay + 0.5k web | — | APNs/FCM via relay | **Yes** for mobile push | TUI: bell/OSC; mobile push needs its own provider |
| 25 | Question attachments | Client UI + attachment upload | `attachments.createUploadUrl`, `/api/attachments/upload` | small | attachments dir | — | No | Easy (path entry) |
| 26 | Delegate / orchestrator | Server | `delegate_task`, `task_*`, `orchestrator_capabilities`, `t3_thread_*`, `delegated_task.*` commands | 4.4k MCP service + slice of 19.8k Orchestrator + 1.2k remote | orchestration events/projections | all provider adapters | No (remote via peer links) | Uniform child-thread + parent-wake across heterogeneous harnesses |
| 27 | Thread search | Server | `orchestration.searchThreads/searchThread/searchThreadStream`, `t3_thread_search` | 1.5k | FTS5 trigram table | SQLite FTS5 | No | Cross-harness indexing; FTS5 trigram availability in bundled SQLite |

## 29. Unverified / open items

- Names of the `effect/cluster` engine's own journal tables and their schema (`WorkflowEngine.ts` relies on the library to create them).
- Whether `rmcp` 3.x implements the MCP Events extension (SEP-3415), MCP Apps, or authorization-server helpers (stateless DCR).
- Maturity of Rust CDP crates (`chromiumoxide`, `headless_chrome`) for streaming and automation parity with playwright-core.
- Parity of Rust STT/TTS crates with `transcribe-cpp`'s GGUF model catalog and the onnxruntime TTS voices.
- Whether every peer-link feature (linked environments, remote delegation, thread handoff) works with no Connect account. Docs imply yes over LAN/Tailscale pairing, but I did not trace every code path.
- Whether Claude/Codex reset-credit endpoints (`api.anthropic.com/api/oauth/usage`, Codex resets) are public or supported APIs.
- Obelisk's licence (AGPL per a mirror listing) and the exact current versions of duroxide and durare.
- Line numbers quoted for `rpc.ts` WS_METHODS entries are approximate (the method map spans `rpc.ts:519-790`).

## Appendix A: server LOC by directory

`apps/server/src/<dir>`, non-test `.ts` lines (the top-level `*.ts` files in `src/`, e.g. `ws.ts` at 4,920 lines, are not included).

| Directory | LOC |
| --- | --- |
| `orchestration-v2` | 140307 |
| `provider` | 36964 |
| `mcp` | 22677 |
| `vcs` | 18568 |
| `cli` | 11717 |
| `cloud` | 11545 |
| `speech` | 11426 |
| `persistence` | 10260 |
| `preview` | 10163 |
| `workflows` | 9514 |
| `device` | 9497 |
| `project` | 9026 |
| `peer` | 8459 |
| `workspace` | 8145 |
| `pullRequest` | 7187 |
| `auth` | 7151 |
| `git` | 6088 |
| `usage` | 5924 |
| `terminal` | 5726 |
| `resourceTelemetry` | 5183 |
| `scheduledTasks` | 3880 |
| `process` | 3542 |
| `textGeneration` | 2573 |
| `assets` | 2330 |
| `policy` | 2099 |
| `sourceControl` | 1815 |
| `issue` | 1645 |
| `htmlRender` | 1620 |
| `telemetry` | 1481 |
| `guest` | 1405 |
| `observability` | 1368 |
| `mcpApps` | 1336 |
| `environment` | 1302 |
| `feedback` | 1214 |
| `relay` | 1208 |
| `checkpointing` | 863 |
| `diagnostics` | 741 |
| `background` | 703 |
| `milestones` | 670 |
| `triage` | 643 |
| `secrets` | 565 |
| `desktopUpdate` | 317 |
| `review` | 154 |
| `testUtils` | 129 |
| `scheduling` | 92 |
| `utils` | 37 |

## Sources (web)

- [modelcontextprotocol/rust-sdk (rmcp)](https://github.com/modelcontextprotocol/rust-sdk), [rmcp README](https://github.com/modelcontextprotocol/rust-sdk/blob/main/crates/rmcp/README.md), [crates.io rmcp](https://crates.io/crates/rmcp)
- [SEP-3415 Events Extension](https://modelcontextprotocol.io/seps/3415-events-extension), [ext-events](https://github.com/modelcontextprotocol/ext-events)
- [MCP Apps ext-apps](https://github.com/modelcontextprotocol/ext-apps)
- [microsoft/duroxide](https://github.com/microsoft/duroxide), [durare](https://docs.rs/durare/latest/durare/), [smol-workflow-engine](https://docs.rs/smol-workflow-engine/latest/smol_workflow_engine/), [Obelisk](https://www.everydev.ai/tools/obelisk)
- [1Password build integrations](https://www.1password.dev/get-started/build-integrations), [corteq-onepassword](https://docs.rs/corteq-onepassword/latest/corteq_onepassword/), [sunfmin/opcore](https://github.com/sunfmin/opcore)
- [CLIProxyAPI management API v8](https://github.com/router-for-me/CLIProxyAPI/blob/main/docs/management-api-v8.md), [help.router-for.me management API](https://help.router-for.me/management/api)
- [Simlock](https://incubator.callstack.com/simlock/)

## Verification

Adversarial re-check done 2026-12-14 against `/tmp/t3code-research/repo` (tag `v0.1.16`), the installed `t3` v0.1.16 and crates.io.

**Claims checked (30):**

| # | Claim | Result |
|---|---|---|
| 1 | 252 `WS_METHODS` | **Corrected** to 251 (plus 23 orchestration methods = 274) |
| 2 | "about 285 optional keys" in settings.ts | **Clarified**: 285 is the count of `optionalKey`/`optional` occurrences in the whole file. `ServerSettings` has 99 top-level keys |
| 3 | Effect 4.2.0; local patch of 4,085 lines for the MCP Events extension (SEP-3415) | Confirmed (`pnpm-workspace.yaml:79,308`; `wc -l patches/effect@4.2.0.patch`) |
| 4 | Workflows engine = `ClusterWorkflowEngine` + `SingleRunner.layer({runnerStorage:"sql"})`, memory fallback | Confirmed (`WorkflowEngine.ts:5,11,1698-1701`) |
| 5 | Sweep every 15 s | Confirmed (`WorkflowEngine.ts:88`) |
| 6 | Saving/deleting workflow definitions needs `terminal:operate` | Confirmed (`packages/contracts/src/clientRpcPermissions.ts:98`; `workflows.getDefinition` needs `filesystem:read`, `RpcAuthorization.ts:151`) |
| 7 | CLI drives workflows through the `t3_workflow` MCP tool | Confirmed (`cli/workflow.ts:69,96,140`) |
| 8 | 10 `workflows.*` RPCs (names) | Confirmed |
| 9 | 13 `workflow_*` tables | Confirmed by `CREATE TABLE` grep. File 01 said ≈14; that file was corrected |
| 10 | Workflows LOC 9,514 | Confirmed |
| 11 | Scheduled-task interval min 60,000 ms; thread modes `new_thread\|continue\|fresh_session`; ≤16 filters | Confirmed (`scheduledTask.ts:25,132,244`) |
| 12 | Scheduled-task tables (`scheduled_tasks` + 4 webhook tables) | Confirmed |
| 13 | Webhook public URL is non-null only with a Connect relay hook base | Confirmed (`ScheduledTaskService.ts:434-444`) |
| 14 | Webhook body cap 1 MiB, the relay enforces the same | Confirmed (`webhookRoute.ts:20-21`) |
| 15 | Only 1Password exists as a secret provider; `op read --account --no-newline`; 45 s timeout | Confirmed (`secret-provider-definitions/src/registry.ts`; `driver.ts:15,35`) |
| 16 | `TextGeneratorKind = openaiCompatible\|anthropic` | Confirmed (`settings.ts:1014`) |
| 17 | Deferring clients list only `orchestrator_capabilities, delegate_task, task_status, tool_search` (+`tool_call`); results capped at 10; schemas at 8 KB | Confirmed (`McpToolExposure.ts:5-21`; the cap is 8,000 bytes) |
| 18 | 101 `Tool.make` tools + `tool_call`; per-toolkit counts (orchestrator 22, pullRequests 18, preview 12, thread 9, issues 8, project 8) | Confirmed (98 literal names + 3 constant names) |
| 19 | Schedule tools in `orchestrator/tools.ts:178-215` and `thread/tools.ts:243` | Confirmed |
| 20 | MCP injection: "Muse and Pi are not supported"; `disabledSkills` only for Claude/Codex/OpenCode; gateway off → only Claude/Codex use `oauth` | Confirmed (`docs/user/tools.md:49-87`). Nuance: Pi *does* get T3's own MCP server through a Pi extension (`provider-pi/src/server/mcpInjection.ts`). Only user-configured `mcpServers` are unsupported for Pi |
| 21 | Agent-MCP discovery reads Claude, Codex, Grok Build, Kiro, Antigravity, fx configs | Confirmed (`docs/user/tools.md:10-14`) |
| 22 | MCP OAuth: signing key `mcp-oauth-signing-key`, PKCE S256 required, codes 60 s, ≤10 redirect URIs, scopes `orchestration:read/operate` | Confirmed (`McpOAuth.ts:55-69,104,410-414`) |
| 23 | Cloud assistants need Connect; OAuth needs `https://` or `localhost` | Confirmed (`docs/user/outside-agents.md:9-11`) |
| 24 | Milestone buffer 1,000 events | Confirmed (`MilestoneEvents.ts:23`) |
| 25 | `playwright-core` 1.64.1; `agent-device` 0.22.0; `expo-device-hub` 0.26.1 | Confirmed |
| 26 | Guest links: 24 h, ≤4 files / 10 MB, 20 MB pending, require Connect | Confirmed (`docs/user/guest-links.md:7-20`) |
| 27 | Usage scan cache `usage-scan-cache-v18.json` | Confirmed (`usageScanCache.ts:21`) |
| 28 | Keep-awake via `caffeinate` / `systemd-inhibit`; relay Live Activity stale after 10 min | Confirmed (`KeepAwake.ts:77-88`; `AgentAwarenessRelay.ts:209`) |
| 29 | "Nothing subscribes to GitHub App events" | Consistent: no `X-GitHub-Event` handling outside webhook templating. The `github_app_client_id` feature flag is for sign-in only (`FeatureFlags.ts:17-18`) |
| 30 | rmcp 3.13.0 | **Updated** to 3.14.0 (released 2026-12-14) |

**Corrections made:** #1, #2 and #30 in §0 and §8 (in place).

**Residual doubts:**
- Third-party facts about duroxide, durare, Obelisk, 1Password Rust crates and SEP-3415 status were not re-fetched.
- The table of 102 tools in §8a was checked by count and toolkit only. The readonly/gate columns were not re-derived tool by tool.
- The HTTP route lists for voice and devices come from a route-literal grep; the handlers were not traced.
- Missing area: none major. The public ACP Registry (46 agents incl. Gemini CLI, Amp and Copilot; see `01-t3-server-core.md` §4) belongs with §26 delegation. A registry agent is a delegation target like any other provider.
