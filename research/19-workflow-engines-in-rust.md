# 19 — Durable workflow engines and scripting runtimes in Rust (facts, not decisions)

Gathered 2026-12-14 for [soodoh/hame#19](https://github.com/soodoh/hame/issues/19). The question: what can **stead** build its v1 durable workflow engine on, and how could workflow _definitions_ be written? This file collects facts and trade-offs. The decision belongs to the grilling ticket that depends on this one.

Terms follow `GLOSSARY.md` on `docs/rename-to-hame` (Hame, stead, Environment, Harness, Thread, Project). "Run", "step", "ask", "pool" and "store" are T3's workflow words. They are used here the way T3 uses them, because the owner's workflows are written against them.

## Sources

| Source                   | Revision / version                                                                                                                     | Where                                                                         |
| ------------------------ | -------------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------- |
| T3 Code                  | tag `v0.1.16`                                                                                                                          | `/tmp/t3code-research/repo`, cited as `T3/…`                                  |
| Owner's T3 workflows     | dotfiles working tree, 2026-12-14                                                                                                      | `~/.local/share/dotfiles-repo/dotfiles/personal/t3/workflows`, cited as `W/…` |
| Effect                   | npm `effect@4.2.0`, the version T3 pins (`T3/pnpm-workspace.yaml:79`)                                                                  | `/tmp/r19/effect-pkg/package/src`, cited as `effect/…`                        |
| Earlier research         | `research/04-user-t3-usage.md` on `research/t3-usage-and-home-lab`; `research/01-t3-server-core.md` on `research/t3-feature-inventory` | cited as `R04 §x`, `R01`                                                      |
| crates.io API            | queried 2026-12-14 (`https://crates.io/api/v1/crates/<name>`)                                                                          | versions, licences, download counts                                           |
| GitHub API               | queried 2026-12-14 (`gh api repos/<owner>/<repo>`)                                                                                     | stars, licence, last push, contributors                                       |
| Project READMEs and docs | fetched 2026-12-14 from each repo's default branch                                                                                     | linked inline                                                                 |

Download counts are crates.io "recent downloads" (the last 90 days), as the API reported them on 2026-12-14. Star counts are GitHub's on the same day.

---

## 1. What the engine has to do

### 1.1 The features the owner's workflows use

R04 §1.2–1.6 and §5(b) list them, with file:line citations. In short:

| Need                                                      | How the owner uses it                                                                                                                           | Source           |
| --------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------- | ---------------- |
| Journaled named steps, with retry and exponential backoff | `T3.step(name, {returns, retry})` about 67 times. `retry: {times: 2, schedule: Schedule.exponential(...)}`                                      | R04 §1.2         |
| `try` variants that return a failure instead of throwing  | `T3.step.try` 2 times; `T3.agent.try` at 5 call sites                                                                                           | R04 §1.2         |
| Agent steps                                               | Start a fresh Thread or continue one; schema-typed output with re-prompting until it fits (`t3_submit_output`); timeout; get the thread id back | R04 §1.2, §5(b)4 |
| Human asks with timeouts                                  | `T3.ask` at 8 sites. Kinds, choices with `requireReason`, `data`, `links`, all with a 7-day timeout. 26 were open at once                       | R04 §1.4         |
| Durable sleep                                             | `T3.sleep`, quota waits of up to 200 rounds                                                                                                     | R04 §1.2         |
| Pools and concurrency caps                                | Per-workflow `concurrency` (32 or 1). Named FIFO pools via `T3.within(pool, {limit}, body)` 9 times, `limit: 1` used as a per-repo lock         | R04 §1.2–1.3     |
| Key-value store                                           | `T3.store.entry(key).get/set`, `T3.store.entries(prefix)`. 580 live keys                                                                        | R04 §1.5, §4     |
| Triggers                                                  | `T3.every("1 minute")`; `T3.daily("07:17")` and two more local times                                                                            | R04 §1.2         |
| Start, cancel and list by key                             | `T3.start(def, payload, {key, subject})` 17 times; `T3.runs({workflow, keyPrefix, limit})` 13 times; `T3.cancel(runId, reason)` 2 times         | R04 §1.2, §1.5   |
| Run outcomes and hooks                                    | `stop`/`skip`; `onEnd`; custom `resumeAfter` (about 7 hours); pause on failure and resume                                                       | R04 §1.2         |
| Forge built-ins                                           | `pullRequests.wait(until checks)`, `.comment`, `.act(merge)`. Everything else goes through the `gh` CLI                                         | R04 §1.2, §1.7   |
| Code loading                                              | TypeScript, loaded from a folder of symlinks, hot-reloaded; tested with a mocked `T3` global under `node --test`                                | R04 §1.1, §5(b)9 |

The owner's workflow code is 7,654 lines in 19 files, including the 493-line `W/_lib/t3-globals.d.ts`, plus a 1,335-line test file (R04 §1). The largest files are `pr-lifecycle.ts` (957 lines), `github.ts` (1,166), `routing.ts` (805) and `arch-review-state.ts` (654) (`wc -l`, this session).

### 1.2 How T3 builds its engine

These facts matter for "build it ourselves", because T3's design is the reference.

- **It sits on Effect's workflow and cluster modules.** `T3/apps/server/src/workflows/WorkflowEngine.ts:4-31` imports `ClusterWorkflowEngine`, `MessageStorage`, `Sharding` and `SingleRunner` from `effect/cluster`, and `DurableDeferred` and `WorkflowEngine` from `effect/workflow`. `workflow.ts:15` uses `Activity`, `DurableClock`, `DurableDeferred` and `Workflow`. Effect marks these modules `@stability unstable` (`effect/workflow/Activity.ts:9`, `effect/workflow/WorkflowEngine.ts:10`). The `workflow/` and `cluster/` sources together are 25,059 lines in `effect@4.2.0`, and `workflow/` alone is 4,712.
- **T3's own engine code** is 9,514 lines in 16 non-test files under `T3/apps/server/src/workflows/`. The largest are `WorkflowStore.ts` (1,997), `WorkflowEngine.ts` (1,708), `workflow.ts` (1,237) and `WorkflowRuntime.ts` (1,102).
- **Replay is by re-execution.** On resume the workflow body runs again from the top. Each `Activity` returns its stored result instead of running again. "Only completed activity results are memoized. If the activity suspends while … the parent workflow replays. Side effects before the suspension can repeat" (`effect/workflow/Activity.ts:136-138`).
- **The journal is keyed by step name.** `claim(name)` rejects two steps with the same name in a run: "Names are unique in a run" (`T3/…/workflows/workflow.ts:95-122`). It also reserves `@pool:` names and the cleanup step's name.
- **Sleep** is `DurableClock.sleep` with `inMemoryThreshold: Duration.zero`, so even a short sleep is persisted. It sits between two journaled activities that record when it opened and closed (`workflow.ts:380-410`).
- **Asks and other waits** are `DurableDeferred`s named `wait/<name>` (`workflow.ts:427`). A signal that arrives before its wait is buffered in `workflow_mail` for 7 days by default (`110_Workflows.ts`, comment on `workflow_mail`; `WorkflowEngine.ts:95` `DEFAULT_SIGNAL_TTL = Duration.days(7)`).
- **An agent step is not one long activity.** It is a journaled "open a wait and watch this turn" activity, then a `DurableDeferred.await` that the engine resolves when the turn ends (`T3/…/workflows/workflowAgent.ts:286-335`). A restart in the middle of an agent turn therefore resumes the watch. It does not start the agent again.
- **Failure parks the run.** It is not ended. `Workflow.SuspendOnFailure` is set on every engine workflow: "A failure parks the run instead of ending it; only an explicit resume wakes it" (`workflow.ts:1095-1102`).
- **Idempotency.** Each run is `Workflow.make(…, {idempotencyKey})` (`workflow.ts:1096-1098`). A unique index on `(workflow, idempotency_key)` makes "a key names one run of a workflow whatever its version" (`T3/apps/server/src/persistence/Migrations/110_Workflows.ts`, `workflow_runs_key`).
- **Tables.** T3 has 13 `workflow_*` tables (R01): runs, steps, waits, mail, marks, signals, triggers, hooks, store, run_references, pool_places, run_result_previews and opened_run_receipts. They sit beside the Effect engine's own journal tables ("The engine journals each run in tables of its own", `110_Workflows.ts:3-4`). Pools are durable FIFO rows whose `state` is `queued`, `held`, `away` or `returning` (`118_WorkflowPools.ts:6-17`).
- **No sandbox.** Workflow files are loaded in the server process. T3 assigns the `T3`, `Effect`, `Schema`, `Option`, `Duration` and `Schedule` globals and then calls `import(url)` (`T3/…/workflows/WorkflowRuntime.ts:167-189`). The scripts have full Node access. The owner's scripts use it: `node:child_process` `execFile` (`W/_lib/exec.ts:1`), `node:fs`, `node:os`, `node:path` and `node:crypto` (`W/_lib/config.ts:1-3`, `W/_lib/routing.ts:1-4`, `W/_lib/arch-review-state.ts:1-2`), plus `fetch` (`W/_lib/routing.ts:508`).
- **No determinism enforcement.** T3 has no check beyond unique names. The owner's code reads the clock inside step bodies, which replay safely. Two spot-checks: `W/_lib/stages/retro.ts:69-74` and `W/_lib/stages/pr-lifecycle.ts:678-683`. Not every one of the roughly 20 `Date.now()`/`new Date()` sites was audited.
- **Daily triggers** use the server's local time and are skipped if missed by more than 10 minutes while offline (`T3/docs/user/workflows.md`, "Triggers"; `WorkflowEngine.ts:127` `localNow`).

---

## 2. Embeddable durable-execution crates

### 2.1 Overview

| Crate / project                                        | Latest (crates.io)                                                           | Licence                                                | Storage                                                                                             | Runs in-process?                                              | Health (2026-12-14)                                                                              |
| ------------------------------------------------------ | ---------------------------------------------------------------------------- | ------------------------------------------------------ | --------------------------------------------------------------------------------------------------- | ------------------------------------------------------------- | ------------------------------------------------------------------------------------------------ |
| **duroxide** (Microsoft)                               | `0.2.1`, 2026-11-26; README says "currently in preview"                      | MIT                                                    | Built-in SQLite provider (file or in-memory); Postgres via `duroxide-pg 0.2.0`; `Provider` trait    | Yes, on Tokio                                                 | 252★, 68 forks, pushed 2026-12-14; 36,353 recent downloads; top contributor 258 commits, next 17 |
| **durare** (community DBOS SDK)                        | `0.5.0`, 2026-10-07                                                          | MIT OR Apache-2.0 (crate); repo says Apache-2.0        | Postgres, SQLite (sqlx), in-memory; DBOS system schema                                              | Yes                                                           | 21★, pushed 2026-12-14; 1,620 recent downloads; 531 of 533 commits by one author                 |
| **dbos** (official DBOS Rust SDK)                      | `0.6.0`, 2026-11-10                                                          | MIT                                                    | **Postgres only** ("no … external dependencies except Postgres"; no `sqlite` path in the repo tree) | Yes                                                           | 53★, pushed 2026-12-14; 72,947 recent downloads                                                  |
| **sayiir**                                             | `1.0.0` (core, runtime, persistence), 2026-06-07                             | MIT                                                    | Postgres, in-memory, Cloudflare D1. No SQLite backend in the repo tree                              | Yes                                                           | 84★, pushed 2026-12-13; about 1,000 recent downloads per crate                                   |
| **Obelisk**                                            | `0.41.5` stable, `0.43.0-rc.26` tagged 2026-12-13; README says "Pre-release" | **AGPL-3.0** (`wit/` is MIT); CLA required             | SQLite or Postgres                                                                                  | **No.** It is a server binary with a CLI, REST API and Web UI | 772★, pushed 2026-12-14; 7,219 commits by one author                                             |
| **Restate**                                            | server `v1.8.1` (2026-10-21); `restate-sdk 0.13.0`                           | Server **BSL 1.1** (Apache-2.0 after 4 years); SDK MIT | Restate server's own log and RocksDB                                                                | **No.** The SDK talks to a separate `restate-server`          | 4,822★; SDK 1,028,663 recent downloads                                                           |
| **Temporal** (`temporalio-sdk`, `temporalio-sdk-core`) | `1.4.0` / `0.13.0`, 2026-12-07                                               | MIT                                                    | Temporal server                                                                                     | **No.** Needs a Temporal server (a Go service)                | 560★; 5.5M recent downloads (sdk-core also powers the TS/Python/.NET/Ruby SDKs)                  |

Sources: the crates.io API; the GitHub API; READMEs of [duroxide](https://github.com/microsoft/duroxide), [durare](https://github.com/SamuelXing/durare), [dbos-transact-rust](https://github.com/dbos-inc/dbos-transact-rust), [sayiir](https://github.com/sayiir/sayiir), [obelisk](https://github.com/obeli-sk/obelisk) and [sdk-rust](https://github.com/temporalio/sdk-rust); [restate LICENSE](https://github.com/restatedev/restate/blob/main/LICENSE).

**Newer or smaller entries.** These were found by crates.io keyword search (`durable-execution`, `durable`) and checked only at the level of their description and repository statistics. **Their feature claims are UNVERIFIED.**

| Crate                       | Version                       | Description (from crates.io)                                                                   | Repo stats            |
| --------------------------- | ----------------------------- | ---------------------------------------------------------------------------------------------- | --------------------- |
| `tokeira-engine`            | 0.9.1 (2026-12-13)            | "Embeddable Temporal-compatible durable execution engine"                                      | 4★, created 2026-03   |
| `substantial`               | 0.6.0 (2026-12-13)            | "Brokerless durable execution", with Wasm workflows                                            | 9★, MPL-2.0           |
| `assay-workflow`            | 0.4.9 (2026-11-09)            | Durable workflow engine on PostgreSQL 18 and SQLite; "Embeddable library or standalone server" | 4★                    |
| `aion-rs`                   | 0.31.0 (2026-09-18)           | "Transport-agnostic … durability, replay, timers, and supervision"                             | repo URL returned 404 |
| `autumn-harvest`            | 0.11.0 (2026-11-21)           | Postgres-backed durable workflow engine                                                        | 3★                    |
| `resonate-sdk`              | 0.6.0 (2026-07-22)            | Resonate SDK (needs a Resonate server)                                                         | 8★                    |
| `durable-workflow`          | 6.0.0 (2026-12-14)            | Client and worker SDK for "Durable Workflow Server"                                            | 3★                    |
| `aws-durable-execution-sdk` | 1.1.0 (2026-12-10)            | AWS Lambda Durable Functions only                                                              | 18★                   |
| `flawless`                  | 1.0.0-beta.3 (**2024-12-09**) | Durable execution "toolkit"                                                                    | no repo listed; stale |
| `golem-rust`                | 3.0.4                         | SDK for the Golem platform (a separate cluster, not a library)                                 | Golem 1,528★          |
| `underway`                  | 0.2.0 (2025-07-16)            | "Durable step functions via Postgres"                                                          | 176★                  |
| `apalis` + `apalis-sqlite`  | 1.4.0 / 1.2.0                 | Background job processing, cron, SQLite. A job queue, **not** replay-based durable execution   | 1,534★                |

### 2.2 duroxide

Everything below is from the [README](https://github.com/microsoft/duroxide/blob/main/README.md), [ORCHESTRATION-GUIDE.md](https://github.com/microsoft/duroxide/blob/main/docs/ORCHESTRATION-GUIDE.md) and [external-events.md](https://github.com/microsoft/duroxide/blob/main/docs/external-events.md).

- **Model.** It follows the Durable Task Framework and Temporal style. Orchestrations are deterministic `async` Rust functions on an `OrchestrationContext`; activities do the I/O. History events are matched by correlation id, and the code replays turn by turn ("How it works").
- **Determinism.** You use `ctx.join`/`ctx.select2` instead of `tokio::join!`/`select!`, and `ctx.utcnow()`/`ctx.new_guid()` for time and ids. The replay engine **detects nondeterminism** and fails the turn (`docs/durable-futures-internals.md` §"Nondeterminism Detection"). Changing a `.with_tag()` "will cause a **nondeterminism error** on replay of any in-flight instance" (guide line 938).
- **Primitives that match the owner's needs:**
  - activities with retry, backoff and per-attempt timeout;
  - `schedule_timer` (durable);
  - `schedule_wait` plus `select2(timer, event)` for an ask with a timeout (README "Timers and external events");
  - sub-orchestrations; `continue_as_new`;
  - `cancel_instance(id, reason)`;
  - a per-instance **KV** (`set_kv_value`/`get_kv_value`/`get_kv_all_values`), with a cross-instance read `get_kv_value_from_instance` (guide 1087-1115).
- **Gaps against the owner's needs:**
  - **Signals sent before the wait are dropped.** "Early events are dropped: if no subscription exists yet … the event is dropped" (external-events.md). The FIFO `enqueue_event`/`dequeue_event` queue buffers instead, but only once the instance has started.
  - **No global KV with prefix listing.** The KV is per instance, while `T3.store` is global. A separate table would be needed.
  - **Listing is by status, not by key prefix.** The management API has `list_all_instances`, `list_instances_by_status` and `list_executions` (guide 1490+). Instance ids are caller-chosen, so `T3.runs({keyPrefix})` would mean listing and then filtering, or a side index.
  - **Concurrency limits are per activity and in memory.** `register_with_admission` uses a Tokio `Semaphore` (guide 552-600). Nothing is durable or FIFO, and nothing holds a limit across several steps the way `T3.within` does.
  - **No cron or daily triggers.** Nothing was found in the guide (searched "cron", "recurring").
- **Versioning.** `register_versioned_typed(name, "1.0.1", f)`. Upgrades happen at `continue_as_new`, not at restart. "Never remove old version registrations while instances might still be running them" (guide 2836-2876).
- **Lifecycle.** `Runtime::prepare` → `start_execution` → `shutdown_with_grace`. An internal fault triggers "zero-grace shutdown of the affected Runtime" (README "Worker lifetime").
- **Other languages.** There are `duroxide-node` (TS) and `duroxide-python` SDKs over the same runtime (README "The Duroxide family"). They run Node or Python as the host, not JS inside Rust.

### 2.3 durare (and the DBOS model)

Everything below is from the [README](https://github.com/SamuelXing/durare/blob/main/README.md) and its source (`src/context.rs`, `src/engine.rs`, `src/provider.rs`, `src/schedule.rs`, `src/determinism.rs`).

- **Model.** DBOS-style, with ordinary async functions and `#[durare::step]` / `#[durare::workflow]` macros. Each operation is recorded in `operation_outputs` "keyed by a deterministic per-execution counter and guarded by the operation's name" (README "How it works"). A divergent replay raises `Error::UnexpectedStep` (`src/determinism.rs` module doc).
- **Matches to the owner's needs:**
  - **Steps** with retry, backoff and a predicate (`StepOptions`).
  - **Durable sleep** (`ctx.sleep`).
  - **An ask with a timeout.** `ctx.recv::<T>(topic, timeout)` returns `Ok(None)` on timeout (`src/context.rs:3110-3135`). Messages are durable FIFO and consumed exactly once (README table).
  - **Queues** with per-process and global concurrency limits, rate limits, priorities and deduplication. These come closest to per-workflow `concurrency` caps.
  - **Cron.** Six-field cron in an IANA time zone (`ScheduleSpec.cron_timezone`, `src/schedule.rs:94-95`), plus pause, resume, trigger and backfill.
  - **Management.** `list_workflows(&ListFilter)` with `workflow_id_prefix`, `name` and `status` filters (`src/provider.rs:748-786`), which match `T3.runs({keyPrefix})`. Also `cancel_workflow`, `resume_workflow`, `fork_workflow` from a step, and `ctx.patch` for changing code while runs are in flight.
  - Child workflows; `set_event`/`get_event` (per-workflow key/value); streams.
- **Gaps against the owner's needs:**
  - **No global KV store.** `set_event` belongs to a workflow.
  - **No named pool that spans several steps** inside a run. Queues limit whole workflows.
  - **Bus factor of 1.**
  - Version `0.5`, first published 2026-07-11.
- **Guarantees** (README table): workflow transitions are exactly once; step side effects are at least once; `#[transaction]` SQL is exactly once; cron fires once per tick.
- **Tooling.** It works with DBOS tooling through the shared schema, and an optional `admin` HTTP server offers the "standard DBOS endpoints".

### 2.4 sayiir, Obelisk, Restate, Temporal (why each is a weaker fit, as facts)

- **sayiir.** "Graph-based, continuation-driven execution … no replay", which resumes "from the last checkpoint, not from the beginning of your workflow history" (README). Workflows are composed with a `workflow!{ steps: [...] }` macro. Its status table lists Postgres and Cloudflare D1 backends and no SQLite.
- **Obelisk** ([README](https://github.com/obeli-sk/obelisk)):
  - Workflows are WASM components run under wasmtime `51.0.1`, with "runtime guaranteed determinism".
  - It ships a Web UI with a "time-traveling debugger", and runs on SQLite or Postgres.
  - It has **JavaScript workflows**: `crates/workflow-js-runtime` embeds a fork of Boa (`obeli-sk-boa-engine 1.0.0-obeli-sk.15`, workspace `Cargo.toml:396`) compiled to a wasm32 component. A custom `getrandom` backend there fills randomness with zeros "for deterministic behavior" (`crates/workflow-js-runtime/src/lib.rs:1-17`).
  - It is a separate server, AGPL-3.0, pre-1.0 ("Expect changes in CLI, REST API, WIT, and database schema").
  - It is useful **prior art** for deterministic JS in Rust; it is not a library to link.
- **Restate.** The server is a Rust distributed system with crates such as `bifrost`, `partition-store`, `rocksdb` and `timer-queue` (repo `crates/`). It is licensed BSL 1.1, and running it for your own workflows is explicitly permitted ("Any type of production deployment of Restate that is invoking services or workflows written by the Licensee"). Using it would mean a second daemon next to stead.
- **Temporal.** The Rust SDK is `1.4.0`, but it needs a Temporal server, and the README's integration tests "start an ephemeral server". That would also mean a second daemon, written in Go, which conflicts with "Rust everywhere" (map Notes).

### 2.5 A practical constraint: one SQLite in the dependency graph

`libsqlite3-sys` declares `links = "sqlite3"` ([its Cargo.toml](https://github.com/rusqlite/rusqlite/blob/master/libsqlite3-sys/Cargo.toml), line 10), so Cargo allows only one version of it per build.

- `duroxide 0.2.1` (optional) and `durare 0.5.0` depend on `sqlx ^0.8`.
- `sqlx-sqlite 0.8.6` needs `libsqlite3-sys ^0.30.1`.
- The latest `rusqlite 0.44.0` needs `libsqlite3-sys ^0.41.0`. `rusqlite 0.32.1` is the last version on `^0.30.1`.
- `sqlx 0.9.1` (latest) is on `>=0.30.1, <0.41.0`.

So if stead used rusqlite for its own tables (Threads, settings) together with either crate, it would be pinned to `rusqlite 0.32.x` or would have to use sqlx 0.8 everywhere. All of this is from crates.io dependency data, 2026-12-14.

---

## 3. Building it ourselves on SQLite

### 3.1 What exists to copy

- **T3's design (MIT)**, §1.2: re-execution replay, a journal keyed by step name, `DurableDeferred` waits with a buffered mailbox, persisted sleep, park-on-failure, idempotency keys, and the 13-table run, step, wait and pool model.
- **The tables are the spec.** The `110_Workflows.ts` and `118_WorkflowPools.ts` schemas already carry the comments that explain each column. The owner's 26 open asks, 580 store keys and 4 triggers all live in these tables (R04 §4).
- **Effect's journal semantics.** Activity results are memoized by name. Retry attempts are replayed with recorded times and seeded randomness (`effect/workflow/Activity.ts:159-181`).

### 3.2 The design choice that matters most: name-keyed or position-keyed journals

|                                           | Name-keyed (T3 / Effect)                                                                                            | Position-keyed (duroxide, durare, Temporal)                                                                                          |
| ----------------------------------------- | ------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------ |
| Identity of a step                        | Its unique name in the run (`workflow.ts:95-122`)                                                                   | Order and correlation id or sequence counter, plus a name or type guard                                                              |
| Divergence detection                      | None beyond duplicate names. A renamed step just runs again                                                         | Built in: `UnexpectedStep` (durare) or a nondeterminism error (duroxide)                                                             |
| Editing a script while runs are in flight | Adding steps or reordering code tends to keep working. A step replays if its name exists in the journal             | Any change in the order of durable calls breaks in-flight runs unless it is versioned or patched (`ctx.patch`, `register_versioned`) |
| Loops                                     | Names must carry the loop index (the owner already does this: `check-due-${policy.id}`, `save-pass-patch-${round}`) | Positions take care of it                                                                                                            |

T3 hot-reloads edited workflow files under live runs (`T3/docs/user/workflows.md`: "hot-reloads valid edits"; versioning is opt-in through `version`). That fits name-keying. _(This is analysis, not a recorded decision.)_

### 3.3 Building blocks (versions verified on crates.io, 2026-12-14)

- **SQLite:** `rusqlite 0.44.0` or `sqlx 0.9.1`.
- **Time and time zones for `daily("HH:MM")`:** `jiff 1.1.1`.
- **Cron parsing**, if triggers grow beyond every and daily: `croner 5.0.2` or `cron 0.17.0`.
- **Scheduler:** Tokio timers. T3's own engine polls with a 15-second sweep (`WorkflowEngine.ts:88` `SWEEP_EVERY`).

### 3.4 Size

These are rough references, not estimates of hame's cost. T3's engine layer is 9,514 lines of TypeScript, and it rests on about 4.7k lines of Effect `workflow/` plus the cluster message storage. A Rust engine scoped to the features in §1.1 would drop webhooks, issue and PR triggers, linked environments and the forge built-ins the owner does not use (R04 §1.2: `T3.issues.*`, webhook triggers and `T3.invoke` are unused). **No line-count estimate for a Rust version was made here.**

### 3.5 Facts that hold whichever engine is chosen

- **Agent steps should be "open plus await".** T3 does not make an agent turn a long activity (§1.2). With an at-least-once activity model (duroxide, durare), a stead restart in the middle of a turn would otherwise retry the activity and launch the agent again. Keeping Threads alive across stead restarts is a v1 goal (map Notes).
- **The owner's code already puts the clock and I/O inside steps.** That is two spot-checks (§1.2), not a full audit.

---

## 4. How workflow definitions could be written

### 4.1 The T3 API surface that a host would need

From grepping `W/**/*.ts`, this session:

- **T3 functions**, by call count in `_lib/stages`:
  - `step` 67, `stop` 36, `skip` 19, `start` 15;
  - `within`, `runs` 9 each; `title`, `tags`, `ask` 8 each;
  - `subject` 4, `sleep` 2, `cancel` 2;
  - plus `agent.try`, `store.entry`/`entries`, `every`, `daily`, `pullRequests.wait/comment/act`, and the `onEnd` and `resumeAfter` options (R04 §1.2).
- **Effect, Schema, Option and Schedule**, the whole tree:
  - `Effect`: `gen` 66, `fn` 9, `fail` 6, `tryPromise` 5, `try` 1;
  - `Schema`: `String` 159, `Struct` 54, `Array` 41, `Number` 38, `Void` 36, `Boolean` 22, `optional` 17, `Literals` 13, `NullOr` 7, `Union` 1;
  - `Option`: `isNone` 9, `isSome` 4;
  - `Schedule.exponential` 5.
  - There is exactly one `import … from "effect"`.
- **Generators:** 75 `function*` and 358 `yield*`.
- **Node built-ins:** `child_process.execFile`, `fs.readFileSync`/`mkdtempSync`, `os.tmpdir`/`homedir`, `path`, `crypto.createHash("sha256")`, `fetch` and `process.env`. They are confined to `exec.ts`, `config.ts`, `routing.ts`, `arch-review-state.ts` and one dynamic import in `github.ts:1145`.
- **The owner already keeps a typed contract** for all of this in `W/_lib/t3-globals.d.ts` (493 lines). The tests run against a mocked `T3` global (R04 §1.1).

Full `effect@4.2.0` unpacks to 77,977,657 bytes in 4,646 files (npm registry metadata). The owner uses a small subset of it.

### 4.2 Options compared

| Option                                          | Crate (latest stable, 2026-12-14)                                                                       | Licence                                | Engine facts                                                                                                                                                                                                                                                                                                                                                                                  | Determinism and replay                                                                                                                                                                                                        | Sandboxing                                                            | Debuggability                                                                                     | Health                                     |
| ----------------------------------------------- | ------------------------------------------------------------------------------------------------------- | -------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------- | ------------------------------------------ |
| **V8 via `deno_core`**                          | `deno_core 0.414.0`, `v8 158.1.0`, TS via `deno_ast 0.54.0`                                             | MIT                                    | Full modern JS. "TypeScript support … not available at this layer" ([README](https://github.com/denoland/deno/blob/main/libs/core/README.md)). `JsRuntime` is `!Send`. The prebuilt static V8 lib is downloaded at build time (about 42 MB gzipped for x86_64-linux release); a source build is "600,000 lines of C++ … 30 minutes" ([rusty_v8 README](https://github.com/denoland/rusty_v8)) | Not enforced. Replay safety rests on journaled host calls (same as T3 today). Pre-1.0 API that moves often (0.4xx)                                                                                                            | Strong: no I/O unless you register ops                                | V8 inspector (`JsRuntimeInspector`); a DevTools websocket bridge must be built (Deno CLI has one) | Deno company-backed; 3.8M recent downloads |
| **QuickJS-NG via `rquickjs`**                   | `rquickjs 0.15.0`                                                                                       | MIT                                    | "Almost complete ES2020", modules, async generators; Promises map to Rust futures ([README](https://github.com/DelSkayn/rquickjs)). Small C library. Node-style modules exist as `llrt_modules 0.8.1-beta` (child_process, fs, crypto) from AWS LLRT, which itself is "experimental"                                                                                                          | Not enforced; same as above                                                                                                                                                                                                   | Strong: only what you register                                        | No built-in debugger found (UNVERIFIED)                                                           | 1,088★, 5.8M recent downloads; LLRT 8,873★ |
| **Boa**                                         | `boa_engine 0.22.0` (2026-08-28)                                                                        | Unlicense OR MIT                       | Pure Rust. 95.60% Test262 at v0.22 (release notes); README calls it "experimental". MSRV 1.91                                                                                                                                                                                                                                                                                                 | Obelisk runs a Boa fork inside a WASM component to get determinism (§2.4)                                                                                                                                                     | Strong: only what you register                                        | No debugger found (UNVERIFIED)                                                                    | 7,760★                                     |
| **Lua via `mlua`**                              | `mlua 0.12.3`                                                                                           | MIT                                    | Lua 5.1–5.5, LuaJIT, Luau; `async` feature works with any executor ([README](https://github.com/mlua-rs/mlua))                                                                                                                                                                                                                                                                                | Not enforced; coroutines can model `yield`                                                                                                                                                                                    | Luau has a sandbox mode; otherwise you restrict the stdlib            | Lua debug hooks; no turnkey debugger found (UNVERIFIED)                                           | 3,003★, 3.7M recent downloads              |
| **Rhai**                                        | `rhai 1.27.0`                                                                                           | MIT OR Apache-2.0                      | No classes, structs, first-class functions or closures ([non-design](https://rhai.rs/book/about/non-design.html)); max-operations limits. No async found in the docs (UNVERIFIED)                                                                                                                                                                                                             | Deterministic if you register no clock or random sources                                                                                                                                                                      | "Sand-boxed" by design ([README](https://github.com/rhaiscript/rhai)) | Has a debugging interface ([book](https://rhai.rs/book/engine/debugging/index.html))              | 5.7M recent downloads                      |
| **Starlark**                                    | `starlark 0.14.3`                                                                                       | Apache-2.0                             | "Deterministic language"; used by Buck2; LSP and DAP support ([README](https://github.com/facebook/starlark-rust)). The spec says "Execution is finite. The language does not allow recursion or unbounded loops" ([spec](https://github.com/bazelbuild/starlark/blob/master/spec.md) line 42)                                                                                                | Deterministic by design                                                                                                                                                                                                       | Hermetic                                                              | **DAP and LSP**                                                                                   | Meta-maintained; 3.4M recent downloads     |
| **WASM components**                             | `wasmtime 51.0.1` (52.0.0-rc.1); `extism 1.42.0`                                                        | Apache-2.0 WITH LLVM-exception / BSD-3 | Authors compile to components. JS goes through ComponentizeJS (SpiderMonkey), whose README says "This is an experimental project" (`@bytecodealliance/componentize-js 0.25.0`)                                                                                                                                                                                                                | Strongest: `Config::consume_fuel`, `epoch_interruption`, `cranelift_nan_canonicalization` and `relaxed_simd_deterministic` ([docs.rs](https://docs.rs/wasmtime/51.0.1/wasmtime/struct.Config.html)). Obelisk proves the model | Strongest (capabilities via WASI)                                     | Obelisk built its own time-travel UI; little else is off the shelf                                | wasmtime is Bytecode Alliance; MSRV 1.97   |
| **Declarative YAML/TOML**                       | `toml 1.2.3`; `serde_yaml 0.9.34+deprecated` (the crate is deprecated); `serde_norway 0.9.42` as a fork | MIT/Apache                             | GitHub Actions and Argo style: steps, `if`, matrix, `withItems`, suspend                                                                                                                                                                                                                                                                                                                      | Trivially deterministic (data)                                                                                                                                                                                                | Strongest                                                             | Easy to show as a graph; logic hides in expressions and shell steps                               | —                                          |
| **Native Rust** (workflows compiled into stead) | duroxide/durare macros, or our own                                                                      | —                                      | Type-checked; no runtime                                                                                                                                                                                                                                                                                                                                                                      | Engine-checked (duroxide, durare)                                                                                                                                                                                             | None needed                                                           | Normal Rust tooling                                                                               | —                                          |

Licences and MSRVs come from crates.io version metadata (`rust_version`). Stars and recent downloads were fetched on 2026-12-14.

### 4.3 Fidelity of hosting T3's TypeScript `T3.*` API

- **What has to be hosted.** The API the owner calls is about 25 `T3.*` functions plus the Effect subset in §4.1. Generators (`function*`/`yield*`) are ES2015 and run on V8, QuickJS-NG and Boa.
- **Two ways to provide `Effect`:**
  1. Bundle real `effect@4.x` into the engine. That gives the highest fidelity. It runs on V8 as-is. Whether it loads on QuickJS-NG or Boa is **UNVERIFIED**; a spike would settle it.
  2. Ship a small shim that implements only `Effect.gen/fn/fail/try/tryPromise`, the ten `Schema` constructors used, `Option.isNone/isSome` and `Schedule.exponential`. Schemas would then turn into JSON-Schema-style validators on the Rust side. _(Analysis.)_
- **TypeScript.** It has to be stripped or transpiled before QuickJS or Boa can run it: `oxc_transformer 0.163.0` or `swc_core 87.0.0`. For V8, `deno_ast 0.54.0` (swc-based) does it.
- **Node built-ins.** These are the only non-T3, non-Effect host APIs (§4.1). There are two ways to handle them: provide a compatible subset (LLRT's modules show it can be done on rquickjs), or move the 4–5 call sites behind a new host API such as `T3.exec`, `T3.readFile` or `T3.http`.
- **The test harness** (`node --test` with a mocked `T3`) keeps working without changes as long as the scripts stay plain TS that runs in Node too.

### 4.4 Rough cost to port the owner's workflows

These are estimates from line counts and the API census above. They are not measured.

| Definition option                                                     | What changes in the owner's 7.2k lines of code (excluding `.d.ts`)                                                                                                                                                                            | Rough size                                                                 |
| --------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------- |
| TS on V8/QuickJS/Boa with a T3-compatible `T3`, `Effect` and `Schema` | Nothing, or only the 4–5 Node-API files (§4.1) if built-ins are not emulated                                                                                                                                                                  | Small for the owner; most of the work is in stead (host API, shim, loader) |
| TS with a _new_ hame API (not T3-shaped)                              | Mechanical edits to every `T3.*` call site (about 200 calls), schemas and tests                                                                                                                                                               | Medium                                                                     |
| Lua, Rhai or Starlark                                                 | Full rewrite of the logic, including `github.ts` (1,166 lines) and `routing.ts` (805), plus the tests. Starlark's ban on unbounded loops and recursion affects the dispatcher and pr-lifecycle loops (they would need bounded `for range(N)`) | Large                                                                      |
| WASM components                                                       | Rewrite in Rust (or JS through experimental ComponentizeJS), plus a component build step in dotfiles. WASI replaces the Node APIs                                                                                                             | Large; also a toolchain cost                                               |
| YAML/TOML                                                             | The branching logic (merge gates, budgets, quota routing, ticket graph creation) does not fit a step list. It would move into shell or agent steps, losing the typed `returns` schemas                                                        | Large, and it changes what the workflows are                               |
| Native Rust in stead                                                  | Rewrite in Rust, and a stead rebuild for every workflow edit. T3 hot-reload from dotfiles (R04 §1.1) would be lost unless workflows became a separately built plugin                                                                          | Large                                                                      |

---

## 5. Trade-offs in one place (no decision)

- **Library engine vs. our own.**
  - duroxide and durare cover the most of §1.1 out of the box: steps, retries, timers, asks with timeouts, cancel and list. durare also has cron with time zones and prefix listing.
  - Neither has a **global KV store** or **named pools that span several steps**, and duroxide drops early signals unless you use queues. stead would have to build those around either one.
  - Both replay by position, while T3's scripts were written for name-keyed replay and hot reload (§3.2).
  - Both are young: duroxide is a 0.2 "preview", and durare is 0.5 with one maintainer. Both tie stead to sqlx 0.8's SQLite version (§2.5).
- **Our own on SQLite.**
  - T3's MIT design and table schema form a worked spec, and the requirement list is closed (§1.1).
  - Cost: we own correctness of replay, timers, signal buffering and pools.
- **Out-of-process engines.** Restate, Temporal and Obelisk would each be a second daemon. Temporal's server is in Go, Restate is BSL and Obelisk is AGPL.
- **Definition language.**
  - **TS on an embedded JS engine** is the only option where the owner's 7.6k lines and tests survive more or less as they are.
  - V8 (deno_core) gives the most compatibility, at the cost of binary size and build weight. QuickJS-NG (rquickjs) is small, with production-adjacent prior art in LLRT. Boa is pure Rust, with Obelisk as prior art, but its conformance is 95.6%.
  - **Starlark and WASM** give enforced determinism and real sandboxing. **Starlark** also has DAP and LSP. Both mean a rewrite.
  - **Lua and Rhai** are cheap to embed but are a rewrite with weaker typing.
  - **YAML** suits trivial pipelines, not the owner's logic.
- **Sandboxing is not part of T3 parity.** T3 runs workflow scripts with full Node access (`WorkflowRuntime.ts:181-189`), and the owner's scripts depend on `child_process`, `fs` and `fetch`.

## 6. Unverified items and suggested spikes

1. Whether `effect@4.x` loads and runs under QuickJS-NG (rquickjs 0.15) and Boa 0.22. Not tested.
2. Debugger support in rquickjs, Boa and mlua. None was found in their READMEs. Not exhaustively searched.
3. Whether Rhai has async support. None was found in its docs.
4. The newer crates in the §2.1 small-entries table were checked only at the level of their descriptions.
5. Whether duroxide's SQLite provider can share a database file or connection pool with stead's own tables. Not checked.
6. Binary-size impact of V8 against QuickJS-NG against Boa on stead. Not measured. Only the 42 MB gzipped prebuilt V8 archive size was observed.
