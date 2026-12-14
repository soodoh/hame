# 04 — The user's actual dependence on T3 Code (what a replacement must do to switch T3 off)

Facts only, gathered 2026-12-14 from primary sources. No decisions.

Path abbreviations used below:

- `D` = `/home/dev/.local/share/dotfiles-repo` (soodoh/dotfiles checkout, HEAD `f803277b`, 2026-12-14)
- `W` = `D/dotfiles/personal/t3/workflows` (symlinked into `~/.t3/workflows`)
- `T3` = `/tmp/t3code-research/repo` (pingdotgg/t3code tag `v0.1.16`)
- `HL` = GitHub repo `soodoh/home-lab` at HEAD `7e13b1ac` (2026-12-14), read via `gh api`
- `DB` = `~/.t3/userdata/statev2.sqlite`, opened read-only for row counts and aggregates only

**Where this session runs:** `hostname` = `t3-host`, so this machine is the home-lab `t3code` container (`HL services/t3code.yml:15`). The live `~/.t3` data below is the home-lab server's, not a laptop's.

**Data window caveat:** every thread, turn-item and workflow-run row in `DB` is dated 2026-12-13T08:39Z to 2026-12-14T20:09Z, about 36 hours. (Exception found in verification: the `t3 pair` macOS auth session was issued 2026-12-12, so `auth_sessions` reaches back one day further.) Counts measure that window, not long-term use. Older history was probably compacted or reset; `~/.t3/userdata/compacted-at-v2` exists, but the cause is UNVERIFIED.

---

## 0. Summary

- **Automation dominates the T3 usage on this server.** 800 of 832 live threads belong to a workflow run, and only 5 were created by a user from a client (`creationSource=web`). The rest: 393 `server/system` threads (from `T3.agent`), 430 `provider/agent` threads (native subagents, e.g. the code-review skill's "Spec"/"Standards" reviewers), and 4 `mcp/agent` threads.
- **Workflow use:** 9 workflows are registered from one entry file, `W/agent-workflows.ts:21-42`. In the window there were 1,014 runs (table in §1.6). 26 `pr-lifecycle` runs were waiting on a human: 20 `approve-merge-*` and 6 `escalate-*` questions. The **Needs-you inbox is a live daily dependency.**
- **GitHub work runs almost entirely through the `gh` CLI** (`W/_lib/github.ts`), not T3's forge built-ins. Only 3 T3 PR built-ins are used: `pullRequests.wait` (until checks), `pullRequests.comment` and `pullRequests.act(merge, squash)`. No `T3.issues.*` call is used.
- **Agents rely on few T3 MCP tools.** By call count (agy plus Claude, in the window): `t3_submit_output` 448, `tool_search` 287, `link_issue` 58, `link_pull_request` 12, `ci_logs` 10, `send_to_user` 5, `t3_background_wait` 4, `delegate_task` 4. Everything else is 3 calls or fewer, and most of the ~100 tools (98 `Tool.make` definitions across `T3/apps/server/src/mcp/toolkits/*/tools.ts`, plus `html_render` and the `tool_search`/`tool_call` shim) were never called. None of the user's own instruction files (dotfiles, t3-tui `docs/agents/`) names a T3 MCP tool. Their issue-tracker docs tell agents to use the `gh` CLI.
- **Clients and access.** Human clients seen in `auth_sessions`: a macOS desktop app (`t3 pair`, DPoP), an iPhone app (DPoP), plus the t3-tui Bun proof on Linux. Remote access to the home-lab server goes over Tailscale: `t3.ts.diloreto.com` → `traefik-tailnet` on the Tailscale IP → `t3code:3773`. T3 Connect is not used.

---

## 1. T3 Workflows (`W`, 7,654 lines of TS across 19 files including the 493-line `t3-globals.d.ts`, plus a 1,335-line test, `D/dotfiles/personal/t3/workflows.test.ts`)

### 1.1 How they are loaded and deployed

| Fact | Source |
|---|---|
| T3 loads every top-level `*.ts` in `~/.t3/workflows/` and ignores subfolders, so a single entry file registers all 9 workflows. Shared code lives in `_lib/`. | `W/agent-workflows.ts:1-7`; `T3/docs/user/workflows.md:13,40` |
| Registration order: triage, toTickets, implement, prLifecycle, sweep, retro, archReview, dispatcher, smoke. Workflows get typed handles to each other through a shared `registry` object. | `W/agent-workflows.ts:21-42` |
| Workflows must never import `effect` or T3. They use injected globals `T3`, `Effect`, `Schema`, `Option`, `Schedule` and `Duration` (Effect v4). | `W/_lib/t3-globals.d.ts:1-2,160-223` |
| `~/.t3/workflows` is a mise `symlink-each` of `W`, with `manifest = "git"`, applied on **Linux only** (the home-lab server). | `D/mise.personal-linux.toml:6-8` |
| `workflowsEnabled: true` on Linux and `false` on macOS ("Keep T3 Workflows off on sleeping laptops; the headless home-lab server runs them"). | `D/dotfiles/personal/t3/settings.linux.json`, `settings.macos.json`; `D/mise.personal-macos.toml:20-21` |
| Tests: `node --test dotfiles/personal/t3/workflows.test.ts` runs in `mise run validate`, against a mocked `T3` global. | `D/mise.toml:515` |
| Live check: `~/.t3/workflows/agent-workflows.ts` and `_lib/*.ts` are symlinks into `D/dotfiles/personal/t3/workflows/...`. | `ls -la ~/.t3/workflows` |

### 1.2 T3 workflow API surface used (complete catalogue)

The declared API (`W/_lib/t3-globals.d.ts:225-493`) is the user's own ambient typing of what T3 injects. "Uses" counts grep hits across `W/_lib`, excluding the `.d.ts` file.

| API | Used? | How it is used | Key sources |
|---|---|---|---|
| `T3.workflow(name, {version, payload, returns?, triggers?, resumeAfter?, asks?, concurrency?, onEnd?}, body)` | Yes, 9× | All at `version: 1`. Options in §1.3. | each `W/_lib/stages/*.ts` |
| `T3.step(name, {returns, retry?}, effect)` | Yes, about 67× | Every gh/git side effect is a journaled step. `retry: {times: 2, schedule: Schedule.exponential("2s"/"3s"/"5s")}` on loads, pushes and polls. | e.g. `triage.ts:62-66`, `implement.ts:309-324` |
| `T3.step.try` | Yes, 2× | Dispatcher poll (`dispatcher.ts:43-55`) and the PR merge attempt (`pr-lifecycle.ts:799-803`). | |
| `T3.agent(...)` | No | Only `agent.try` is used. | |
| `T3.agent.try(name, {brief, project, thread, returns, model, workspace, runtimeMode, interactionMode, title, issue, timeout})` | Yes, 5 call sites | Wrapped in `runAgentWithFallback`, which adds quota routing, a fallback model and rate-limit retries. `smoke` calls it directly. `environment` and `quiet` are never passed. | `W/_lib/stages/shared.ts:136-242`; `smoke.ts:70-84` |
| `T3.ask(name, {title, kind, choices, data?, links?, timeout})` | Yes, 8 call sites | See §1.4. All asks use a `timeout: "7 days"`. | |
| `T3.wait` (generic) and `T3.signal` / `T3.signalAll` | **No** | | |
| `T3.sleep(name, duration)` | Yes | Durable quota-wait sleeps of up to 200 rounds (`MAX_QUOTA_WAIT_ROUNDS`). | `shared.ts:106-109,126-129`; `routing.ts:61` |
| `T3.invoke` | **No** | Children start with `start()` (fire-and-forget) instead. | |
| `T3.within(pool, {limit}, body)` | Yes, 9× | Pools: `agent-pool:triage` (2), `agent-pool:to-tickets` (1), `agent-pool:review` (3), `repo-work:<repoId>` (1, a per-repo lock around implement, resume and every fix loop). | `triage.ts:101`, `to-tickets.ts:87`, `pr-lifecycle.ts:521`, `implement.ts:137,217`, `pr-lifecycle.ts:332,426,616,737` |
| `T3.title`, `T3.tags`, `T3.subject` | Yes | Titles like `Triage <id>#<n>`, `PR <id>#<n>`, `Daily sweep <date>`. Tags `[stage, repoId]`. Subject is the issue or PR URL. | every stage |
| `T3.stop(reason)` / `T3.skip(reason)` | Yes (36 / 19) | `skip` keeps idle dispatcher polls out of the Runs list (`dispatcher.ts:247-249`). | |
| `T3.start(def, payload, {key, subject})` | Yes, 17× | Idempotent run keys (§1.5). | |
| `T3.runs({workflow, keyPrefix, limit})` | Yes, 13× | Dedupes by key prefix and checks for active status (`running`/`waiting`/`paused`). | `dispatcher.ts:17-19,72-77` |
| `T3.cancel(runId, reason)` | Yes, 2× | Dispatcher cancels superseded-SHA `pr-lifecycle` runs and stale runs whose PR is closed or merged. | `dispatcher.ts:177-180,216-218` |
| `T3.store.entry(key, schema).get/.set` | Yes, 12× | Keys in §1.5. | |
| `T3.store.entries(prefix, schema)` | Yes, 2× | Run notes and retro dismissals. | `run-notes.ts:153`; `retro.ts:117` |
| `T3.store.transaction` | No | | |
| Triggers `T3.every("1 minute")` / `T3.daily("HH:MM")` | Yes | dispatcher every 1 min; sweep 07:17; retro 08:41; arch-review 09:11. | `dispatcher.ts:34`; `sweep.ts:24`; `retro.ts:52`; `arch-review.ts:107` |
| Triggers `T3.webhook`, `T3.issues.opened`, `T3.pullRequests.opened` | **No** | GitHub is polled by the dispatcher through `gh`. | |
| `T3.issues.list/read/comment/setState/create` | **No** | All issue operations go through the `gh` CLI (§1.7). | |
| `T3.pullRequests.wait(name, pr, {until: "checks", timeout: "90 minutes"})` | Yes, 1× | Waits for CI to settle before spending strong-model review quota. | `pr-lifecycle.ts:287-290` |
| `T3.pullRequests.comment(pr, body)` | Yes, 1× | Posts the review summary on the PR. | `pr-lifecycle.ts:559` |
| `T3.pullRequests.act(pr, "merge", {mergeMethod: "squash"})` | Yes, 1× | The merge. | `pr-lifecycle.ts:802` |
| `T3.pullRequests.list/read` | No | | |
| Workflow option `onEnd(payload, end)` | Yes, 4× | triage, to-tickets and implement run `clearWorkingLabel` (gh). pr-lifecycle records a run note when `stopped` and may start a retro. | `triage.ts:53`; `pr-lifecycle.ts:154-170` |
| Workflow option `resumeAfter` | Yes, 7× | Custom auto-resume schedule `WORKFLOW_RESUME_AFTER` = 5m, 15m, 30m, 30m, then 1h ×6, a bit over 7 hours. Comment: T3's default is 105 min. | `shared.ts:15-31` |

Agent run parameters (`T3.agent.try` via `runAgentWithFallback`):

| Parameter | Values used |
|---|---|
| `workspace` | Always `{type: "worktree", baseRef: "origin/<branch>", startFromOrigin: true}` for fresh threads. `<branch>` is the default branch, the PR head branch (fixes) or the PR base branch (review). `{type: "root"}` is never used. Continued threads pass `thread` and omit the workspace. |
| `runtimeMode` | Always `"full-access"`. |
| `interactionMode` | Always `"default"`. |
| `model` | `{instanceId, model, options}` from `ROUTE_CATALOG` (`routing.ts:70-108`), picked per tier. `claudeAgent`: `claude-sonnet-5-5` (standard) / `claude-opus-5-5` (strong), both with `effort: high`. `antigravity` (Gemini pool): `gemini-4-carbon-high` / `gemini-4-neon-high`. `antigravityClaude` (agy's Claude/GPT pool, same `antigravity` instance): `claude-sonnet-5-5` / `claude-opus-5-5` with `thought_level: high`. |
| `thread` | Reuses one thread across implement → resume → pr-lifecycle fix rounds. `implementThreadId` is passed into the pr-lifecycle payload for "zero-cold-start fixes" (`implement.ts:345-367`; `pr-lifecycle.ts:248-250`). |
| `issue` | `{project, url}`: links the issue to the agent thread (triage, to-tickets, implement). |
| `project` | Absolute repo path, e.g. `~/Projects/<repo>`; dotfiles uses `~/.local/share/dotfiles-repo` (`config.ts:157-171`). |
| `returns` | Always a `Schema.Struct`. The agent returns it via the `t3_submit_output` MCP tool (§5). |
| `timeout` | Triage 20m; to-tickets plan, review, retro and arch passes 30m; implement 60m; fixes 45m (default); smoke 5m. |
| `title` | Human-readable, e.g. `Implement <id>#<n>: <issue title>`. |
| `environment`, `quiet` | Not used. Remote or linked environments play no part in the workflows. |

### 1.3 Per-workflow options

| Workflow | payload | triggers | concurrency | resumeAfter | asks (kind → label) | onEnd |
|---|---|---|---|---|---|---|
| `triage` | `{repo, issueNumber, reason?, preferredProvider?}` | none (started) | 32 | custom | `external` → "Untrusted external issue" | clear `agent-working` |
| `to-tickets` | same | none | 32 | custom | `tickets` → "Approve ticket breakdown" | clear label |
| `implement` | same | none | 32 | custom | `clarify` → "Agent needs clarification"; `publish` → "Approve protected-path PR" (**declared but never asked**) | clear label |
| `pr-lifecycle` | `{repo, prNumber, headSha?, implementThreadId?, reason?}` | none | 32 | custom | `external`, `merge` → "Approve PR merge", `escalate` → "PR needs human intervention" | run note and maybe retro, on `stopped` |
| `sweep` | `T3.Tick` | `daily("07:17")` | 1 | custom | — | — |
| `retro` | `T3.Tick` | `daily("08:41")` | 1 | custom | `retro` → "Retro improvement for dotfiles" (**declared but never asked**) | — |
| `arch-review` | `T3.Tick` | `daily("09:11")` | 1 | custom | — | — |
| `dispatcher` | `T3.Tick` | `every("1 minute")` | 1 | — | — | — |
| `smoke` | `{provider?, repo?}` | none (manual start) | 1 | — | — | — |

Live `workflow_triggers` rows match exactly: `arch-review/daily:09:11:all`, `dispatcher/every:60000`, `retro/daily:08:41:all`, `sweep/daily:07:17:all` (DB).

### 1.4 Human questions (`T3.ask`): kinds and choices

| Workflow / ask name | kind | Choices (`requireReason` marked with \*) | data / links | Source |
|---|---|---|---|---|
| triage `approve-external-triage` | `external` | `triage`, `skip` | link to issue | `triage.ts:79-88` |
| to-tickets `approve-tickets` (when there are more than 8 tickets or the issue has the `spec:confirm` label) | `tickets` | `create`, `cancel` | `data {summary, preview}` and a link | `to-tickets.ts:144-154`; `config.ts:37` |
| implement `clarify-implement` | `clarify` | `reply`\*, `hold` | link. The answer text is fed back into the same agent thread. | `implement.ts:193-202,216-228` |
| pr-lifecycle `approve-external-pr` | `external` | `review`, `skip` | link | `pr-lifecycle.ts:201-210` |
| pr-lifecycle `escalate-conflict-<round>` | `escalate` | [`grant_round`], `retry`, `hold` | link | `pr-lifecycle.ts:44-76,304-312` |
| pr-lifecycle `escalate-ci-<round>` | `escalate` | [`grant_round`], `retry`, `hold` | `data {failedChecks}` and a link | `pr-lifecycle.ts:400-407` |
| pr-lifecycle `escalate-review-<round>` | `escalate` | [`grant_round`], `merge`, `retry`, `hold` | link | `pr-lifecycle.ts:585-592` |
| pr-lifecycle `approve-merge-<round>` (asked when the verdict is `human`, protected paths are touched, `mergePolicy` is manual, or the author is external) | `merge` | `merge`, `fix`\*, `hold` | `data {summary, findings, protectedFiles}` and a link | `pr-lifecycle.ts:688-726` |

The `grant_round` choice also reads the optional `reason` and passes it to the agent as an "Operator note" (`pr-lifecycle.ts:316-319`). Every ask times out after 7 days, and a timeout (`Option.None`) is treated as hold/stop.

Live state: 26 open waits, all in `pr-lifecycle` (20 `approve-merge-*` and 6 `escalate-*`). They hold 26 of the 32 `pr-lifecycle` concurrency places (`workflow_pool_places`: pool `pr-lifecycle`, size 32, 26 `held`) (DB). The `auth_sessions` table shows 7 sessions labelled `t3 workflow signal` (2026-12-13), so some answers came through the `t3 workflow signal` CLI (`T3/apps/server/src/cli/workflow.ts:310`). Whether those were typed by the user or by agents is UNVERIFIED.

### 1.5 Idempotency keys and store keys

| Kind | Format | Source |
|---|---|---|
| run key, triage | `triage/<owner/repo>#<n>/<issue.updatedAt>` | `dispatcher.ts:56-77` |
| run key, to-tickets | `to-tickets/<repo>#<n>/<updatedAt>` | `dispatcher.ts:93-104`; `triage.ts:197` |
| run key, implement | `implement/<repo>#<n>/<updatedAt \| created \| retro \| arch-review>` | `dispatcher.ts:113-124`; `to-tickets.ts:506`; `retro.ts:230` |
| run key, pr-lifecycle | `pr/<repo>#<pr>/<headSha>` | `dispatcher.ts:139`; `config.ts:338-350` |
| run key, retro catch-up | `retro/catchup/<repoId>/<noteKey>` and `retro/<repoId>/<noteKey>` | `retro.ts:272-276`; `run-notes.ts:191-195` |
| run key, arch-review | `arch-review/<repoId>/<sha12>` | `arch-review-state.ts:647-650` |
| store `pr-active-sha/<repoId>/<pr>` | `{runId, headSha}`, so the dispatcher ignores SHAs the workflow pushed itself | `dispatcher.ts:150-158`; `pr-lifecycle.ts:266-271` |
| store `pr-pass/<repoId>/<pr>` | last passing review's patch-id, to carry the review over after a base-only update | `pr-lifecycle.ts:262,505-512,680` |
| store `run-notes/<repoId>/<createdAt>_<runId>` | per-run notes that feed retro | `run-notes.ts:54,136` |
| store `retro/watermark/<repoId>`, retro dismissals | retro bookkeeping | `run-notes.ts:58`; `retro.ts:117,247` |
| store `arch-review/watermark/<repoId>` | arch-review bookkeeping | `arch-review-state.ts:102,502-511` |

Live `workflow_store`: 580 keys. `run-notes/*` 389, `pr-active-sha/*` 102, `pr-pass/*` 84, `arch-review/*` 3, `retro/*` 2 (DB, key prefixes only).

### 1.6 The 9 workflows (2–4 lines each)

| Workflow | What it does | Runs in window (DB) |
|---|---|---|
| **dispatcher** | Polls each enabled repo through `gh` every minute: up to 50 open issues and 50 open PRs. Starts triage for unlabelled or `needs-triage` issues. For `ready-for-agent` issues with no blockers, no sub-issues and no open PR, starts to-tickets (`spec`) or implement. Starts one pr-lifecycle per non-draft PR head SHA, and cancels superseded and closed/merged lifecycle runs. Idle polls end in `skip`. (`dispatcher.ts`) | 97 completed, 501 skipped |
| **triage** | Asks before triaging untrusted authors. Labels `agent-working`, then runs a standard-tier read-only agent (`triage` skill) in a fresh worktree under the `agent-pool:triage` pool (limit 2). Applies role labels plus `spec` / `tier:strong`, wires blockers with gh REST, comments a summary, records a run note, and chains to to-tickets or implement. Untrusted authors can never reach `ready-for-agent`; this is enforced in code. | 43 completed, 6 cancelled, 2 skipped, 2 stopped |
| **to-tickets** | Strong-tier agent (`to-tickets` skill) drafts vertical-slice tickets as structured output. Asks for approval when there are more than 8 tickets or `spec:confirm` is set. Then creates the sub-issues deterministically in dependency order via gh, wires sub-issue and blocked-by edges, labels them `ready-for-agent`, and starts implement for the unblocked ones. | 11 completed, 18 cancelled |
| **implement** | Strong or standard tier (`tier:strong` label) under the `repo-work:<id>` lock. The agent (`implement` + `tdd` skills) commits locally in a fresh worktree and is told never to push. Outcomes: `needs_info` (asks, then resumes the same thread), `self_blocked`, `no_output`, or `implemented`. Then deterministic pre-publish guards (protected paths, conflict markers, artifacts), `git push` and `gh pr create`, and a pr-lifecycle start that carries the thread id. | 80 completed, 44 skipped, 18 cancelled, 8 stopped |
| **pr-lifecycle** | Loops: `pullRequests.wait(checks)`, then conflict fix, CI fix (reads failed logs with `gh run view --log-failed`), then a strong-tier review (`agent-pool:review`, limit 3, `code-review` skill). The review summary is posted with `pullRequests.comment`. Then review-fix rounds within budgets (2 CI, 2 review, 2 conflict; 1 CI for Renovate), a deterministic merge gate with ask, and `pullRequests.act(merge, squash)`. After merge: closes linked issues and parent specs via gh, records arch-review and run-note state, starts newly unblocked implements, and may start retro or arch-review. | 60 completed, 81 cancelled, 26 waiting, 3 stopped |
| **sweep** | Daily 07:17. Re-queues `ready-for-agent` issues that are not blocked or already working (to-tickets or implement), and restarts pr-lifecycle for every open trusted or Renovate PR. | 2 completed |
| **retro** | Daily 08:41. For each retro-enabled repo with at least 10 unreviewed run notes, or older than 7 days: a strong-tier agent (`retro` skill) returns up to 5 findings. Project findings are filed as `retro`+`needs-triage` issues. `dotfiles_improvement` findings are filed on soodoh/dotfiles as `retro`+`ready-for-agent` and immediately start implement there (manual merge). Advances the watermark and chains a catch-up batch. | 6 completed, 1 skipped |
| **arch-review** | Daily 09:11 (and also started after merges when due). Watermarked by origin HEAD SHA; thresholds in `config.ts:92-103`. A strong agent scans hot spots (`improve-codebase-architecture` / `codebase-design`) for up to 3 candidates, then one strong agent per candidate writes a spec. Issues are filed via gh and routed to implement, to-tickets (`spec`) or a human. | 2 completed, 1 skipped |
| **smoke** | Manual. Runs `gh auth status`, then `selectModelForStage` (a usage-reading check), then one `agent.try` per route (`claudeAgent`, `antigravity`, `antigravityClaude`) with a 5-minute "echo" prompt. A health check for the providers and the gh login. | 2 completed |

Managed repos (`config.ts:184-282`): `t3-tui` (enabled, manual merge, verify with `bun run lint`) and `dotfiles` (enabled, manual merge, no auto-triage, verify with `mise run validate:fast`). `openfit`, `openbudget` and `openstudy` are present but `enabled: false` ("temporarily paused ... to conserve LLM usage", `config.ts:176-183`); their worktrees still exist under `~/.t3/worktrees/`. Trusted operators: `soodoh`, `app/soodoh-agent`, `soodoh-agent[bot]` (`config.ts:58-62`).

### 1.7 What the workflows do with `gh`/`git` versus T3 built-ins

| Operation | Mechanism | Source |
|---|---|---|
| List or view issues, list comments | `gh issue list/view -R` | `github.ts:202-290` |
| Edit labels (creating missing labels with `gh label create --force`) | `gh issue edit --add-label/--remove-label` | `github.ts:292-333` |
| Comment on, close, or create an issue | `gh issue comment/close/create` | `github.ts:335-395` |
| Sub-issue and blocker relations (read) | `gh api graphql` with `GraphQL-Features: issue_dependencies, sub_issues` | `github.ts:397-520` |
| Sub-issue and blocker relations (write) | `gh api --method POST repos/{o}/{r}/issues/{n}/sub_issues` and `.../dependencies/blocked_by` | `github.ts:667-724` |
| List, view and get the state of PRs; find the open PR for an issue | `gh pr list/view` | `github.ts:726-813` |
| Failed CI checks and logs | `gh pr checks --json`, then `gh run view --job --log-failed` | `github.ts:856-909` |
| Push and open a PR | `git push`, then `gh pr create` | `github.ts:1026-1100` |
| Pre-publish guards, diff inspection, patch-id, arch-review diffs | `git fetch/rev-parse/merge-base/diff/log --numstat/ls-tree/patch-id` | `github.ts:911-1020,1103-1160,618-665` |
| gh login check | `gh auth status` | `smoke.ts:46` |
| **Wait for CI** | **T3 `pullRequests.wait(until: "checks")`** (T3 forge; GitHub through `gh` login or a token, `T3/docs/user/source-control.md:11`) | `pr-lifecycle.ts:287` |
| **Review comment on the PR** | **T3 `pullRequests.comment`** | `pr-lifecycle.ts:559` |
| **Squash-merge** | **T3 `pullRequests.act(merge)`** | `pr-lifecycle.ts:802` |
| Quota-aware model routing | Not T3. Reads `~/.cache/ai-usage/snapshot.json`; `GET http://cli-proxy-usage-status:8318/v1/provider-status` with a key (env var names `CLIPROXY_USAGE_STATUS_KEY`/`CLIPROXYAPI_API_KEY` or the file `/run/secrets/t3code_cli_proxy_api_key`); `agy usage --json` with T3's antigravity OAuth token file staged into a temp HOME. | `routing.ts:455-505,590`; key-name reads only |

Agent briefs forbid agents from pushing, opening or merging PRs, or posting comments themselves (`prompts.ts:106-107,136,181,207,325`). They name repo skills: `triage`, `to-tickets`, `implement`, `tdd`, `code-review`, `retro`, `writing-for-agents`, `improve-codebase-architecture`, `codebase-design` (`prompts.ts:26,48,103,136,207,273,326`).

---

## 2. Dotfiles T3 settings and how mise applies them

### 2.1 mise `[dotfiles]` entries for T3

| Target | Source | Mode | Profile / file |
|---|---|---|---|
| `~/.t3/userdata/themes/tokyo-night.json` | `dotfiles/common/t3/themes/tokyo-night.json` | `copy` (T3 opens theme files with O_NOFOLLOW) | all, `D/mise.toml:321-322` |
| `~/.t3/userdata/settings.json` (layer `common`) | `dotfiles/common/t3/settings.json` | `merge = true` (T3 rewrites the file atomically, so mise merges only the keys it owns) | all, `D/mise.toml:318-320,323` |
| `~/.t3/userdata/client-settings.json` (layer `common`) | `dotfiles/common/t3/client-settings.json` | merge | all, `D/mise.toml:324` |
| `~/.t3/userdata/client-settings.json` (layer `defaults`) | `dotfiles/common/t3/client-settings.defaults.json` (`{}`) | `merge = "missing"` | all, `D/mise.toml:325` |
| `settings.json` / `client-settings.json` (layer `shared`) | `dotfiles/personal/t3/{settings,client-settings}.json` | merge | personal, `D/mise.personal.toml:31-33` |
| `settings.json` (layer `platform`) | `dotfiles/personal/t3/settings.linux.json` (`workflowsEnabled: true`) | merge | personal-linux, `D/mise.personal-linux.toml:7` |
| `~/.t3/workflows` | `dotfiles/personal/t3/workflows` | `symlink-each`, `manifest = "git"` | personal-linux, `D/mise.personal-linux.toml:8` |
| `settings.json` (layer `platform`) | `settings.macos.json` (`workflowsEnabled: false`) | merge | personal-macos, `D/mise.personal-macos.toml:21` |
| `~/.t3/userdata/desktop-settings.json` | `dotfiles/macos/t3/desktop-settings.json` (`serverExposureMode: "local-only"`, `tailscaleServeEnabled: true`) | merge | personal-macos, `:23`; work-macos `D/mise.work-macos.toml:161` |
| work `settings.json` / `client-settings.json` | `dotfiles/work/t3/*.json` | merge | work-macos, `D/mise.work-macos.toml:157-159` |

Other T3 references in dotfiles:

- `npm:t3 = "0.1.16"` is the CLI and server pin (`D/mise.toml:98`).
- `brew-cask:t3-code` is the macOS desktop app (`D/mise.toml:152`).
- The `configure:tailscale-operator` task (`D/mise.toml:377-395`, called from `[tasks.bootstrap]` at `:343`) runs `sudo tailscale set --operator=$USER` so T3 can manage Tailscale Serve. It exits early on anything but macOS (`[ "$(uname -s)" = Darwin ] || exit 0`), so it never runs on the Linux server.
- fish applies a TokyoNight ANSI palette when `TERM_PROGRAM=t3code`, a workaround for T3's terminal drawer palette (`D/dotfiles/common/fish/config.fish:48-60`).
- `ai-usage` reads T3's antigravity provider instances and token files (`D/ai-usage/README.md:28,42`; `D/ai-usage/src/providers/antigravity.ts:444-517`).
- README: macOS **Login Items** keep T3 online for the iOS app, and the iOS app is paired with each Mac through Tailscale HTTPS QR (`D/README.md:448-450`). On work machines, two Antigravity instances keep OAuth tokens in separate files under `~/.t3/userdata/providers/antigravity/` (`D/README.md:387-394`).

### 2.2 Setting keys the user manages (values shown only where non-secret and load-bearing)

| File | Keys |
|---|---|
| common `settings.json` | `addProjectBaseDirectory` ("~/Projects"), `defaultAppearance` (dark), `defaultTheme` (tokyo-night), `enableDeviceSupport` (true), `idleCompaction` ("onReturn"), `providerInstances.codex {driver, enabled:false}`, `providerInstances.claudeAgent {driver, usageAccess:"allowed"}`, `providerInstances.antigravity {driver, enabled, usageAccess, environment[{name:"AGY_CLI_FORCE_FILE_TOKEN_STORAGE", value:"1", sensitive:false}]}` |
| personal `settings.json` | `providerInstances.antigravity {displayName, config.authMethod:"oauth-personal"}` |
| common `client-settings.json` | `confirmQuit` ("double-click"), `fontFamilyCode`, `fontFamilyTerminal` (FiraCode Nerd Font Mono), `providerModelPreferences.claudeAgent.hiddenModels` (10) |
| personal `client-settings.json` | `providerModelPreferences.claudeAgent.modelOrder` (10 entries, including `copilot/*` models) |
| work `settings.json` (structure only) | `workflowsEnabled`; `providerInstances.claudeAgent.displayName`; `providerInstances.claudeAgent-llm-hub {driver, displayName, enabled, usageAccess, config.binaryPath, config.launchArgs}`; `providerInstances.antigravity {displayName, config.authMethod, config.gcpProject, config.gcpLocation}`; `providerInstances.antigravity-personal {driver, displayName, enabled, usageAccess, environment[1], config.authMethod}` |
| work `client-settings.json` (structure only) | `providerModelPreferences.claudeAgent.modelOrder[10]`, `claudeAgent-llm-hub.hiddenModels[11]`, `claudeAgent-llm-hub.modelOrder[3]` |

Takeaway: **several instances of the same driver** (`claudeAgent` plus `claudeAgent-llm-hub` with a custom `binaryPath`/`launchArgs`; `antigravity` plus `antigravity-personal`), **per-instance env vars**, per-instance `usageAccess`, and per-driver model hide/order lists are all in active use.

---

## 3. Home lab (soodoh/home-lab, read through `gh api`)

### 3.1 The `t3code` service (`HL services/t3code.yml`)

| Aspect | Fact | Line |
|---|---|---|
| Image | `ghcr.io/soodoh/dotfiles-linux:latest@sha256:...`: a public OSS base built from dotfiles (mise Debian slim, fish, Playwright Chromium libs) with "zero proprietary harnesses baked in" | 10-13 |
| Identity | `container_name: t3code`, `hostname: t3-host`, `user: 1000:1000`, `init`, `no-new-privileges`, `cap_drop: ALL`, `mem_limit: 32g`, `shm 2g`, `pids 4096` | 14-32 |
| Entrypoint | `/opt/t3code/entrypoint.sh` | 35 |
| Env (names) | `HOME=/home/dev`, `SHELL=/usr/bin/fish`, `MISE_ENV=personal,personal-linux`, `CLIPROXYAPI_BASE_URL=http://cli-proxy-internal:8317/`, `CLIPROXY_USAGE_STATUS_BASE_URL=http://cli-proxy-usage-status:8318`, `GOOGLE_GEMINI_BASE_URL`, `T3CODE_HOST=0.0.0.0`, `T3CODE_PORT=3773`, `T3CODE_TELEMETRY_ENABLED=false`, `DOCKER_HOST=tcp://t3code-dind-internal:2376` with TLS | 36-52 |
| Docker secrets (names only) | `t3code_cli_proxy_api_key`, `t3code_context7_api_key`, `t3code_ynab_api_token`, `t3code_bw_clientid`, `t3code_bw_clientsecret` | 53-58, 140-150 |
| Volumes | `/srv/home-lab-state/t3code-data` → `/home/dev` (all state: `~/.t3`, `~/Projects`, mise installs); DinD client certs; the entrypoint and sync scripts mounted read-only | 59-78 |
| Health | TCP connect to 127.0.0.1:3773 | 79-90 |
| Networks | `egress`, `cli-proxy-ingress`, `t3code-ingress` (internal /29), `t3code-dind-net` (internal) | 91-95, 152-162 |
| Sidecar `t3code-dind` | Rootless Docker-in-Docker, `privileged: true` (an exemption in `infrastructure/policy/contracts/invariants.rego:276-280`), 24g. Used for agent build/test containers, so the host docker socket stays out of t3code. | 97-138 |

### 3.2 Container scripts

- `HL services/data/t3code/entrypoint.sh`:
  - reads the 5 docker secrets into env vars and exports 6 names: `CLIPROXYAPI_API_KEY`, `CONTEXT7_API_KEY`, `YNAB_API_TOKEN`, `BW_CLIENTID`, `BW_CLIENTSECRET`, plus `GEMINI_API_KEY`, which is set to the same value as `CLIPROXYAPI_API_KEY` rather than read from its own secret (11-23; alias at :16);
  - runs `sync-dotfiles.sh` (25);
  - seeds `settings.json` → `usageLimitSources["cliproxy-cli-proxy-usage-status"] = {kind:"cliproxy", label, url, managementKey, enabled}`. Its comment says T3 moves the inline key into its secret store and redacts `settings.json` (27-67);
  - `exec mise ... exec -- t3 serve --host 0.0.0.0 --port 3773` (69-70).
- `HL services/data/t3code/sync-dotfiles.sh`:
  - clones or `pull --ff-only` the dotfiles repo (10-18);
  - runs `mise dot apply --yes` for `personal,personal-linux` (23);
  - rewrites `~/.claude/settings.json env.ANTHROPIC_BASE_URL` to the internal CLIProxyAPI (25-35);
  - installs `node npm:t3 gh` first, then the full toolchain (harnesses, nvim, `bun ci` for pi-extensions, the docker compose plugin) (37-53);
  - on a cold volume, `gh auth login` is done interactively **in T3's terminal** (comment at 41-44, 52).

### 3.3 Ansible role `t3code_dotfiles_sync`

- systemd timer `home-lab-t3code-dotfiles-sync.timer`, `OnCalendar *-*-* 06:30:00`, `RandomizedDelaySec 5m`, `Persistent` (`defaults/main.yml:2-8`; `tasks/main.yml:47-76`), with a host flock (`tasks/main.yml:7-10,39-40`).
- Helper `t3code-dotfiles-sync.sh`:
  - compares the container's dotfiles HEAD with remote `main` and runs `sync-dotfiles.sh` in place through `docker exec` (13-29);
  - **restarts the container only if the `t3` binary changed or `dotfiles/personal/t3/workflows/` changed** (33-45);
  - **defers the restart while any `claude|pi|agy|nvim` process is running** (52-56).
- Wired in `HL ansible/playbooks/site.yml:75-78` (tag `t3code-sync`).

### 3.4 How T3 is reached remotely and where it runs

| Fact | Source |
|---|---|
| Host: `docker-host` (Ansible inventory, reached over Tailscale SSH). The compose root includes `./services/t3code.yml`. | `HL ansible/inventory/hosts.yml` (hosts `docker-host`, `proxmox`); `HL docker-compose.yml:6` |
| Route: Traefik router `t3code`, `Host(t3.ts.diloreto.com)`, entryPoint `tailnet`, TLS cert `*.ts.diloreto.com` (ACME DNS-01 via Route53) → `http://t3code:3773` | `HL services/data/traefik-tailnet/dynamic/routes.yml:22-30,178-181`; `traefik-tailnet/traefik.yml` |
| Middleware `t3code-proto` forces `X-Forwarded-Proto: https`, because Traefik sends `wss` on WebSocket upgrades and "t3code's DPoP URL verifier only normalizes scheme when it is https" | `routes.yml:149-154` |
| `traefik-tailnet` publishes **only** `100.116.163.42:443` (the reviewed Tailscale IP) and joins the `t3code-ingress` network. It is the only consumer of `t3code-ingress`. | `HL services/infra.yml` (traefik-tailnet block, `ports`, `networks`) |
| DNS: Route53 `A *.ts.diloreto.com` → Tailscale ingress IP (`var.tail_ingress_ipv4`) | `HL infrastructure/tofu/aws-foundation/tail-ingress.tf:15-20` |
| Backups: `t3code-data` is backed up by borgmatic, minus regenerable caches (mise installs, nvim lazy, `.cache`, `node_modules`, `target`, `.venv`, ...) | `HL ansible/roles/borgmatic_backup/templates/config.yaml.j2:49,105-116` |
| State dirs: `t3code-data`, `t3code-dind`, `t3code-dind-certs/{ca,client}`, uid 1000, mode 0700 | `HL ansible/roles/compose_native/defaults/main.yml:40-44` |
| Key rotation: rotating `T3CODE_CLI_PROXY_API_KEY` re-renders the compose credentials and redeploys `t3code` plus `cli-proxy-usage-status` | `HL docs/operations.md:836-839`; `HL docs/compose-secrets.md:196-199` |
| CLIProxyAPI usage sidecar: `cli-proxy-usage-status`, read-only and keyed, built for self-hosted T3 | `HL services/cli-proxy-api.yml:42-47` |
| T3 Connect / relay | Not referenced anywhere in home-lab. Access is Tailscale + Traefik only. Laptops use Tailscale Serve (`D/README.md:450`). |

---

## 4. Live local T3 state on t3-host (key names and counts only)

| Item | Finding |
|---|---|
| `~/.t3/` | `caches/`, `projects/` (**empty**), `runtime/`, `tools/`, `usage-host-id`, `userdata/`, `workflows/` (symlinks), `worktrees/{dotfiles-repo, openbudget, openfit, openstudy}` |
| `~/.t3/userdata/` (excluding `secrets`, which was not opened) | `settings.json`, `client-settings.json`, `keybindings.json` (+ `keybindings-migrations`), `model-manifest.json`, `server-runtime.json`, `statev2.sqlite` (about 1.39 GB plus WAL), `themes/tokyo-night.json`, `providers/antigravity/<sha256>/` (one instance), `usage-*.json` caches, `logs/`, `attachments/`, `server-browser/`, `provider-processes/` |
| `settings.json` keys | `providerModelPreferences.claudeAgent.{hiddenModels[10], modelOrder[10]}`, `projectSettingsFolded`, `providerDisplayNamesMigrated`, `enableDeviceSupport`, `githubStarPromptDismissed`, `idleCompaction`, `workflowsEnabled=true`, `defaultTheme`, `defaultAppearance`, `environmentName`, `addProjectBaseDirectory`, `providerInstances.{codex{driver, enabled=false}, claudeAgent{driver, usageAccess}, antigravity{driver, displayName, environment[1], enabled, usageAccess, config.authMethod}}`, `usageLimitSources.cliproxy-cli-proxy-usage-status.{kind, label, url, managementKey, enabled}`. **Verified:** `managementKey` holds the 6-character redaction placeholder `SECRET_REDACTED` = six U+2022 bullets (`T3/apps/server/src/settingsSecrets.ts:32`). It was checked by character class only; no secret value was read. The real key lives in the T3 secret store `~/.t3/userdata/secrets/`, which was not opened. |
| `client-settings.json` keys | `confirmQuit`, `fontFamilyCode`, `fontFamilyTerminal`, `providerModelPreferences.claudeAgent.{hiddenModels[10], modelOrder[10]}` |
| `keybindings.json` | A list of 96 `{command, key}` entries. Top command namespaces: thread 19, composer 13, modelPicker 12, terminal 9, preview 8, usage 8, chat 5, workspace 4, rightPanel 4. Not managed by dotfiles. **Verified: all 96 are T3 defaults, with no customisations.** The `(command, key)` set equals T3's `DEFAULT_KEYBINDINGS`: 78 literal entries plus 18 generated `thread.jump.1-9` and `modelPicker.jump.1-9` entries (`T3/packages/shared/src/keybindings.ts:62-170`). T3 writes the defaults on first run (`T3/apps/server/src/keybindings.ts:489`). The file mtime (2026-12-12 14:57) matches `keybindings-migrations`. |
| Projects (`projection_projects`) | 7 rows: `Projects` (deleted), `openfit`, `openstudy`, `openbudget`, `websites`, `dotfiles` (→ `~/.local/share/dotfiles-repo`), `t3-tui` |
| Threads (`orchestration_v2_projection_threads`, live) | 832 total. By provider/runtime/interaction: antigravity/full-access/default 566, claudeAgent/full-access/default 248, antigravity/auto/plan 9, claudeAgent/auto/plan 9. By creation source: provider/agent 430, server/system 393, web/user 5, mcp/agent 4. 800 have `workflowRun`. |
| Turn items | 51,817. Types (partial list): command_execution 18,031, dynamic_tool 16,473, reasoning 9,853, file_change 2,311, assistant_message 2,117, user_message 1,243, checkpoint 561, subagent 417, web_search 290, approval_request 21, user_input_request 7, handoff 2. Verification found these types missing from that list (counts from a recheck at about 20:15Z, when the total was 52,076): `todo_list` 185, `file_search` 107, `system_notice` 96, `notification` 40, `error` 31, `run_interrupt_request` 23, `run_interrupt_result` 22 |
| T3 thread search coverage (verification addition) | T3's `orchestration.searchThreads` FTS index excludes archived, deleted, subagent, side-chat, **workflow-step**, delegated and departed threads (`T3/apps/server/src/orchestration-v2/messageSearchIndex.ts:22-39`). It indexes only finished user and assistant message text, not tool activity (`:46-57`). On this server only **3 of 835** live threads pass that filter (393 are workflow steps and 437 are subagents). In other words, T3's built-in search covers almost none of this server's actual work. |
| Workflow tables | `workflow_runs` 1,014; `workflow_store` 580; `workflow_waits` 26 open; `workflow_signals` 2,925; `workflow_hooks` 0; `workflow_triggers` 4 |
| Unused T3 features (0 rows) | `scheduled_tasks`, `peer_environment_links`, `issue_tracker_accounts`/`bindings`, `projection_thread_pull_requests`, `pull_request_review_guides`, `task_folders`, `auth_connect_devices` |
| Auth sessions by client | `t3 thread cli` 217 (bearer, bot; scopes orchestration read/operate, settings:write, source-control:write), `t3 workflow signal` 7, `t3 cli` 5 (scope `access:write` only), `t3 pair` macOS desktop 1 (DPoP), `iPhone` iOS mobile 1 (DPoP), `t3-tui-bun-proof` Linux 3 (bearer and DPoP). **Verification:** `t3 thread cli` is the default label of the CLI helper `withThreadTools` (`T3/apps/server/src/cli/thread.ts:261-290`). Each CLI command gets a short-lived MCP client session, which is revoked when the command ends. The helper is used by every `t3 thread …` command and by `t3 workflow` subcommands other than `signal` (`T3/apps/server/src/cli/workflow.ts:92,136,173,225,242,298`). `t3 workflow signal` labels its session with the current thread's title when run inside a thread, otherwise `t3 workflow signal` (`workflow.ts:310`), and it goes through the `t3_workflow` MCP tool with `action: "signal"`. All 217 + 7 + 5 + 3 bot/CLI/proof sessions are revoked; only `t3 pair` and `iPhone` are active. |

---

## 5. T3 MCP tools exposed to agents: backing feature and actual reliance

Definitions are in `T3/apps/server/src/mcp/toolkits/<kit>/tools.ts` (`Tool.make` line given). "Observed" counts come from `DB` turn items in the 36-hour window: `agy` = `toolName "t3-code.<tool>"` (antigravity), `cl` = `"mcp__t3-code__<tool>"` (Claude). "Workflow reliance" means whether the user's workflow code depends on the tool indirectly. Instruction references: **none** of `D/**` or `t3-tui/docs/agents/*.md` names any of these tools (grep). The only guidance agents get about them is T3's injected instructions (`T3/packages/provider-core/src/server/orchestrationInstructions.ts:64-73`, the "T3 Code browser" SubagentStart text) and each tool's description. Tools marked `alwaysLoad` (not deferred behind ToolSearch): `t3_background_wait` (`orchestrator/tools.ts:175`), `request_secret` (`:229`), `send_to_user` (`message/tools.ts:38`).

| Tool | Backing T3 server feature | Defined at | Observed (agy/cl) | Workflow / instruction reliance |
|---|---|---|---|---|
| `t3_submit_output` | Structured run output for `T3.agent({returns})`. The workflow engine re-prompts the agent until the output fits the schema. | `thread/tools.ts:265`; `T3/apps/server/src/workflows/workflowAgent.ts:418-419`; `orchestration-v2/runOutput.ts:53` | 305 / 143 | **Critical.** Every `agent.try` with `returns` in all 9 workflows depends on it. |
| `tool_search` / `tool_call` (T3 deferred-tool shim) | MCP tool exposure and search | `McpToolExposure.ts`; `orchestrationInstructions.ts:73` | 287 (+10 tool_call) / 0 (Claude uses its own ToolSearch) | Implicit: how agy reaches deferred tools |
| `link_issue` | Thread↔issue links (issue panel beside a thread) | `issues/tools.ts:351` | 45 / 13 | Description says "Link every issue you work on". Agents do it on their own. The workflows also pass `issue:` to `T3.agent`. |
| `link_pull_request` / `link_pull_requests` | Thread↔PR links and status | `pullRequests/tools.ts:397,411` | 11 / 1 ; 0 | Agents do it on their own |
| `ci_logs` | PR check logs (forge) | `pullRequests/tools.ts:935` | 1 / 9 | Low. The workflows use `gh run view --log-failed` instead. |
| `send_to_user` | Mid-turn Markdown message to the user | `message/tools.ts:11` | 0 / 5 | Low |
| `t3_background_wait` | Keeps the thread "Working" for background shells and Monitors | `orchestrator/tools.ts:151` | 0 / 4 | Low (alwaysLoad) |
| `delegate_task` / `task_status` / `task_cancel` | Delegated child-agent tasks (orchestrator, subagent threads) | `orchestrator/tools.ts:94,108,123` | 4 / 0 ; 0 ; 0 | Low. Native provider subagents dominate (430 provider-created threads, 417 `subagent` items). |
| `orchestrator_capabilities` | Provider/model catalogue for delegation | `orchestrator/tools.ts:80` | 3 / 0 | Low |
| `t3_thread_list` / `t3_thread_read` | Thread projection read | `orchestrator/tools.ts:246,260` | 3 / 0 ; 3 / 0 | Low |
| `t3_project_list` / `t3_project_update` | Project registry | `project/tools.ts:60,98` | 1 / 1 ; 0 / 2 | Low |
| `list_issues` / `read_issue` / `create_issue` | Issue tracker (forge) | `issues/tools.ts:244,270,284` | 0 / 2 ; 0 / 1 ; 1 / 0 | Low. Repo docs prescribe `gh issue ...` (`t3-tui/docs/agents/issue-tracker.md:7-16`). |
| `pull_request_read` / `pull_request_update` / `pull_request_respond` | PR forge API | `pullRequests/tools.ts:724,800,826` | 0 / 1 ; 0 / 1 ; 1 / 0 | Low |
| `list_thread_pull_requests`, `list_scheduled_tasks`, `t3_pending_request` | PR links; scheduled tasks; pending user questions | `pullRequests/tools.ts:461`; `orchestrator/tools.ts:191`; `thread/tools.ts:149` | 1 / 0 each | Negligible |
| `comment_on_issue`, `set_issue_state`, `unlink_issue`, `list_thread_issues` | Issue tracker | `issues/tools.ts:310,333,365,378` | 0 | None (gh used) |
| `pull_request_create`, `pull_request_list`, `pull_request_merge`, `pull_request_review` | PR forge API (push+open, list, merge with expectedHeadSha, review) | `pullRequests/tools.ts:773,747,880,859` | 0 | None. Workflows forbid agents to push or merge; deterministic code does it. |
| `ci_rerun` | Re-run checks | `pullRequests/tools.ts:957` | 0 | None |
| `watch_pull_request` / `unwatch_pull_request` | PR watch reactor (wakes a thread on CI or review events) | `pullRequests/tools.ts:490,505`; `orchestration-v2/PullRequestWatchReactor.ts` | 0 | None. The workflows use `pullRequests.wait` instead. |
| `unlink_pull_request(s)` | PR links | `pullRequests/tools.ts:429,443` | 0 | None |
| `write_pull_request_guides` / `read_pull_request_guide` | PR review-guide generation | `pullRequests/tools.ts:550,567` | 0 | None (`pull_request_review_guides` table empty) |
| `create_threads` | Create top-level threads in the same checkout | `orchestrator/tools.ts:232` | 0 | None |
| `schedule_task` / `delete_scheduled_task` / `run_scheduled_task_now` | Scheduled tasks (prompt on a timer or webhook) | `orchestrator/tools.ts:178,205`; `thread/tools.ts:243` | 0 | None (`scheduled_tasks` table empty; the user uses Workflows instead) |
| `request_secret` | Private secret-entry card (secret store, one-use `secretRef`) | `orchestrator/tools.ts:217` | 0 | None observed (alwaysLoad, so it is always available) |
| `t3_workflow_stop` | Stops a running *Claude* (native) workflow in a thread | `orchestrator/tools.ts:136` | 0 | None |
| `t3_thread_send/wait/interrupt/handoff/update/configure/transfer/organize/search/launch/send_attachments` | Thread orchestration: messaging, wait, interrupt, cross-env move, rename, model switch, fork/merge, pin/snooze, search, launch | `orchestrator/tools.ts:292,305,319,344,275`; `thread/tools.ts:175,188,36,215`; `project/tools.ts:138`; `attachment/tools.ts:50` | 0 | None |
| `t3_queue` | Queued-message management | `thread/tools.ts:104` | 0 | None |
| `t3_attachment_prepare_upload` / `t3_attachment_discard` | Attachment upload | `attachment/tools.ts:34,44` | 0 | None |
| `t3_environment_read/preferences_update` | Environment identity, load and prefs | `environment/tools.ts:68,85` | 0 | None |
| `t3_environment_link/links/unlink` | Linked (peer) environments | `orchestrator/tools.ts:372,358,386` | 0 | None (`peer_environment_links` empty) |
| `t3_mcp_servers_read` / `t3_mcp_server_update` | Environment MCP server registry | `environment/tools.ts:125,139` | 0 | None |
| `t3_project_create/read/delete/clone` | Project registry, git clone | `project/tools.ts:85,75,108,122` | 0 | None |
| `t3_worktree_handoff/list/status` | Thread worktrees | `worktree/tools.ts:28,63,44` | 0 | None (the workflows get worktrees through `workspace: {type:"worktree"}`) |
| `t3_preview_list/close` | Browser preview tab controls | `previewControls/tools.ts:26,42` | 0 | None |
| `preview_status/open/dialog/navigate/resize/set_appearance/snapshot/act/evaluate/wait_for/recording_start/recording_stop` | Built-in preview browser automation (`PreviewAutomationBroker`) | `preview/tools.ts:60-227` | 0 | None observed. T3 injects the "T3 Code browser" SubagentStart guidance. |
| `device_list/open/screenshot/close` | iOS Simulator and Android Emulator panel (`enableDeviceSupport: true` is set in dotfiles) | `device/tools.ts:30,51,73,88` | 0 | None observed |
| `html_preview` / `html_render` | Inline HTML renders | `html/tools.ts:28`; `html/handlers.ts:86`; `packages/shared/src/htmlRender.ts:11` | 0 | None |
| `t3_theme_read/set` | T3 app theming | `theme/tools.ts:27,55` | 0 | None |
| (not in the task list, but present) `t3_workflow`, `t3_thread_force_stop`, `t3_thread_group`, `t3_thread_import`, `t3_feedback` | Durable-workflow start/list/signal from agents, and others. `t3_thread_import` is offered only to linked peer environments (`McpInvocationContext.linkedCallersOnly`, `project/tools.ts:227`); it is the receiving side of "Continue on another machine". | `workflow/tools.ts:18`; `orchestrator/tools.ts:331`; `thread/tools.ts:82`; `project/tools.ts:209`; `feedback/tools.ts:25` | 0 agent calls | `t3_workflow` is **indirectly used**: the `t3 workflow` CLI (including the 7 `signal` sessions) calls it over MCP (`T3/apps/server/src/cli/workflow.ts:313-316`). |

Non-T3 tools seen in the same window, for context: Claude `Read` 14,416, agy `manage_task` 326, `send_message` 305, `manage_subagents` 104, Context7 241, `Skill` 81.

---

## 6. Requirements a replacement must meet to switch T3 off (derived from the facts above)

### (a) Interactive daily-driver needs

1. Run Claude Code (`claudeAgent`, routed through CLIProxyAPI via `ANTHROPIC_BASE_URL`) and Antigravity/agy (`antigravity`, ACP, `oauth-personal`) as first-class harnesses. Support several named instances per driver, each with its own env vars (e.g. `AGY_CLI_FORCE_FILE_TOKEN_STORAGE=1`), `binaryPath`/`launchArgs`, `authMethod`/`gcpProject`/`gcpLocation`, an isolated per-instance OAuth token dir, and `usageAccess` (§2.2). Codex is configured but disabled.
2. Model selection with options: Claude `effort`, agy `thought_level`, and per-instance model hide/order lists (§1.2, §2.2).
3. Threads in `full-access`/`default` mode (most common) and `auto`/`plan` mode (18 threads) (§4).
4. Show native provider subagents. The code-review skill spawns paired "Spec"/"Standards" subagents (430 provider-created threads, 417 `subagent` items) (§4).
5. Integrated terminals. The user runs `gh auth login` in T3's terminal on a cold container (`HL sync-dotfiles.sh:41-52`), and the fish palette hook targets the T3 terminal (`D/dotfiles/common/fish/config.fish:48-60`).
6. Worktree-per-thread with `startFromOrigin` and a `baseRef` (§1.2), stored under a server-managed root (`~/.t3/worktrees/<project>/`).
7. Project registry of absolute paths, including a project outside `~/Projects` (dotfiles), plus a default base directory for new projects (`addProjectBaseDirectory`) (§2.2, §4).
8. Clients: a macOS desktop app and an iPhone app today (DPoP-paired), and the t3-tui terminal client. Laptops also run their own local server, loopback only behind Tailscale Serve, so the iOS app can reach a Mac (§2.1, §4).
9. Appearance: a custom theme (tokyo-night JSON), dark default, code and terminal font families, and `confirmQuit` (§2.2). The 96 keybindings are all T3 defaults, with no user customisation (verified, §4).
10. In-thread linking of issues and PRs (agents call `link_issue` and `link_pull_request` on their own; §5).
11. Usage and quota visibility per provider pool. A `cliproxy` usage-limit source and `agy usage` feed both T3's usage UI and the workflow router (§1.7, §3.2).

### (b) Automation / workflow needs

1. **A durable workflow engine** that survives restarts. It needs:
   - journaled named steps with retry and exponential backoff;
   - `try` variants that return a failed outcome instead of throwing;
   - durable `sleep` (quota waits of up to about 200 rounds);
   - per-workflow concurrency caps (32 or 1);
   - named FIFO step pools (`within`, with limit 1 acting as a lock);
   - `stop`/`skip`/cancelled outcomes;
   - an `onEnd` hook;
   - a custom auto-resume schedule for paused runs (about 7 hours);
   - pause on agent failure with manual or automatic resume (§1.2-1.3).
2. **Triggers:** an interval (`every 1 minute`) and local-time `daily` (07:17, 08:41, 09:11), plus manual start (`smoke`). Webhook and issue/PR-opened triggers are not needed today (§1.2).
3. **Run registry:** start by idempotency key with a subject (URL), and query runs by workflow, key prefix, status and limit. Needs cancel with a reason, titles, tags and subjects for display and filtering (§1.5-1.6). Keep up to 500 skipped runs or an equivalent (the dispatcher produces many `skip`s).
4. **Agent steps:**
   - start a fresh thread in a project with model, workspace strategy, runtime and interaction mode, title, linked issue and timeout;
   - continue an existing thread by id;
   - get **typed structured output** validated against a schema, with re-prompting on a misfit (the `t3_submit_output` contract);
   - return the thread id so later steps can reuse it (§1.2, §5).
5. **Human-in-the-loop questions:**
   - `kind`, `title`, choices with descriptions and `requireReason`, `data` and `links` payloads, and a 7-day timeout;
   - an inbox to answer them from desktop or mobile ("Needs you"), plus a CLI equivalent (`t3 workflow signal`, used 7 times);
   - 26 questions were open at once (§1.4).
6. **A persistent KV store** with get/set/entries-by-prefix, about 580 keys (§1.5).
7. **Forge operations** for `pullRequests.wait(until checks, timeout)`, PR comment, and PR squash-merge. These could also be done with `gh` (§1.7).
8. **Host tooling on PATH**, with `gh` authenticated as the user and `git` push credentials: `gh` (issues, labels, GraphQL sub-issues and dependencies, REST relations, PR list/view/create/checks, `run view --log-failed`), `git`, `agy` (`agy usage --json`) and `node`. Plus HTTP access to `cli-proxy-usage-status` and read access to the provider token-file location (§1.7).
9. **Workflow code loading:** the scripts are TypeScript (Effect v4 generators) loaded from a folder of symlinks, hot-reloaded or loaded on container restart, and tested with a mocked `T3` global under `node --test`. A non-T3 engine would have to host or port about 7.7k lines (§1.1). (Whether the replacement keeps TS scripts is a decision, not recorded here.)
10. **Provider quota routing** (`routing.ts`) is user code, but it depends on server facts: provider instance ids, the model catalogue, and option ids (`effort`, `thought_level`) (§1.2).

### (c) Deployment / home-lab needs

1. A headless server process (`t3 serve --host 0.0.0.0 --port 3773`) in a non-root, cap-dropped container with HOME on a bind volume holding all state. Health check: TCP connect (§3.1).
2. Config via merge-friendly JSON files that external tools (mise `dot apply` with `merge = true` and `merge = "missing"`) can co-own while the server rewrites them atomically. The server also needs to accept secrets seeded into config and move them into a secret store (`usageLimitSources.*.managementKey`) (§2.1, §3.2).
3. Secrets come in as Docker secret files and are exported to env vars (`CLIPROXYAPI_API_KEY`, `GEMINI_API_KEY`, `CONTEXT7_API_KEY`, `YNAB_API_TOKEN`, `BW_CLIENTID`, `BW_CLIENTSECRET`). Agents and MCP servers inherit them (§3.2).
4. Remote access only through Tailscale: Traefik TLS at `t3.ts.diloreto.com` on the Tailscale IP. WebSocket upgrades must work behind a reverse proxy that sets `X-Forwarded-Proto` (today forced to `https` for DPoP) (§3.4). On Macs: loopback plus Tailscale Serve (§2.1). No T3 Connect.
5. Daily in-place dotfiles sync. The container restarts only when the server binary or the workflow files change, and only when no `claude|pi|agy|nvim` process is running (§3.3). A replacement must tolerate restarts mid-run (durability) and ideally expose an "agents active?" signal.
6. Docker access for agents through a rootless DinD sidecar over TLS (`DOCKER_HOST`) (§3.1).
7. Backup-friendly state layout: a single HOME volume, with caches excluded by path (§3.4).
8. Telemetry off (`T3CODE_TELEMETRY_ENABLED=false`) (§3.1).
9. Version pinning through mise (`npm:t3 = 0.1.16`) and a public dotfiles base image (§2.1, §3.1).

### (d) Agent-facing MCP tool needs (by observed reliance)

| Priority (by evidence) | Tools |
|---|---|
| **Must have** (the workflows break without it) | `t3_submit_output`, or an equivalent structured-result channel for agent steps |
| **Used by agents unprompted** (dozens of calls) | `link_issue` (58), `link_pull_request` (12); a deferred-tool search shim (`tool_search` 287) if tools are deferred |
| **Occasional** (3–10 calls) | `ci_logs` (10), `send_to_user` (5), `t3_background_wait` (4), `delegate_task` (4), `orchestrator_capabilities` (3), `t3_thread_list` (3), `t3_thread_read` (3) |
| **Rare** (1–2 calls) | `list_issues`, `t3_project_update`, `t3_project_list`, `read_issue`, `create_issue`, `pull_request_read`, `pull_request_update`, `pull_request_respond`, `list_thread_pull_requests`, `list_scheduled_tasks`, `t3_pending_request` |
| **Never observed** | All `preview_*`, `device_*`, `html_*`, `t3_theme_*`, `t3_environment_*`, `t3_mcp_server*`, `t3_worktree_*`, `t3_attachment_*`, `t3_queue`, most `t3_thread_*`, scheduled-task tools, PR create/merge/review/watch/guides, issue comment/state/unlink, `request_secret`, `create_threads`, `t3_workflow_stop` |

The user's own instructions never name a T3 MCP tool. Repo agent docs route issue and PR work to the `gh` CLI (`t3-tui/docs/agents/issue-tracker.md`).

---

## UNVERIFIED / gaps

- The 36-hour DB window may under-represent interactive use, and use on the user's Macs, which run their own local T3 servers with workflows off. Those were not inspected.
- Who drives the 217 `t3 thread cli` sessions (agents, scripts or the user) is unknown. Each session is one `t3 thread …` or non-signal `t3 workflow …` CLI invocation (verified, §4). Who typed them is still unknown.
- ~~Whether `keybindings.json` holds user customisations~~: resolved. They are all T3 defaults (§4).
- Whether mobile push notifications for the Needs-you inbox are relied on is unknown.
- Whether T3 auto-registers a project when `T3.agent({project: <path>})` names an unregistered path is unknown.
- ~~Whether `managementKey` is redacted at rest~~: resolved. It is redacted to the `SECRET_REDACTED` placeholder (§4).
- `implement`'s `publish` ask kind and `retro`'s `retro` ask kind are declared but never asked (verified by grep). Whether they are intentionally reserved is unknown.

---

## 7. Missing area filled during verification: terminal multiplexer use (relevant to decomposition option 3)

| Fact | Source |
|---|---|
| herdr `0.9.5` is installed **on macOS only** (`os = ["macos"]`); the Linux home-lab server has no herdr. `which herdr tmux zellij` on t3-host finds none of them. | `D/mise.toml:65`; local `which` |
| herdr config is templated for personal-macos and work-macos | `D/mise.personal-macos.toml:15`; `D/mise.work-macos.toml:129` |
| Two pinned herdr plugins (`herdr_focus_notify_ref`, `herdr_sesh_ref`) are bootstrapped by `dotfiles/common/herdr/plugin.py` | `D/mise.toml:40-41,337` |
| herdr agent integrations are installed for Claude (`herdr integration install claude`) and agy (`antigravity-cli`), with a custom `agent-detection.py` | `D/mise.toml:406-407,419-420` |
| pi reports its working/blocked/idle state to herdr through a local pi extension, `pi-extensions/packages/agent-state` ("Herdr socket adapter") | `D/pi-extensions/packages/agent-state/README.md:1-13` |
| The restart-deferral check in the home-lab sync looks only for `claude\|pi\|agy\|nvim` processes; nothing in it involves a multiplexer | `HL ansible/roles/t3code_dotfiles_sync/files/t3code-dotfiles-sync.sh:53` |

So on laptops, herdr is the user's interactive agent multiplexer for Claude, agy and pi. On the server, the T3 terminal drawer plays that role.

---

## Verification

Adversarial pass on 2026-12-14 (about 20:15Z), against the live DB (read-only), the dotfiles checkout `f803277b`, home-lab `7e13b1ac` via `gh api`, and T3 `v0.1.16`. No secret values were read. `managementKey` was checked by character class only.

### Claims checked (24)

| # | Claim | Result |
|---|---|---|
| 1 | 800 of 832 threads have `workflowRun`; creation sources 430/393/5/4 | **Confirmed** (now 834 to 835 threads with provider/agent at 432, from live growth; workflowRun is still 800) |
| 2 | Provider/runtime/interaction split 566/248/9/9 | Confirmed (claudeAgent full-access is now 250, from drift) |
| 3 | 9 workflows registered from `agent-workflows.ts:21-42` in the stated order | Confirmed |
| 4 | Workflow line count of 7,688 | **Corrected** to 7,654 (19 files, `wc -l`). The test is 1,335 lines (confirmed). |
| 5 | API usage counts: step 67, step.try 2, agent.try 5, ask 8, within 9, stop 36, skip 19, start 17, runs 13, cancel 2, store.entry 12, store.entries 2, workflow 9; invoke, signal, webhook and issues all 0 | Confirmed by regex count over `W/_lib` (excluding `.d.ts`) |
| 6 | `pullRequests.wait/comment/act` at `pr-lifecycle.ts:287/559/802` | Confirmed |
| 7 | T3 default resumeAfter is "105 min" | Confirmed: `DEFAULT_RESUME_AFTER` = 5m + 20m + 80m = 105m (`T3/apps/server/src/workflows/workflow.ts:991-995`). The user's schedule is 5,15,30,30 + 1h×6 (`shared.ts:15-31`). |
| 8 | Route catalogue models and options | Confirmed (`routing.ts:70-108`) |
| 9 | MCP tool call counts (t3_submit_output 305/143, tool_search 287, link_issue 45/13, …) | Confirmed exactly from `orchestration_v2_projection_turn_items` (`dynamic_tool`, `$.toolName`). Plus one stray `mcp__t3-code__salute_ToolSearch` and one `Run tool_search`. |
| 10 | `alwaysLoad` tools: `t3_background_wait` (:175), `request_secret` (:229), `send_to_user` (message:38) | Confirmed (`"anthropic/alwaysLoad": true`) |
| 11 | Tool definition line numbers in the §5 table | Confirmed for every row that was sampled (98 `Tool.make` sites listed) |
| 12 | "~90 tools" | **Corrected** to about 100 (98 `Tool.make` plus `html_render` and the `tool_search`/`tool_call` shim) |
| 13 | Empty tables (`scheduled_tasks`, `peer_environment_links`, issue tracker, PR links, review guides, `task_folders`, `auth_connect_devices`) | Confirmed, all 0 |
| 14 | Workflow table counts (runs 1,014, store 580, triggers 4, hooks 0) | Confirmed (runs now 1,013, after pruning skipped runs; T3 keeps 500 skipped runs per workflow, `T3/docs/user/workflows.md:89`, and dispatcher skipped = 500 exactly) |
| 15 | 26 open waits (20 approve-merge, 6 escalate) and 26 of 32 pool places | Drift: now 27 open waits = 20 `approve-merge`, 5 `escalate-review`, 1 `escalate-ci`, plus 1 `wait-checks` (a `pullRequests.wait`); 27 places held. The substance holds. |
| 16 | Auth sessions by client and method | Confirmed. Added scopes for `t3 cli` (`access:write`), the revocation state, and the origin of the `t3 thread cli` label. |
| 17 | `managementKey` redaction "not checked" | **Resolved**: it is the 6-bullet `SECRET_REDACTED` placeholder |
| 18 | Keybindings customisation UNVERIFIED | **Resolved**: all 96 equal T3 defaults |
| 19 | mise `[dotfiles]` line numbers | **Corrected** (`mise.toml:318-325`, not 320-327) |
| 20 | `[tasks.bootstrap]` sets the tailscale operator | **Corrected**: a separate `configure:tailscale-operator` task, macOS only |
| 21 | Entrypoint reads 5 secrets into the 6 env var names | **Clarified**: `GEMINI_API_KEY` is an alias of the CLIProxy key |
| 22 | Ansible sync: 06:30, 5m jitter, restart only when the t3 binary or workflows change, defer on `claude\|pi\|agy\|nvim` | Confirmed (`defaults/main.yml`, `t3code-dotfiles-sync.sh:26-59`) |
| 23 | Traefik route, `t3code-proto` middleware and the DPoP comment | Confirmed (`routes.yml:22-30,148-154,178-181`) |
| 24 | No user instruction file names a T3 MCP tool | Confirmed by grep of `D/**` (the only hit is a test name, `test_t3_settings_merge_…`) |

### Corrections made
See rows 4, 12, 17-21 above. Also: the turn-item type list was incomplete (7 types added); a T3 search-coverage fact was added (§4); and `t3_workflow` is now marked as indirectly used through the `t3 workflow` CLI.

### Residual doubts
- The live counts drift by minutes. Every number is a snapshot taken between 20:09Z and 20:15Z.
- `compacted-at-v2` cause, Mac-side usage, push-notification reliance and project auto-registration remain UNVERIFIED (not re-checked).
- `HL services/infra.yml` (traefik-tailnet ports and the specific Tailscale IP) and `HL docs/*` line refs were not re-fetched.
