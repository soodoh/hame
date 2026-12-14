# 01 — T3 server core inventory (T3 Code v0.1.16)

These are facts for planning a Rust reimplementation of the T3 Code server. They contain no decisions.
Source: `/tmp/t3code-research/repo` at tag `v0.1.16`. Paths are relative to the repo root unless they start with `/`.
Prior research reused: `origin/research/gui-feature-inventory:research/04-gui-feature-inventory.md` (162 GUI features, RPC-to-feature mapping) and `origin/research/client-runtime-on-bun:research/02-client-runtime-on-bun.md` (pairing/DPoP/terminal client facts). They are not repeated here.

## How the LOC were counted

- **prod LOC** = `wc -l` over `*.ts`/`*.tsx`, leaving out `*.test.ts`, `*.testkit.ts`, `*.fixture.ts`, `testkit/`, `testing/`, `story/`, `fixtures/`, `testUtils/` and `testFixtures/`. The script is `/tmp/rust-pivot-facts/scripts/loc.sh`.
- **all LOC** = every `*.ts` file, tests included.
- Blank and comment lines are counted, so treat all figures as approximate.

## 0. Headline numbers

| Metric | Value | Source |
|---|---|---|
| `apps/server/src` `.ts` files | 1,699 | `find apps/server/src -name '*.ts'` |
| `apps/server/src` all LOC | 763,050 | wc |
| `apps/server/src` non-test LOC (only `*.test.ts` excluded) | 410,414 | wc |
| `apps/server/src` **prod LOC** | **379,796** | loc.sh |
| Packages used only by the server (provider-*, effect-acp, effect-codex-app-server, source-control-*, issue-tracker-*, tailscale, secret-provider-*), prod | 234,659 | loc.sh |
| ...of which is generated protocol schema | ~78.5k (`effect-codex-app-server/src/_generated` 57,799; `effect-acp` `*generated*` 20,666) | wc |
| Shared with clients: `packages/contracts` / `packages/shared` | 36,797 / 43,335 | loc.sh |
| **Server plus server-only packages, prod** | **≈614k** (≈536k without generated schema) | sum |
| WS RPC methods (`WsRpcGroup`) | **274** = 251 in `WS_METHODS` + 23 in `ORCHESTRATION_V2_WS_METHODS` | `packages/contracts/src/rpc.ts:519-790`, `:2698-2973`; `packages/contracts/src/orchestrationV2.ts:4566-4590` |
| Client orchestration commands (sent through `orchestration.dispatchCommand`) | **60** | `orchestrationV2.ts:3687-4248` |
| Server-only internal commands | 22 | `orchestrationV2.ts:4252-4561` |
| Domain event types | 24 | `orchestrationV2.ts:2411-2565` |
| Outbox effect types | 18 | `apps/server/src/orchestration-v2/EffectOutbox.ts:36-148` |
| MCP tools the server exposes to agents | **101** unique tool names in production code (98 literal `Tool.make("…")` names + 3 constant names `tool_search`, `send_to_user`, `html_render`), plus the proxy-mode `tool_call` = 102. The earlier figure of 115 counted tools defined in `*.test.ts` files (verified 2026-12-14) | `apps/server/src/mcp/toolkits/*/tools.ts` (17 toolkit dirs); `apps/server/src/peer/RemoteDelegation.ts:79` re-declares `orchestrator_capabilities`; `mcp/McpToolExposure.ts:5-6` |
| SQLite migrations | 135 numbered (`001`–`135`) + 11 OrchestrationV2 foundation files | `apps/server/src/persistence/Migrations/` |
| Built-in provider drivers | 10 | `apps/server/src/provider/builtInDrivers.ts:31-42` |

Note: prior research (`04-gui-feature-inventory.md`, line 3) reported 252 + 23 = 275 RPCs and 62 commands. A recount of the literal `key: "value"` entries gives **251** `WS_METHODS` entries; `WsRpcGroup` lists **274** `Ws*Rpc` members, and the `OrchestrationV2Command` union has **60** `Schema.Struct` members. The difference may come from counting methods, which can span several lines, and the 22 internal commands differently.

## 1. `apps/server/src` tree

Columns: number of non-test files, number of test files, prod LOC, all LOC.

| Dir | files | tests | prod LOC | all LOC | Area |
|---|---|---|---|---|---|
| `orchestration-v2/` | 370 | 114 | 111,163 | 281,014 | Orchestrator, projections, event sink, effect worker, provider runtime, **Claude/Codex/Antigravity adapters** (`Adapters/`), checkpoints, PR watch, thread search. Also holds `testkit/fixtures/*` (~100 recorded provider replays) |
| `provider/` | 94 | 69 | 36,823 | 69,886 | Provider instance registry, drivers (`Drivers/`), auth, install/update, model catalog/manifest, usage limits, Antigravity ACP support (`acp/`) |
| `mcp/` | 66 | 39 | 22,547 | 45,375 | The T3 MCP server that agents and outside clients use (`/mcp`). 17 toolkit directories under `mcp/toolkits/` |
| `vcs/` | 19 | 8 | 18,399 | 34,044 | Git driver (git CLI), worktrees, refs, status broadcaster, checkout cache |
| `cli/` | 36 | 25 | 11,717 | 18,704 | `t3` CLI (serve/up/pair/auth/service/update/doctor/connect/thread/project/workflow...) |
| `cloud/` | 29 | 25 | 11,545 | 19,493 | T3 Connect (relay link, managed cloudflared tunnel), service launcher client, self-update, boot service |
| `speech/` | 35 | 17 | 11,426 | 15,469 | Voice input/transcription, TTS (out of scope here) |
| `preview/` | 14 | 12 | 10,163 | 18,153 | Server-hosted headless Chromium browser tabs, preview tunnel |
| `persistence/` | 166 | 26 | 10,208 | 13,815 | SQLite layer, migrations, event store, auth tables |
| `workflows/` | 16 | 5 | 9,514 | 15,637 | Workflow engine (adjacent) |
| `device/` | 20 | 16 | 9,497 | 15,873 | iOS/Android device hub (out of scope) |
| `project/` | 18 | 13 | 9,026 | 16,158 | Projects, cloning, `t3.json`, setup scripts, worktree setup, **native agent-session import** |
| `peer/` | 16 | 11 | 8,208 | 18,842 | Linked environments (peer links), remote delegation, **cross-machine thread move** (`handoff/`) |
| `workspace/` | 16 | 7 | 7,947 | 12,287 | Workspace FS/search (fff), task folders (multi-repo worktrees), layout-command approvals |
| `pullRequest/` | 14 | 9 | 7,187 | 12,824 | PR service, watch, review guides, viewed files |
| `auth/` | 17 | 11 | 7,112 | 11,788 | Sessions, pairing, DPoP, per-RPC authorization, MCP OAuth |
| `git/` | 7 | 4 | 6,088 | 12,779 | GitManager / GitWorkflowService (commit/push/PR stacked actions) |
| `usage/` | 10 | 9 | 5,924 | 11,620 | Token usage summaries (adjacent) |
| `terminal/` | 3 | 8 | 5,726 | 10,280 | PTY manager (node-pty), output protocol |
| `resourceTelemetry/` | 9 | 5 | 5,183 | 7,447 | Host CPU/mem/disk telemetry (adjacent) |
| `scheduledTasks/` | 9 | 9 | 3,880 | 7,517 | Scheduled tasks + webhooks (adjacent) |
| `process/` | 13 | 6 | 3,542 | 5,852 | Process spawning helpers |
| `assets/` | 9 | 3 | 2,330 | 4,716 | Signed asset URLs |
| `textGeneration/` | 10 | 6 | 2,208 | 4,919 | Titles/commit messages/PR text (API generators + agent-backed) |
| `policy/` | 6 | 3 | 2,099 | 2,972 | Managed (admin) policy |
| `sourceControl/` | 9 | 6 | 1,815 | 3,546 | Forge registry, discovery, sign-in, clone/publish |
| `issue/` | 5 | 4 | 1,645 | 2,656 | Issue service over forge/Linear/Jira trackers |
| `htmlRender/` | 3 | 2 | 1,620 | 2,309 | HTML render artifacts (adjacent) |
| `telemetry/` | 6 | 4 | 1,481 | 2,323 | Product analytics |
| `guest/` | 4 | 3 | 1,405 | 3,006 | Guest share links (**requires T3 Connect**) |
| `observability/` | 11 | 3 | 1,368 | 1,745 | Tracing/OTLP, RPC instrumentation |
| `mcpApps/` | 4 | 3 | 1,336 | 2,286 | MCP Apps UI resources |
| `environment/` | 6 | 5 | 1,302 | 2,430 | Environment id/label, direct endpoints, remote open targets |
| `feedback/` | 6 | 3 | 1,214 | 2,215 | Feedback |
| `relay/` | 3 | 1 | 1,208 | 2,124 | T3 Connect relay client (agent awareness, held-webhook waker) |
| `checkpointing/` | 4 | 3 | 863 | 2,007 | Checkpoint store / diff query |
| `diagnostics/` | 3 | 2 | 741 | 1,138 | Process diagnostics |
| `background/` | 3 | 3 | 703 | 1,058 | Host power monitor, keep-awake |
| `milestones/` | 3 | 3 | 670 | 1,613 | Onboarding milestones |
| `triage/` | 3 | 2 | 643 | 776 | Triage |
| `secrets/` | 5 | 2 | 565 | 1,385 | Secret providers (1Password) |
| `desktopUpdate/` | 2 | 2 | 317 | 563 | Desktop app update handoff |
| `review/` | 1 | 1 | 154 | 444 | Branch/diff review reads |
| `scheduling/`, `utils/`, `testUtils/` | — | — | 129 | 337 | misc |
| root `*.ts` (51 files) | 51 | 25 | 21,155 | 41,625 | `server.ts` (1,440), `ws.ts` (4,920, every RPC handler), `http.ts` (1,069), `serverSettings.ts` (1,799), `serviceLauncher.ts`, `attachmentStore.ts`, `config.ts`, `keybindings.ts`, `storageCleanup.ts`, `bootstrap.ts`, ... |

Non-TS assets: `provider/model-manifest.json` (bundled model catalog), `provider/agentContextBudget.json`, 162 `*.ndjson` replay fixtures.

## 2. Wire protocol and transport facts

| Fact | Evidence |
|---|---|
| RPC is Effect RPC over WebSocket with **JSON** serialization | `apps/server/src/ws.ts:4833` (`RpcSerialization.layerJson`) |
| Handlers are thin. Each one decodes, calls one service method and maps errors. Authorization runs as group middleware on every RPC | `docs/internals/02_effect-services.md`; `apps/server/src/auth/RpcAuthorization.ts` |
| Subscriptions are streaming RPCs that emit the initial items first, then updates | `apps/server/src/rpcInitialItems.ts`, `ws.ts:1499,1853,4516` |
| Default port is 3773; the DB lives at `<base>/userdata/statev2.sqlite` | `apps/server/src/config.ts:30,157` |
| Main HTTP routes: `/ws`, `/mcp`, `/.well-known/t3/environment`, `/.well-known/oauth-*`, `/oauth/token`, `/oauth/mcp/*`, `/api/auth/{session,browser-session,pairing-token,websocket-ticket,websocket-ticket/rpc,clients/revoke}`, `/api/attachments/upload`, `/api/assets/*`, `/api/hooks/*` (webhooks), `/api/preview/tunnel`, `/api/connect/*`, `/api/observability/v1/traces`. *Added by the verifier:* `/api/preview-stream`, `/api/devices` (+ `/boot`, `/shutdown`, `/ws`), `/api/device-hub/*`, `/api/voice/*` (e.g. `/api/voice/cloud/openrouter/callback`), `/api/guest/*` (`GUEST_ROUTE_PREFIX`, `packages/contracts/src/guestShare.ts:119`), `/api/fs/read/*`, `/mcp/up/<name>` (MCP gateway), `/oauth/device_authorization` | grep of route literals across `apps/server/src/**/http.ts`, `auth/http.ts`, `cloud/http.ts`; endpoint schemas in `packages/contracts/src/environmentHttp.ts` |
| Clients pick features from advertised capabilities, not from the version number | `docs/internals/05_remote.md` ("Remote servers outlive client releases") |

### WS RPC methods by namespace (274 total)

| Namespace | # | Namespace | # |
|---|---|---|---|
| `server.*` | 43 | `vcs.*` | 9 |
| `pullRequests.*` | 35 | `sourceControl.*` | 9 |
| `orchestration.*` | 23 | `preview.*` | 9 |
| `provider.*` (incl. `provider.auth.*`, `provider.install.*`, `provider.chatgpt.*`, `provider.mcpSignIn.*`) | 18 | `scheduledTasks.*` | 8 |
| top-level `subscribe*` (no dot) | 13 | `terminal.*` | 7 |
| `issues.*` | 11 | `workspace.*` | 6 |
| `workflows.*` | 10 | `mcpGateway.*` | 5 |
| `projects.*` | 10 | `threadHandoff.*` | 4 |
| `peerLinks.*` | 10 | `mcpApps.*` | 4 |
| `device.*` | 10 | `review.*`, `projectClone.*`, `issueTrackers.*`, `git.*` | 3 each |
| `tools.*`, `filesystem.*`, `cloud.*`, `attachments.*`, `assets.*`, `agentSessions.*` | 2 each | `worktreeSetup.*`, `threads.*`, `shell.*`, `secrets.*`, `guestShare.*`, `agentFeedback.*` | 1 each |

The 13 top-level subscriptions are `subscribeProjectClones`, `subscribeVcsStatus`, `subscribeVcsBranch`, `subscribeWorktreeSetup`, `subscribeTerminalMetadata`, `subscribePreviewEvents`, `subscribeHtmlPreviewTheme`, `subscribeDiscoveredLocalServers`, `subscribeDeviceState`, `subscribeServerConfig`, `subscribeServerLifecycle`, `subscribeAuthAccess` and `subscribeResourceTelemetry` (`rpc.ts:~775-789`).

The 23 `orchestration.*` methods are `dispatchCommand`, `getTurnDiff`, `getFullThreadDiff`, `searchThreads`, `searchThread`, `searchThreadStream`, `getArchivedShellSnapshot`, `getThreadFamily`, `getThreadTitles`, `getThreadLinkMetadata`, `getWorktreeThreadIds`, `getOlderSettledThreads`, `getThreadProjection`, `getWorkflowScript`, `getNativeChildWork`, `stopWorkflow`, `forceStopThread`, `getTurnItem`, `launchThread`, `subscribeShell`, `subscribeThread`, `subscribeCommandOutput` and `subscribePromptSuggestion` (`orchestrationV2.ts:4566-4590`).

## 3. Orchestration core

### 3.1 Architecture (CQRS / event-sourced with a transactional outbox)

| Component | Role | File (prod LOC) |
|---|---|---|
| Orchestrator | Serializes commands and decides events from current state **without I/O** | `orchestration-v2/Orchestrator.ts` (19,831) |
| EventSink | Commits events, projections, command receipts and outbox effects in **one SQLite transaction**, then notifies subscribers | `EventSink.ts` (1,440) |
| ProjectionStore | Persisted read models, which are the source of truth after apply | `ProjectionStore.ts` (12,417) |
| EffectWorker / EffectOutbox | Runs side effects after commit and feeds the results back as commands. Effects tied to a lost provider process are retired on restart | `EffectWorker.ts` (1,177), `EffectOutbox.ts` (875) |
| CommandReceiptStore | Idempotent command retries | `CommandReceiptStore.ts` (202) |
| CommandPolicy / RuntimePolicy | Who may dispatch what (runtime-mode ceilings, link-origin fencing) | `CommandPolicy.ts` (471), `RuntimePolicy.ts` (234) |
| ShellStream / ThreadStream / WireProjection | Sidebar "shell" stream and per-thread streams to clients, live-event coalescing, stream budgets | `ShellStream.ts` (1,222), `ThreadStream.ts` (618), `WireProjection.ts` (803), `LiveStreamBudget.ts` (387), `ThreadLiveEventCoalescer.ts` (259), `threadHistoryPaging.ts` (1,471) |
| Event log retention | The log keeps only a bounded replay window ("pruned-through" marker), so projections **cannot be rebuilt from the log** | `docs/internals/01_architecture.md` §Durable intent; `persistence/OrchestrationEventStore.ts:38-40,102-103` |

Sources: `docs/internals/01_architecture.md`, `docs/internals/00_glossary.md`.

Outbox effect types (18): `provider-runtime.continue`, `provider-session.detach`, `provider-session.apply-model-selection`, `provider-session.apply-thread-title`, `provider-turn.start`, `provider-turn.interrupt`, `provider-turn.steer`, `provider-turn.restart`, `runtime-request.respond`, `provider-thread.rollback`, `checkpoint.capture`, `scheduled-tasks.cleanup`, `terminal.cleanup`, `preview.cleanup`, `attachment.cleanup`, `thread-content.purge`, `thread-title.generate`, `delegated-tasks.stop`. Settled effects are kept for 7 days (`EffectOutbox.ts:36-184`).

Domain events (24): `thread.created`, `thread.pull-request-link-updated`, `thread.visit-recorded`, `run.created`, `run.updated`, `run.background-work-cancelled`, `run.output-submitted`, `run-attempt.created`, `run-attempt.updated`, `node.updated`, `subagent.updated`, `provider-session.detached`, `provider-thread.updated`, `provider-turn.updated`, `runtime-request.updated`, `message.updated`, `turn-item.updated`, `plan.updated`, `checkpoint-scope.created`, `checkpoint.captured`, `checkpoint.rollback-requested`, `context-handoff.updated`, `context-transfer.created`, `context-transfer.updated` (`orchestrationV2.ts:2411-2565`).

Turn item types (the transcript model): `notification`, `user_message`, `assistant_message`, `reasoning`, `proposed_plan`, `todo_list`, `user_input_request`, `file_change`, `command_execution`, `file_search`, `web_search`, `approval_request`, `checkpoint`, `run_interrupt_request`, `run_interrupt_result`, `system_notice`, `error`, `compaction`, `handoff`, `fork`, `thread_created`, `subagent`, `dynamic_tool`, plus the request cards `secret_request`, `link_request`, `handoff_request`, `feedback_request` (`orchestrationV2.ts:2026-2360`).

Domain model: Thread → Run (`preparing|queued|starting|running|waiting|completed|interrupted|failed|cancelled|rolled_back`, `orchestrationV2.ts:814-825`) → RunAttempt → Node (the subagent/tool tree) → ProviderSession / ProviderThread / ProviderTurn → TurnItems. The shell (sidebar) thread status is `idle` or a run status (`:2606`).

Permission ("runtime") modes are `approval-required | auto-accept-edits | auto | full-access`, default `full-access` (`packages/contracts/src/providerPolicy.ts:25-32`). Interaction modes are `default | plan` (`:45`).

### 3.2 Orchestration sub-areas: commands and LOC

All 60 client commands go through `orchestration.dispatchCommand` (`ws.ts:2692`).

| Sub-area | Purpose | Client commands (`type`) | Server files (prod LOC) | Persistence |
|---|---|---|---|---|
| Thread lifecycle | Create, delete, archive and metadata | `thread.create`, `thread.delete`, `thread.archive`, `thread.unarchive`, `thread.metadata.update`, `thread.tag.set`, `thread.group.set`, `thread.tool-overrides.set`, `thread.visit`, `thread.mark-unread`, `thread.created.record`, `thread.title.regeneration.complete`, `thread.runtime-mode.set`, `thread.interaction-mode.set`, `thread.model-selection.set` | `ThreadManagementService.ts` (2,305), `ThreadLaunchService.ts` (1,992), `ThreadDeletion.ts` (246), `ThreadMessageIntake.ts` (359), `ThreadTitleRegenerationService.ts` (269) | `orchestration_v2_projection_threads`, `..._messages`, `..._turn_items` |
| Turn / run lifecycle | Send a message and start, interrupt or stop runs | `message.dispatch` with `dispatchMode` ∈ {`start_immediately`, `queue_after_active`, `steer_active`, `restart_active`, `defer_start`} (`orchestrationV2.ts:4011-4058`), `run.interrupt`, `thread.stop`, `prepared-run.{release,progress,fail,retry}`, `provider-session.detach`, `notification.delivery.accept` | `RunExecutionService.ts` (2,472), `ProviderTurnStartService.ts` (3,449), `ProviderTurnControlService.ts` (515), `RunFinalizationService.ts` (224), `ProviderSessionManager.ts` (4,077) | `..._runs`, `..._run_attempts`, `..._provider_sessions`, `..._provider_threads`, `..._provider_turns`, `..._provider_session_bindings` |
| Queue / steer | Queue follow-ups, edit or reorder the queue, promote a queued message to a steer | `queued-run.{start,reorder,cancel,edit}`, `queue.resume`, `queued-message.promote-to-steer` | inside Orchestrator / RunExecutionService. Capability flags `supportsActiveSteering`, `supportsSteeringByInterruptRestart`, `supportsQueuedMessages` (`orchestrationV2.ts:~385-395`) | runs table (`queued` status), index `086_QueuedTurnInputIndex` |
| Approvals and user-input questions | Provider permission prompts and structured questions | `runtime-request.respond`, `thread.user-input.dismiss`. Internal: `runtime-request.delivery.fail` | `RuntimeRequestService.ts` (142), `DelegatedTaskQuestionReactor.ts` (280) | `..._runtime_requests`. A request has kind ∈ provider approval kinds, `dynamic_tool_call`, `user_input` or `auth_refresh`; status `pending|resolved|expired|cancelled`; responseCapability `live|message|not_resumable` (`orchestrationV2.ts:1526-1551`) |
| Plans | Plan interaction mode, proposed-plan cards, todo lists | `thread.interaction-mode.set` (`plan`) | adapters emit `plan.updated`, `proposed_plan`, `todo_list`. Docs: "Hide plan mode unless it produces proposed-plan cards" (`docs/internals/03_providers.md`) | `..._plans` |
| Subagents and delegation | Native provider subagents (read-only) and T3-delegated tasks (full child threads, can target linked machines) | `subagent.stop`, `delegated_task.request`, `delegated_task.wake-policy`, `delegated_task.completion-delivery.{acknowledge,dispose}`. Internal: `delegated_task.remote.{request,start,complete,stop}` | Orchestrator, `NativeChildWorkQuery.ts` (127), `peer/RemoteDelegation.ts` | `..._subagents`, `..._nodes`. Docs: `docs/user/subagents.md` |
| Side chats | A fork marked `sideChat: true` | `thread.fork` with `sideChat` (`orchestrationV2.ts:4176-4185`) | `ThreadForkService.ts` (191) | same as threads |
| Checkpoints, rewind, fork, merge-back | Hidden git-ref snapshots per turn; rollback of workspace plus provider conversation; fork from a run, node or provider thread | `checkpoint.rollback`, `thread.fork`, `thread.merge_back`. Internal: `checkpoint.rollback.fail` | `CheckpointService.ts` (1,284), `CheckpointCaptureService.ts` (463), `CheckpointRollbackService.ts` (690), `CheckpointRestoreSafety.ts` (232), `ThreadForkService.ts` | `..._checkpoints`, `..._checkpoint_scopes`, `checkpoint_diff_blobs`; git refs `refs/t3/orchestration-v2/checkpoints/*` (`vcs/VcsDriver.ts:14`) |
| Provider switch and portable handoff | Change provider or model mid-thread by moving a budgeted history to a new session | `provider.switch`, `thread.model-selection.set` | `ProviderSwitchService.ts` (196), `ContextHandoffService.ts` (646), `ContextHandoffDelivery.ts` (175), `BackgroundCompaction*.ts` + `IdleCompactionService.ts` (843) | `..._context_handoffs`, `..._context_transfers`. Env `T3CODE_CONTEXT_HANDOFF_TOKEN_CAP` (default 16000) (`docs/user/portable-handoffs.md`) |
| Settle / snooze / pin / archive | Thread organisation decided on the server; auto-settle after 7 days idle or when the PR merges/closes | `thread.settle`, `thread.auto-settle`, `thread.unsettle`, `thread.snooze`, `thread.unsnooze`, `thread.auto-settle.set`, `thread.pin`, `thread.unpin`, `thread.pin.reorder`, `thread.active.reorder`, `thread.archive`/`unarchive` | `ThreadSettlementService.ts` (1,003) | columns on projection threads; `pending_settle_scripts`. Docs: `docs/user/thread-sidebar.md:71-93` |
| PR/issue links on threads | Link, watch and sync PRs; link issues | `thread.pull-request.{link,unlink,watch,sync}`, `thread.pull-request-link.sync`, `thread.issue.{link,unlink}` | `PullRequestWatchReactor.ts` (1,067), `PullRequestSyncReactor.ts` (1,050), `pullRequestWatch.ts` (580), `ThreadPullRequestService.ts` (628), `ThreadIssueService.ts` (121) | `projection_thread_pull_requests` (legacy name kept) |
| Guest share | Read-only share links | `thread.guest-share.close`, `thread.guest-message.dismiss`. Internal: `thread.guest-share.{open,redeem}`, `thread.guest-message.submit` | `GuestShareDecider.ts` (266), `guest/` (1,405) | **Requires T3 Connect** (`docs/internals/04_environment-auth.md` §Guest links) |
| Restart recovery | Resume active threads after a crash or update; cap of 3 crash recoveries per turn | (automatic) internal `thread.interrupt.unresponsive`, `thread.background-work.settle` | `ProviderRuntimeRecoveryService.ts` (1,273), `RestartContinuation.ts` (391), `RestartBackgroundNote.ts` (663), `ProviderContinuationService.ts` (357) | `128_RunRestartContinuationIndex`. Docs: `docs/internals/07_server-updates.md` §Recovering |
| Thread search | Full-text search over messages | (RPC) `orchestration.searchThreads`, `searchThread`, `searchThreadStream` | `ThreadSearch.ts` (1,019), `ThreadFind.ts` (609), `messageSearchIndex.ts` (431) | **SQLite FTS5** contentless table `orchestration_v2_message_search` (`persistence/Migrations/069_ThreadMessageSearch.ts:24`) |
| Workspace move / handoff | Move a thread to another worktree or project | `thread.workspace.move` (internal), `thread.project.adopt-folder` (internal), RPC `threads.moveWorkspace`, `threadHandoff.*` | `peer/handoff/*` | see §10 |

LOC rollup for `orchestration-v2/` (prod):

| Part | LOC |
|---|---|
| Engine (Orchestrator, ProjectionStore, EventSink/Store, EffectWorker/Outbox, policies, streams, paging) | 43,373 |
| Provider runtime (session manager, turn start/control, ingest, recovery, continuation) | 16,170 |
| In-server adapters: Claude 17,918, Codex 10,944, Antigravity 460, helpers | 30,384 |
| Thread management | 6,653 |
| PR watch/sync and issue links | 3,446 |
| Checkpoints | 2,669 |
| Search | 2,059 |
| Handoff and compaction | 1,664 |
| Legacy V1 importer | 836 |
| Other | ~4,500 |
| **Total** | **111,163** |

## 4. Provider drivers

All drivers are listed in `apps/server/src/provider/builtInDrivers.ts:31-42`. Adapters implement `packages/provider-core/src/server/ProviderAdapter.ts`, and orchestration reads only the declared capabilities.

Capability schema (`packages/contracts/src/orchestrationV2.ts:356-503`) has 12 groups and about 60 booleans:

- **sessions**: multiple threads per session, in-session model switch, runtime-mode switch, pending requests survive restart.
- **threads**: create empty, read snapshot, rollback, fork, fork from turn, fork while running, fork subagent.
- **turns**: native turn id, turn started/completed, interrupt, native resume, active steering (+ interrupts tools / accepts attachments / during compaction), steer by interrupt-restart, queued messages, terminal status quality.
- **streaming**: text, reasoning, tool output, plan text.
- **tools**: item ids, started/completed/output, MCP tools, dynamic tool callbacks, background wait.
- **approvals**: command / file-read / file-change / apply-patch approval, native request ids, live-only callbacks, approvals from subagents.
- **planning**: plan updated, todo list, proposed plan, structured questions.
- **subagents**: supports, thread ids, lifecycle, wait, close, fork.
- **context**: system/developer/synthetic context, summaries, delta and full handoff, max handoff chars.
- **checkpointing**: app filesystem checkpoint, nested scopes, provider conversation rollback / snapshot.
- **runtimePolicy**: `native | client-boundary` enforcement.
- **identity**: native ref strengths.

| Driver | Protocol / transport | Where the code is | prod LOC | Features (from user docs) |
|---|---|---|---|---|
| **Claude Code** | `@anthropic-ai/claude-agent-sdk` `query()`, an in-process Node SDK that drives the `claude` CLI (`orchestration-v2/Adapters/ClaudeAdapterV2.ts:2111`; dep `apps/server/package.json` `^0.3.321`). History and fork use SDK `forkSession`/`getSessionMessages` (`claudeHistoryWorker.ts:1`) | `Adapters/ClaudeAdapterV2.ts`, `provider/Claude*`, `provider/Drivers/Claude*`, `textGeneration/ClaudeTextGeneration.ts` | ≈24,800 | Multiple accounts via `CLAUDE_CONFIG_DIR`, skills/plugins, compaction, subagents (incl. background), auto mode, usage limits/reset credits, native session import (`docs/user/providers-claude.md`) |
| **Codex** | `codex app-server` JSON-RPC over stdio (`provider/codexLaunchArgs.ts:27`). Typed client in `packages/effect-codex-app-server` (1.9k hand-written + 57.8k generated schema) | `Adapters/CodexAdapterV2.ts`, `provider/Codex*` (managed home, ChatGPT token broker, shadow homes) | ≈19,200 + 59,944 pkg | ChatGPT / API-key / device-code login, multiple accounts via `CODEX_HOME` shadow homes, thread revert, MCP elicitation, model reroute, native session import (`docs/user/providers-codex.md`) |
| **Antigravity** (`agy`) | ACP over stdio (`provider/acp/AntigravityProtocol.ts`, uses `effect-acp` and `provider-acp` `AcpSessionRuntime`) | `Adapters/AntigravityAdapterV2.ts`, `provider/Antigravity*`, `provider/acp/` | ≈14,200 | Managed CLI install, Google / Gemini Enterprise / API-key / Vertex sign-in, child work, usage (`docs/user/providers-antigravity.md`) |
| **Cursor / "Grok Build"** | `@cursor/sdk` 1.5.5 (Node) run in a worker subprocess (`packages/provider-cursor/src/server/CursorAgentSdkWorker*.ts`) | `packages/provider-cursor` | 11,385 | Streaming, plans, images, mid-turn text steering, checkpoint rewind; forks via portable handoff; requires Node 22.13+ on the host (`docs/user/providers-grok.md`) |
| **OpenCode** 1.x / 2.x | HTTP client SDKs (`@opencode-ai/sdk`, `@opencode/client` 2.0.28) against a managed local `opencode` server that T3 spawns, or an external server URL (`OpenCodeRuntime.ts:6,536-552`) | `packages/provider-opencode` | 18,588 | Compaction, permissions (workspace-scoped "allow"), fork, revert, skills, subagents (`docs/user/providers-opencode.md`) |
| **Pi** | `pi --mode rpc` JSONL over stdio (`packages/provider-pi/src/server/mcpInjection.ts:280-281`, `rpc.ts`) | `packages/provider-pi` | 8,793 | Native session resume, rollback and fork; extension dialogs; skills; service tiers (`docs/user/providers-pi.md`) |
| **Muse Code** (Meta) | `@muse-code/sdk` 1.4.6 `spawnMspConnection` (`packages/provider-muse/src/server/sdk.ts:7`) | `packages/provider-muse` | 4,834 | Permissions; forks via copied context; no rewind (`docs/user/providers-muse.md`) |
| **Kiro** | ACP: `kiro-cli acp --agent-engine=v3 --auth-method=cli` (`packages/provider-kiro/src/server/acpSupport.ts:29`) | `packages/provider-kiro` | 1,610 | Custom agents, native fork, compaction, steering |
| **fx** | ACP: `fx acp` (`packages/provider-fx/src/server/acpSupport.ts:365`) | `packages/provider-fx` | 1,876 | Multiple backends, skills, MCP |
| **ACP Registry / local ACP** | Generic ACP v1 / v2-preview over stdio, strictly to spec. Per-agent flavor files: claude-agent-acp, copilot, devin, droid, kimi, omp, opencode (`packages/provider-acp-registry/src/server/*Acp.ts`) | `packages/provider-acp-registry` + shared `packages/provider-acp` (21,166) + `packages/effect-acp` (25,377, of which ~20.7k generated) | 7,838 | Install from the registry with SHA-256 checks, sign-in, native session listing/import (`docs/user/providers-acp.md`) |
| Shared driver core | ProviderAdapter interface, ProviderHost, model catalog, MCP session injection, text-generation prompts, usage limits | `packages/provider-core` | 10,574 | — |
| Server provider infra | Instance registry, auth service, install/update ("maintenance"), status cache, model manifest (bundled + remote) | `apps/server/src/provider/` (excluding Claude/Codex/Antigravity files) | ≈ 36,823 − Claude/Codex/AG parts | `docs/internals/03_providers.md` |

Gemini CLI, Microsoft FreeHand, Amp and Copilot have **no dedicated driver**. None of them is named in `builtInDrivers.ts`. *(Corrected 2026-12-14.)* The generic `acpRegistry` driver can install and run **any** agent from the public ACP Registry (`ACP_REGISTRY_URL = https://cdn.agentclientprotocol.com/registry/v1/latest/registry.json`, `packages/provider-acp-registry/src/server/AcpRegistrySupport.ts:53`). The `*Acp.ts` files are only per-agent quirk files, not an allowlist. The registry fetched on 2026-12-14 lists 46 agents, including `gemini` (Gemini CLI), `amp-acp` (Amp), `github-copilot-cli` (GitHub Copilot), `cursor`, `opencode`, `claude-acp`, `codex-acp`, `pi-acp`, `antigravity-acp`, `kiro`, `muse-code`, `grok-build`, `goose`, `qwen-code` and `mistral-vibe`. **Microsoft FreeHand is not listed.** `AcpSessionRuntime.ts:3025` has a gemini-cli-specific branch (agents that only advertise `modes` take `session/set_mode`). That Gemini CLI, Amp and Copilot *work* end to end through the registry driver is UNVERIFIED; they are only listed.

Native session import (`agentSessions.scan` / `agentSessions.import`) supports only `claudeAgent`, `codex` and `pi` (`packages/contracts/src/agentSessions.ts:5`; `apps/server/src/project/AgentSessionScanner.ts`, 2,565 LOC; `AgentSessionImporter.ts`, 615 LOC). It reads Codex's `state_5.sqlite` (`AgentSessionScanner.ts:210`) and Claude/Pi session files.

## 5. Projects and multi-repo projects

| Aspect | Facts |
|---|---|
| Purpose | A project is an environment-local workspace record rooted at a directory (`docs/internals/00_glossary.md`). It may span several git repos: discovered nested repos, external tracked folders (up to 128) and submodules (`docs/user/multi-repo-projects.md`) |
| RPCs | `projects.{listEntries,listIgnoredFiles,readFile,writeFile,searchEntries,searchContents,mutate,createNew,createFromThread,ensureScratch}`, `projectClone.{start,cancel,retry}`, `subscribeProjectClones`, `workspace.{listFolders,scanFolders,addTaskFolderRepository,taskFolder,layoutCommands,approveLayoutCommands}`, `sourceControl.{cloneRepository,publishRepository}` |
| Code | `project/` (9,026; incl. agent-session import 3,382), `orchestration-v2/ProjectStore.ts` + `ProjectCommands.ts` (602), `workspace/WorkspaceFolders.ts`, `KnownWorkspaces.ts` |
| Persistence | `projection_projects` (+ columns for icon, pin/archive, tracked folders, custom title: migrations 040, 047, 076, 087, 104), `task_folders` (105), `issue_tracker_bindings` |
| Scratch threads | `~/.t3/scratch/<date>-<slug>-<id>` (`docs/user/thread-sidebar.md:13`) |
| New project | `~/.t3/projects/<slug>`, git-initialised, optionally a private GitHub repo (`docs/user/source-control.md`) |

## 6. Worktrees

| Aspect | Facts |
|---|---|
| Purpose | Per-thread git worktree, or a multi-repo "task folder" that mirrors the project layout with one worktree per selected repo. Optional custom `worktreeLayout.create/remove` commands from `t3.json` run only after a person approved the exact command text (`docs/user/multi-repo-projects.md`; `docs/internals/04_environment-auth.md`) |
| RPCs | `vcs.createWorktree`, `vcs.removeWorktree`, `worktreeSetup.cancel`, `subscribeWorktreeSetup`, `workspace.*` (above), `orchestration.getWorktreeThreadIds`. The launch strategy is in `thread.create` / `message.dispatch` `workspaceStrategy` (`root | existing_worktree | worktree`, `orchestrationV2.ts:882-891`) |
| Code (≈5,290) | `workspace/TaskFolders.ts`, `TaskFolderStore.ts`, `LayoutCommandApprovals*.ts`, `restoreMissingWorktree.ts`, `workspaceLease.ts`; `vcs/worktree*.ts`; `project/WorktreeSetupTracker.ts`, `ThreadWorkspaceService.ts`, `worktreeContainer.ts`; `worktreesDirectory.ts` |
| Disk | `<base>/worktrees` and the checkout cache `<base>/caches/worktree-checkouts` (`config.ts:167-170`) |
| Persistence | `task_folders`, `layout_command_approvals` (112), `106_WorktreePathKeyIndex` |
| Options | `defaultThreadEnvMode`, `worktreeSubmodules` (`recursive|top-level|none`), `worktreeSparsePatternsPath` (`docs/user/t3-json.md`) |

## 7. Terminals

| Aspect | Facts |
|---|---|
| Purpose | PTYs on the host that outlive reconnects and are shared by several viewers |
| RPCs | `terminal.{open,attach,observe,write,resize,clear,close}`, `subscribeTerminalMetadata` |
| Code | `terminal/Manager.ts` (4,996), `NodePtyAdapter.ts` (389), `OutputProtocol.ts` (341). Dep `node-pty ^1.2.0-beta.15` |
| Scrollback | 5,000 lines and 8 MiB per terminal (`docs/user/terminal.md`; `Manager.ts:114` `DEFAULT_HISTORY_BYTE_LIMIT = 8 MiB`). History is chunked to 16 KiB. Up to 128 inactive sessions are retained (`Manager.ts:117,136`). History is written to `userdata/logs/terminals` (`config.ts:178`). Escape sequences are tracked so a replay cannot leave the client in a broken mode (`Manager.ts:1425-1460`) |
| Multi-viewer sizing | "Attached viewers share one PTY sized to the smallest of them". Viewers are keyed by `viewerId`, and one viewer owns query replies (`Manager.ts:210-248`) |
| Shell | `T3CODE_TERMINAL_SHELL` override. fish is launched with `no-query-term` (`docs/user/terminal.md`) |
| Persistence | History files only. Whether a PTY session survives a server restart is still UNVERIFIED. Partial evidence: on Linux, terminal shells are spawned with `survivesRestart: true` (`terminal/Manager.ts:3405`). That puts them in the shared `app-t3code-agents.slice` rather than the per-server slice, which is stopped at startup as "agents left by a previous server" (`process/agentScope.ts:188-190,540`). The PTY master fd still belongs to the server process, and no reattach path was found. Close markers are kept "so unknown IDs recover after a server restart" (`Manager.ts:2407`) |
| Coupling | Project scripts (`t3.json`) run in T3 terminals. `stopOnSettle` closes them |

## 8. Diffs

| Aspect | Facts |
|---|---|
| Purpose | Per-turn diffs (only the turn's own edits), uncommitted, branch-vs-base, and the latest 100 commits. Per repo in multi-repo projects (`docs/user/diffs.md`) |
| RPCs | `orchestration.getTurnDiff`, `orchestration.getFullThreadDiff`, `review.{getDiffPreview,getDiffFileContents,getBranchCommits}`, `pullRequests.diffFileContents` |
| Code (≈4,440) | `checkpointing/{CheckpointStore,CheckpointDiffQuery,Diffs}.ts`, `review/ReviewService.ts`, `orchestration-v2/Checkpoint*.ts`, `vcs/checkpointCaptureIndex.ts`, `vcs/binaryFormatDiff.ts`. Dep `diff` 8.0.3 |
| Persistence | Hidden git refs `refs/t3/orchestration-v2/checkpoints/...` (`vcs/VcsDriver.ts:14`), table `checkpoint_diff_blobs` (migration 003) |

## 9. Git, source control, PRs and issues

| Part | Purpose | RPCs | Code (prod LOC) | External deps |
|---|---|---|---|---|
| VCS driver | Status, refs, pull, worktrees, checkpoints. Only a **git** driver is registered (`vcs/VcsDriverRegistry.ts:65`), although `jj` exists in the contract (`packages/contracts/src/vcs.ts:4`) | `vcs.{init,listRefs,createRef,switchRef,pull,refreshStatus,refreshBranch,createWorktree,removeWorktree}`, `subscribeVcsStatus`, `subscribeVcsBranch` | `vcs/` 18,399 | `git` CLI; automatic fetch interval; push-hook approval machinery (`docs/internals/04_environment-auth.md`, long section) |
| Git workflows | Commit, push, open PR (stacked action) with AI commit/PR text | `git.{runStackedAction,preparePullRequestThread,resolvePullRequest}` | `git/` 6,088 | text generation |
| Forges | Clone, publish, PR CRUD/review/merge/stacks, CI checks. **8 forge drivers** (`packages/source-control-definitions/src/registry.ts:20-29`): GitHub, GitLab, Forgejo (also covers Gitea), Bitbucket, Azure DevOps, GitCafe, Cursor Origin, TanStack Source (TanStack Source is a private beta behind the `tanstack_source` feature flag) | `sourceControl.*` (9), `pullRequests.*` (35), `server.discoverSourceControl` | `sourceControl/` 1,815, `pullRequest/` 7,187; packages `source-control-*` 57,788 (github 19,457 using REST + GraphQL + `gh`; gitlab 9,531 using `glab`; azure 6,245 using `az`) | Forge CLIs (`gh` ≥2.81, `glab`, `fj`/`gt`, `az`, `cafe`, `origin`, `src`) or saved tokens (`docs/user/source-control.md`) |
| Issues | Browse, comment, edit and link issues | `issues.*` (11), `issueTrackers.{list,connect,bindProject}` | `issue/` 1,645; `issue-tracker-linear` 1,937, `issue-tracker-jira` 1,607 | Linear API key, Jira API token (key names only) |
| PR watch | Poll every 2 min and wake the agent on CI/comments/merge | thread commands (§3.2) | `orchestration-v2/PullRequestWatchReactor.ts` etc. | — |
| Review guides | Agent-written PR tours in a temporary read-only checkout | `pullRequests.{generateReviewGuide,reviewGuide}` | `pullRequest/PullRequestReviewGuideService.ts` | Claude/Codex only |

Persistence: `pull_request_files_viewed` (053), `pull_request_review_guides` (061), `issue_tracker_accounts`/`bindings` (097, 109), `projection_thread_pull_requests`.

## 10. Other agent-runtime subsystems

| Subsystem | Purpose | Key RPCs / commands | Code (prod LOC) | Persistence | External deps | T3 Connect? |
|---|---|---|---|---|---|---|
| Workspace file search/read | Fuzzy file and content search; read/write files (writes stay inside the workspace root, reads cover anything the OS user can read) | `projects.{searchEntries,searchContents,readFile,writeFile,listEntries,listIgnoredFiles}`, `filesystem.{browse,getMetadata}` | `workspace/WorkspaceEntries.ts`, `WorkspaceSearchIndex.ts`, `WorkspaceFileSystem.ts`, etc. ≈4,963 | in-memory index | `@ff-labs/fff-node` 0.11.0 (native) (`workspace/WorkspaceSearchIndex.ts`) | No |
| Attachments | Chat uploads stored **outside** the project tree; pending ones expire after 24 h and partial uploads after 1 h | `attachments.{createUploadUrl,delete}`, `assets.{createUrl,persistChatAttachments}`, HTTP `/api/attachments/upload`, `/api/assets/*` | `attachmentStore.ts` (321), `attachmentPaths.ts`, `assets/` (2,330), `orchestration-v2/AttachmentClaims.ts` ≈2,982 | `userdata/attachments/`; signed asset URLs checked by device/inode (`docs/internals/04_environment-auth.md`) | — | No |
| Thread migration (V1→V2) | One-time copy of `state.sqlite` → `statev2.sqlite` and import of V1 threads | automatic | `orchestration-v2/legacy/LegacyV1ThreadImporter.ts` (836), `persistence/initializeV2Database.ts`, `reconcileV2PreviewMigration.ts` ≈1,028 | `orchestration_v2_legacy_imports` | — | No |
| Cross-machine thread move | Moves a thread together with its code (git bundle, ≤50 MB) to a linked machine | `threadHandoff.{options,start,cancel,adopt}`, internal `thread.handoff.update` | `peer/handoff/` 3,820 | refs `refs/t3code/handoff/<id>/*` (`peer/handoff/HandoffGit.ts:362`) | git | No (needs a peer link) |
| Text generation | Titles, branch names, commit/PR text, transcript cleanup. Uses an API generator (OpenAI, Anthropic, OpenRouter, OpenAI-compatible) or falls back to a coding-agent session | `server.listTextGeneratorModels`; outbox `thread-title.generate` | `textGeneration/` 2,208 + `ThreadTitleRegenerationService.ts`; prompts in `provider-core/src/server/textGeneration*.ts` | settings.json (keys via Secrets) | provider APIs | No |
| `t3.json` actions/scripts | Project scripts (≤50), `runOnWorktreeCreate`, `runOnSettle`, `stopOnSettle`, previewUrl, worktree options, ignoreRepositories, worktreeLayout | settings/project mutate; runs in terminals | `project/T3ProjectFileLoader.ts`, `ProjectSetupScriptRunner.ts` (814) | `pending_settle_scripts` (129) | shell | No. Saving a script needs `orchestration:operate` (`docs/internals/04_environment-auth.md`) |
| Settings / keybindings | Environment settings, project overrides | `server.{getSettings,updateSettings,upsertKeybinding,removeKeybinding}` | `serverSettings.ts` (1,799), `keybindings.ts` | `userdata/settings.json`, `userdata/keybindings.json` (`config.ts:165-166`) | — | No |
| MCP server for agents | T3 tools injected into every provider session; PKCE OAuth for outside agents | `/mcp`; `mcpGateway.*`, `tools.*` | `mcp/` 22,547 | — | — | No |

## 11. Persistence

| Item | Facts |
|---|---|
| Engine | SQLite via `node:sqlite` (`persistence/Sqlite.ts:27`), WAL. The DB folder is marked No-COW on btrfs (`config.ts:190-194`) |
| Files | `userdata/statev2.sqlite` (main), legacy `userdata/state.sqlite` (V1, kept as backup), `userdata/server-owner.sqlite` (ownership lock, `serverOwnership.ts:220`), `settings.json`, `keybindings.json`, `environment-id`, `anonymous-id`, `server-runtime.json` (used for local discovery), `secrets/` (mode 0700, `<name>.bin`, `auth/ServerSecretStore.ts:174-189`), `attachments/`, `logs/` (`server.trace.ndjson`, `provider/events.log`, `terminals/`), `themes/`, `browser-artifacts/`; `<base>/worktrees`, `<base>/workflows`, `<base>/caches` (`config.ts:147-183`) |
| Migrations | 135 numbered migrations plus 11 OrchestrationV2 foundation files. All are forward-only; update rollback uses a SQLite file snapshot instead of down-migrations (`docs/internals/07_server-updates.md`) |
| Prod LOC | `persistence/` 10,208 (migrations 5,229) |

Main tables, grouped (from `CREATE TABLE` across `persistence/` and `orchestration-v2/`):

| Group | Tables |
|---|---|
| Orchestration v2 core | `orchestration_v2_events`, `orchestration_v2_command_receipts`, `orchestration_v2_effect_outbox`, `orchestration_v2_projection_metadata`, `orchestration_v2_turn_item_positions`, `orchestration_v2_thread_launch_workflows`, `orchestration_v2_legacy_imports`, FTS5 `orchestration_v2_message_search` |
| Orchestration v2 projections | `..._projection_threads`, `_messages`, `_turn_items`, `_runs`, `_run_attempts`, `_nodes`, `_subagents`, `_plans`, `_runtime_requests`, `_provider_sessions`, `_provider_session_bindings`, `_provider_threads`, `_provider_turns`, `_checkpoints`, `_checkpoint_scopes`, `_context_handoffs`, `_context_transfers`, `_thread_item_counts`, `_turn_item_counts` |
| V1 legacy (some dropped by migration 063) | `orchestration_events`, `orchestration_command_receipts`, `projection_threads`, `projection_thread_messages`, `projection_turns`, `projection_projects`, `projection_thread_pull_requests`, `projection_state`, `provider_session_runtime`, `checkpoint_diff_blobs`, ... |
| Auth | `auth_sessions`, `auth_pairing_links`, `auth_connect_devices` (T3 Connect), `peer_environment_links` |
| Projects/worktrees | `projection_projects`, `task_folders`, `layout_command_approvals`, `pending_settle_scripts` |
| PR/issues | `pull_request_files_viewed`, `pull_request_review_guides`, `issue_tracker_accounts`, `issue_tracker_bindings` |
| Automation (adjacent) | `scheduled_tasks`, `scheduled_task_webhook_*` (4), `workflow_*` (13: runs, steps, waits, mail, marks, signals, triggers, hooks, store, run_references, pool_places, run_result_previews, opened_run_receipts; verified by `CREATE TABLE` grep) plus the effect/cluster engine's own journal tables |
| Misc | `agent_feedback`, `mcp_app_model_context`, `thread_summary_timeline_entries` |

## 12. Auth and pairing

| Aspect | Facts |
|---|---|
| Purpose | The environment issues and enforces its own scoped sessions |
| Auth policies | `desktop-managed-local`, `loopback-browser`, `remote-reachable`, `unsafe-no-auth` (`packages/contracts/src/auth.ts:13-18`) |
| Session methods | browser cookie, bearer token, DPoP token (ES256 client proof). WS tickets are minted over HTTP so tokens never appear in socket URLs (`auth.ts:24-28`; `docs/internals/04_environment-auth.md`) |
| Scopes (18) | `orchestration:read`/`operate`, `settings:write`, `providers:manage`, `environment:maintain`, `preview:operate`, `diagnostics:read`, `terminal:read`/`operate`, `filesystem:read`/`write`, `source-control:write`, `access:read`/`write`, `relay:read`/`write`/`configure`, plus legacy `review:write` (`auth.ts:30-72`) |
| Pairing | One-time pairing link/code → `POST /oauth/token`. Sessions last 30 days by default (`auth/SessionStore.ts:492`). Plain DPoP sessions renew in place |
| Other principals | MCP clients (PKCE OAuth, stateless registration; `auth/McpOAuth.ts`), peer links (OAuth client `t3code-peer-link`), guest links (HMAC, Connect-only), reusable dev token (dev only) |
| Code | `auth/` 7,112. Persistence in the auth tables above. Signing keys live in `secrets/` |
| T3 Connect coupling | Connect device approval (`auth_connect_devices`, `relay:*` scopes, `requireConnectDeviceApproval`) is Connect-only. The rest stands alone |

## 13. Remote access

| Mechanism | Server side | Client side | Code | T3 Connect? |
|---|---|---|---|---|
| Bind / ports | Default `127.0.0.1:3773`. `T3CODE_PORT`, `T3CODE_HOST`; `T3CODE_LAN=true` / `--lan` binds LAN and Tailscale addresses (`docs/user/background-service.md`). Learned direct endpoints are advertised | Route list per environment, verified before credentials are sent (`docs/internals/05_remote.md`) | `environment/DirectEndpoints.ts`, `config.ts` | No |
| Tailscale | The server shells out to `tailscale status --json` and `tailscale serve --https=<443>` (`packages/tailscale/src/tailscale.ts:14,309,389-483`). It is wired in `server.ts:276,1128-1146` behind `--tailscale-serve` | — | `packages/tailscale` (924) | No |
| SSH-managed environments | Nothing server-specific. The remote `t3` runs `__ssh-helper` subcommands (`pick-port`, `wait-ready`, `keep-server`, ...) | The **desktop app** downloads the runtime to `~/.t3/runtime` on the host over SSH, starts or reuses a server and forwards a port (`packages/ssh/src/tunnel.ts`, 2,504 lines; the whole `packages/ssh` is 4,095 prod LOC; runtime path `$HOME/.t3/runtime/versions/<v>` at `tunnel.ts:510`). It stops only a server it started itself | `packages/ssh`, `cli/sshHelper.ts` | No |
| Peer links | Environment-to-environment links over `/mcp` OAuth; delegation; read-only thread relay | — | `peer/` 8,208, `peerLinks.*` (10 RPCs) | No |
| T3 Connect relay | Clerk identity, relay-minted DPoP-bound bootstrap credentials, managed **cloudflared** tunnel, webhook forwarding/holding, agent-activity publishing, guest links | — | `cloud/` 11,545 (part of it is service/update code, see below), `relay/` 1,208, `guest/` 1,405, `cloud.*` RPCs; relay itself in `infra/relay/` | **Yes** (dropped in the pivot) |
| Preview tunnel | `/api/preview/tunnel` SOCKS-style loopback tunnel for the desktop webview | desktop | `preview/` | No |

## 14. Background service and self-update

| Aspect | Facts |
|---|---|
| Service install | `t3 service install|status|restart|uninstall|protect`. Uses systemd user units (needs lingering) on Linux, a launchd LaunchAgent on macOS and Task Scheduler on Windows (`cli/service.ts:185`; `serviceLauncher.ts:137-156`; `docs/user/background-service.md`). `service.env` holds the environment. `t3 service protect` adds systemd OOM drop-ins |
| Launcher model | A stable launcher owns the runtime and is the only writer of service state. Server children ask for updates over inherited IPC (`docs/internals/07_server-updates.md`) |
| Self-update | `t3 update [version] [--channel nightly] [--allow-downgrade]`. Reads the npm registry `https://registry.npmjs.org/t3/<spec>` (`cloud/npmRelease.ts:66`). Installs an exact, staged and preflighted immutable runtime; takes a SQLite snapshot (main + WAL + SHM); runs a trial child up to `prepared`; the launcher commits; failure rolls back (`docs/internals/07_server-updates.md`). RPCs `server.{getNpmRelease,updateServer,updateServerWithProgress,commitDesktopUpdate}` |
| Provider CLI updates | Only through an installer that provably owns the binary (`docs/internals/03_providers.md`). RPCs `provider.install.*` |
| Code | Service ≈6,033 (`serviceLauncher.ts`, `serverOwnership.ts`, `cli/service*.ts`, `cloud/{bootService,serviceLauncherClient,servicePreflight,serviceProtection,serviceProtocol,serviceSelectionLock,userManagerOom,alwaysOn}.ts`); self-update ≈2,877 (`cloud/{selfUpdate,updateHandoff,npmRelease,pinnedRuntime}.ts`, `cli/update*.ts`, `desktopUpdate/`); `background/` 703 (keep-awake, power monitor) |
| T3 Connect coupling | Service and update code **lives in `cloud/`** but is not relay logic. Update handoffs keep a Connect tunnel alive across restarts (`docs/internals/06_t3-connect.md`) |

## 15. Adjacent server subsystems (not core, listed for completeness)

| Subsystem | prod LOC | Notes |
|---|---|---|
| `workflows/` | 9,514 | Workflow engine (`workflows.*` 10 RPCs, 13 `workflow_*` tables) |
| `scheduledTasks/` + `scheduling/` | 3,972 | Cron-style tasks + webhooks (`/api/hooks/*`) |
| `preview/` + `htmlRender/` | 11,783 | Headless Chromium via `playwright-core` |
| `device/` | 9,497 | Mobile simulators/devices |
| `speech/` | 11,426 | `transcribe-cpp`, `onnxruntime-node` |
| `usage/` + `resourceTelemetry/` + `diagnostics/` | 11,848 | Usage and host telemetry |
| `cli/` | 11,717 | The `t3` CLI (`serve`, `up`, `pair`, `auth`, `connect`, `service`, `update`, `doctor`, `thread`, `project`, `workflow`, ...) |
| `policy/` | 2,099 | Managed admin policy (`docs/user/managed-policy.md`) |

## 16. Summary: subsystem → LOC → dependencies → hard parts for Rust

LOC are server prod lines (plus the named packages). "Hard parts" are facts that a reimplementation would have to reproduce, not recommendations.

| Subsystem | LOC (prod) | Depends on | Hard parts for a Rust reimplementation |
|---|---|---|---|
| Orchestration engine (commands, events, projections, outbox, streams) | 43,373 | SQLite, provider runtime | `Orchestrator.ts` alone is 19.8k LOC. There are 60 + 22 command types, 24 event types, 18 effect types and ~27 turn-item kinds. Events, projections, receipts and outbox must commit in one transaction. Retained events must stay decodable across upgrades. A bounded event log means projections are the durable truth. Live-stream coalescing and budgets, keyset paging |
| Provider runtime (session mgr, turn start/control, recovery, continuation) | 16,170 | adapters, outbox | Startup phases from real signals, early-Stop gating, work that outlives a turn (background tasks, subagents), settling every terminal path, restart continuation with a crash cap of 3, usage-limit classification (`docs/internals/03_providers.md`) |
| Thread lifecycle / settle / snooze / pin / archive / groups | 6,653 + 1,003 | engine, PR watch | Server-owned auto-settle rules (7 days idle, PR merged), conflict-safe `auto-settle` with snapshotAt, settle scripts |
| Queue / steer / approvals / questions / plans | in engine + 142 + 280 | adapters | Five dispatch modes; capability-driven fallback (steer → interrupt-restart → queue); native approval IDs passed through unchanged; `live`/`message`/`not_resumable` response capability; plan mode only where proposed plans exist |
| Subagents / delegation / side chats | in engine + `peer/RemoteDelegation.ts` | engine, peer links | Native subagent routing by node, not by active run. Delegated tasks with wake policies and completion delivery; remote delegation across machines; mode ceilings |
| Checkpoints / rewind / fork / merge-back / diffs | 2,669 + 4,440 | git, adapters | Hidden refs per turn, captured after the turn as an outbox effect. Turn diffs that exclude pull/merge/rebase noise. Multi-repo rollback. Revert must be rejected before touching files when the provider cannot roll back its conversation |
| Portable handoff / provider switch / compaction | 1,664 + 196 | text gen, adapters | Token-budgeted history selection (16k default cap), fallback context estimates, attributed context for non-Codex targets. This is the existing "convert session to another harness" mechanism |
| Claude adapter | ≈24,800 | `@anthropic-ai/claude-agent-sdk` (Node) | No Rust Agent SDK exists in this repo; the stream-json/control protocol of the `claude` CLI would have to be spoken directly (inference; UNVERIFIED that the CLI protocol is stable/documented). Biggest adapter (17.9k in a single file) |
| Codex adapter | ≈19,200 + 59,944 | `codex app-server` JSON-RPC | Language-neutral stdio JSON-RPC, but there is a 57.8k-line generated schema to regenerate for Rust. Managed homes and ChatGPT token broker |
| ACP family (Antigravity, Kiro, fx, ACP Registry flavors) | ≈14,200 + 1,610 + 1,876 + 7,838 + 21,166 + 25,377 | ACP stdio JSON-RPC | Language-neutral protocol. v1/v2-preview negotiation, MCP-over-ACP bridge, client terminals, elicitation forms. Registry install with SHA-256 checks |
| Cursor ("Grok Build") | 11,385 | `@cursor/sdk` (Node, run in a worker) | Node-only SDK; Node 22.13+ needed on the host. A Rust server would have to host a Node worker or find a non-SDK protocol (UNVERIFIED that one exists) |
| Muse | 4,834 | `@muse-code/sdk` (Node) | Same Node-SDK issue as Cursor |
| OpenCode | 18,588 | OpenCode HTTP server + SDKs | HTTP is language-neutral. Two major versions (1.x and 2.x), managed server lifecycle and passwords |
| Pi | 8,793 | `pi --mode rpc` JSONL | Language-neutral. MCP injected through a Pi extension source |
| Provider infra (instances, auth flows, install/update, model manifest, usage) | ≈ rest of 36,823 + 10,574 core | npm/vendor installers | Per-instance credential isolation, passive health probes, installer-ownership proofs, remote model manifest with `updatedAt` ordering |
| Native session import | 3,382 | vendor history files/DBs | Only Claude, Codex and Pi. Reads vendor formats such as Codex `state_5.sqlite` and Claude/Pi JSONL |
| Projects / multi-repo | 9,628 | git, FS | Repo discovery (one level down, plus one more inside non-repo folders), ≤128 tracked folders, submodules, `.code-workspace` import |
| Worktrees / task folders | 5,290 | git, `t3.json` | Multi-repo task folders, layout commands gated by approval digests and by the asking thread's mode, sparse checkout, submodule modes, restoring missing worktrees |
| Terminals | 5,726 | `node-pty` | Multi-viewer smallest-size PTY sharing, single reply owner, escape-sequence-safe bounded history (5k lines / 8 MiB), history files, metadata/port discovery |
| Git / VCS | 18,399 + 6,088 | `git` CLI | Push-hook approval digests and launcher directories (long spec in `04_environment-auth.md`), status broadcaster, automatic fetch |
| Forges / PRs / issues | 1,815 + 7,187 + 1,645 + 57,788 + 3,544 | forge CLIs/APIs | 8 forge drivers + Linear/Jira; GitHub alone is 19.5k (REST + GraphQL + `gh`); stacks, merge queues, review guides, 2-minute PR watch polling |
| Workspace files / search | 4,963 | `@ff-labs/fff-node` (native) | Fuzzy and content search index; write confinement through symlinks; MIME sniffing |
| Attachments / assets | 2,982 | FS | Signed single-file URLs checked by device/inode; HTML-page sibling exception; expiry sweeps |
| Text generation | 2,477 | OpenAI/Anthropic/OpenRouter/compatible APIs or an agent session | Prompt set lives in `provider-core`; falls back to a full agent session per request |
| `t3.json` scripts | 814 | terminals | Script triggers (create/settle), serialised settle runs across the server |
| Persistence | 10,208 | `node:sqlite` | 146 migration files; FTS5 contentless index; snapshot-based rollback for updates; storage cleanup/reclaim (`storageCleanup.ts`) |
| Auth / pairing | 7,112 | secrets store | DPoP (ES256) binding, 18 scopes checked per RPC, WS tickets, MCP PKCE OAuth, renewal semantics |
| Remote: bind/LAN/Tailscale/peer | 1,302 + 924 + 8,208 | `tailscale` CLI | Route verification; peer-link mode ceilings and `linkOrigin` fencing |
| SSH-managed environments | 4,095 (client pkg) + `cli/sshHelper.ts` | `ssh` | Remote bootstrap script, port pick/ready probe, launch locks, stopping only a server it started |
| T3 Connect / relay / guest | ≈11.5k (`cloud/`, shared with service code) + 1,208 + 1,405 | Clerk, cloudflared, relay Worker | **Dropped in the pivot.** Guest links depend on it. Device approval and the `relay:*` scopes are Connect-only |
| Background service | ≈6,033 + 703 | systemd/launchd/Task Scheduler | Launcher protocol compatibility across versions; OOM protection drop-ins |
| Self-update | ≈2,877 | npm registry | Immutable staged runtimes, DB snapshot, trial-then-commit protocol |
| MCP server (for agents) | 22,547 | engine | 101 tools (+ `tool_call`) with static access levels; elicitation; sessionless clients |

## UNVERIFIED / open items

- Whether PTY processes survive a server restart. The design suggests they do not; not tested.
- Whether the `claude` CLI stream-json/control protocol, which the Agent SDK uses, is documented well enough to drive directly from Rust.
- Whether `@cursor/sdk` and `@muse-code/sdk` wrap a CLI protocol that could be spoken without Node.
- ~~Whether Gemini CLI, Copilot, Amp, FreeHand or opencode are listed in the public ACP Registry.~~ Resolved: Gemini CLI, Amp, Copilot and OpenCode are listed and FreeHand is not (registry fetched 2026-12-14, see §4). It is still unverified whether they run correctly through T3's registry driver.
- ~~The exact count of MCP tools.~~ Resolved: there are 101 production tool names plus `tool_call`.
- ~~The difference from prior research (275 RPCs / 62 commands).~~ Resolved: 251 `WS_METHODS` entries + 23 orchestration methods = 274. The `OrchestrationV2Command` union has 65 `type: Schema.Literal` entries, of which 5 are `dispatchMode` literals inside `message.dispatch`, so there are 60 command types.

## Verification

Adversarial re-check done 2026-12-14 against `/tmp/t3code-research/repo` (tag `v0.1.16`, `git describe` confirmed), the installed `t3` v0.1.16, the public ACP Registry JSON, and crates.io.

**Claims checked (34):**

| # | Claim | Result |
|---|---|---|
| 1 | 251 `WS_METHODS` entries (`rpc.ts:519-790`) | Confirmed (251 unique string values) |
| 2 | `WsRpcGroup` has 274 members (`rpc.ts:2698`) | Confirmed. The group is wrapped in `.middleware(RpcScopeAuthorization)` |
| 3 | 23 `ORCHESTRATION_V2_WS_METHODS` and their names | Confirmed (`orchestrationV2.ts:4566-4590`) |
| 4 | Namespace counts (server 43, pullRequests 35, … 13 top-level subscriptions) | Confirmed for every row |
| 5 | 60 client commands / 22 internal commands | Confirmed (65 literals − 5 dispatch modes; 22 internal) |
| 6 | 24 domain events | Confirmed |
| 7 | 18 outbox effect types; settled effects kept for 7 days | Confirmed (`EffectOutbox.ts`, `SETTLED_EFFECT_RETENTION = Duration.days(7)` at line 155) |
| 8 | 135 numbered migrations + 11 OrchestrationV2 files | Confirmed |
| 9 | 10 built-in drivers | Confirmed (`builtInDrivers.ts:31-42`) |
| 10 | "Copilot reachable only through the copilot flavor; Gemini reachability UNVERIFIED" | **Corrected**: the generic registry driver runs any registry agent. Gemini, Amp and Copilot are listed; FreeHand is not |
| 11 | 115 MCP tools / 18 toolkits | **Corrected** to 101 (+`tool_call`) and 17 toolkit directories |
| 12 | "9 hosts" forge drivers | **Corrected** to 8 |
| 13 | Default port 3773; DB `<base>/userdata/statev2.sqlite` (`dev/` under a dev URL) | Confirmed (`config.ts:30,153-157`) |
| 14 | JSON RPC serialization (`ws.ts:4833`) | Confirmed |
| 15 | 4 auth policies, 3 session methods, 18 scopes incl. legacy `review:write` | Confirmed (`auth.ts:13-72`) |
| 16 | Session TTL 30 days | Confirmed (`SessionStore.ts:492`); WS token TTL is 5 min (`:493`) |
| 17 | Runtime modes and default `full-access`; interaction modes `default\|plan` | Confirmed (`providerPolicy.ts:25-45`) |
| 18 | Terminal 5,000 lines / 8 MiB / 16 KiB chunks / 128 inactive sessions; smallest-viewer sizing | Confirmed (`Manager.ts:113-136,210,2625`) |
| 19 | FTS5 contentless table in migration 069 | Confirmed; tokenizer `trigram remove_diacritics 1`, `contentless_delete = 1`, scan fallback when FTS5 options are missing |
| 20 | Native session import only `claudeAgent`, `codex`, `pi`; Codex `state_5.sqlite` | Confirmed (`agentSessions.ts:5`, `AgentSessionScanner.ts:210`) |
| 21 | Only a git VCS driver is registered; `jj` exists in the contract | Confirmed (`VcsDriverRegistry.ts:65-67`, `vcs.ts:4`) |
| 22 | Handoff bundle ≤50 MB | Confirmed (`HandoffGit.ts:24`) |
| 23 | Tracked folders ≤128 | Confirmed (`docs/user/multi-repo-projects.md:15`) |
| 24 | `T3CODE_CONTEXT_HANDOFF_TOKEN_CAP` default 16000 | Confirmed (`portable-handoffs.md:18`, range 1024–64000) |
| 25 | PR watch polls every 2 minutes; review guides Claude/Codex only | Confirmed (`source-control.md:53,70`; `text-generation.md:19`) |
| 26 | Tailscale `status --json` / `serve --https` | Confirmed (`tailscale.ts:309,485`; actual args `serve --bg --https=<port> http://host:port`) |
| 27 | Launch commands: `codex app-server`, `pi --mode rpc`, `kiro-cli acp --agent-engine=v3 --auth-method=cli`, `fx acp`, Claude SDK `query()` | Confirmed |
| 28 | Dependency versions: claude-agent-sdk ^0.3.321, @cursor/sdk 1.5.5, @muse-code/sdk 1.4.6, @opencode/client 2.0.28, node-pty ^1.2.0-beta.15, fff-node 0.11.0, diff 8.0.3 | Confirmed (`package.json` files) |
| 29 | File sizes: ws.ts 4,920, server.ts 1,440, Orchestrator.ts 19,831, ClaudeAdapterV2.ts 17,918, CodexAdapterV2.ts 10,944, Manager.ts 4,996 | Confirmed |
| 30 | SQLite via `node:sqlite` | Confirmed only indirectly (`persistence/databaseMigrationHead.ts:3` imports `node:sqlite`; the comment at `Sqlite.ts:27` refers to it) |
| 31 | Guest links require Connect | Confirmed (`docs/internals/04_environment-auth.md:48-51`; `docs/user/guest-links.md:8`) |
| 32 | `packages/ssh/src/tunnel.ts` is 4,095 LOC | **Corrected**: tunnel.ts is 2,504 lines; 4,095 is the whole package |
| 33 | HTTP route list | **Incomplete**: added the preview-stream, devices, device-hub, voice, guest, fs, MCP gateway and device-authorization routes |
| 34 | PTY survives restart (UNVERIFIED) | Partly investigated; see §7 |

**Corrections made:** #10, #11, #12, #32, #33, plus the `workflow_*` table count (≈14 → 13; §11 and §15) (in place, marked "Corrected" or "Added by the verifier"). #34 was expanded.

**Residual doubts:**
- LOC tables (§1, §3.2 rollup, §16) were not recomputed. Only spot checks were done, and those matched.
- Whether Gemini CLI, Amp and Copilot work through the registry driver (auth flows, modes) was not tested.
- Persistence of PTY sessions across a restart is unresolved.
- The table lists in §11 are grouped from `CREATE TABLE` greps and were not re-enumerated.
- Missing area (filled briefly): the public ACP Registry (46 agents) is the practical path to many of the harnesses the pivot names. A Rust harness layer that speaks generic ACP would reach the same set without per-vendor drivers.
