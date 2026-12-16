## stead fact-finding report: process model, home lab, harness pipe behaviour, SQLite durability

**Sources.** Unless marked otherwise, paths are in `/tmp/t3code-research/repo` at tag `v0.1.16`. `HL` means soodoh/home-lab, cloned at `/tmp/stead-research/home-lab` (HEAD `2fade142`, 2026-12-15). `DF` means soodoh/dotfiles, cloned at `/tmp/stead-research/dotfiles` (HEAD `758a6196`). "Test" means a command I ran, with the scripts in `/tmp/stead-research/scripts/`. "Live" means I inspected this machine, `t3-host`, which is the home-lab t3code container (`04-user-t3-usage.md` §0).

### Headline findings

- **Neither T3 nor the home-lab setup keeps terminals or agents alive across a restart.** T3 deliberately kills leftover agents at startup and has no reattach path. In the container, any restart kills everything anyway.
- **A deferred home-lab restart is never retried.** The sync script exits early on later runs (my reading of the script, not observed in logs).
- **Claude survives a lost parent; pi does not.** Claude Code finishes its turn when stdin closes or its stdout reader disappears. pi aborts the turn on stdin EOF, exits on EPIPE, and stalls when nobody reads its stdout.

---

### 1. T3's process model

**How the server starts**
- `t3 serve` starts a headless server (`--lan`, `--tailscale-serve`, `--host`, `--port`, `--base-dir`). `t3` / `t3 start` starts a foreground server and opens the browser (`docs/user/cli.md:11-12`).
- The desktop app spawns its own bundled backend (`apps/desktop/src/backend/DesktopBackendManager.ts:472,530`).
- SSH-managed hosts download the runtime to `~/.t3/runtime` and start or reuse a server there (`01-t3-server-core.md` §13).
- Live, in the container: `docker-init` (PID 1) runs `node …/t3.mjs serve` (PID 7), which runs `~/.t3/runtime/versions/0.1.16/t3 serve` (PID 8687), which runs `t3 __process-launcher` (PID 8700). The launcher is the parent of `claude` (`/proc/*/cmdline`).
- On Linux, every spawn goes through that small long-lived helper, because libuv would otherwise fork the whole server (`apps/server/src/process/ProcessLauncher.ts` header comment; `bin.ts:78-81`).

**Service install** (`t3 service install|status|restart|uninstall|protect`, `docs/user/background-service.md:9-18`)

*Linux: systemd user unit*
- Path: `$XDG_CONFIG_HOME/systemd/user/t3code.service`, falling back to `~/.config/systemd/user` (`apps/server/src/cloud/bootService.ts:306-311`).
- Contents (`bootService.ts:109-145`):
  - `[Unit] StartLimitIntervalSec=300`, `StartLimitBurst=5`
  - `[Service] Type=simple`, `WorkingDirectory=%h`, `Environment=T3CODE_HOME=…`
  - `KillMode=mixed`, `OOMPolicy=continue`, `Restart=always`, `RestartSec=5`
  - `CPUWeight=1000`, `IOWeight=1000`, `MemoryLow=1536M`, `OOMScoreAdjust=100`
  - `StandardOutput/StandardError=append:<log>`
  - `[Install] WantedBy=default.target`
- Needs lingering enabled (`background-service.md:41`).

*macOS: launchd agent*
- Path: `~/Library/LaunchAgents/com.t3tools.t3code.service.plist`.
- Keys: `RunAtLoad`, `KeepAlive`, `ThrottleInterval 5`, `ExitTimeOut 90`, `ProcessType Interactive`, plus PATH and `T3CODE_HOME` environment (`bootService.ts:157-205`).
- A comment there says `AbandonProcessGroup=false reaps agents only on launcher exit, preserving them across child updates` (`:160`).

*Windows:* Task Scheduler.

The environment file is `~/.t3/service.env` (`background-service.md:29`).

**Self-update** (`docs/internals/07_server-updates.md:3-28`)
- A stable launcher (`serviceLauncher.ts`) is the only writer of service state. Server children request updates over inherited IPC.
- Steps:
  1. Record the pending update durably (atomic rename + fsync).
  2. After the old child exits, snapshot SQLite (main + WAL + SHM) once.
  3. Start the new runtime as a trial, which must report `prepared`.
  4. The launcher commits; a failed trial restores the snapshot.
- Runtimes are immutable and versioned (`~/.t3/runtime/versions/<v>`). The child gets a 5 s grace after SIGTERM, then SIGKILL (`serviceLauncher.ts:878-882`, `TERMINATE_GRACE_MS = 5_000`).
- The update source is the npm registry (`01-t3-server-core.md` §14).

**What happens to children on restart or crash. Answer: they are killed, never reattached.**
- *Claude:* spawned `detached: true` (setsid) behind a shell watchdog, `{ trap '' TERM; read -r _ <&3; kill -TERM 0; sleep 5; kill -KILL 0; } &` (`orchestration-v2/Adapters/ClaudeAdapterV2.ts:453-460,492`).
  - Fd 3 is a socket that only the server holds. When the server dies, EOF on it makes the watchdog kill the whole process group.
  - The comment at `:463-467` says: "The CLI keeps working after its pipes close, so a watcher stops the group on EOF … including when the server crashes."
  - Live: the watchdog `sh` (PID 274052) and the claude child are both visible. Claude's stdio fds 0/1/2 are **Unix sockets**, not pipes (`ls -l /proc/274051/fd`).
- *Provider PID registry (Linux):* every provider PID is recorded as `{pid, startTime=boot_id:starttime, pgid}` in `<stateDir>/provider-processes/<uuid>.json` before the child may run. On startup, each record from a dead owner gets **SIGKILL** for every surviving matching process (`process/providerProcesses.ts:57-127`). Live: `~/.t3/userdata/provider-processes/` holds 2 records, one listing the running claude.
- *systemd scopes:* when a user systemd manager exists, agents run in `systemd-run --scope` units in a per-server slice. At startup the server runs `systemctl --user stop <slice>` ("Stopping agents left by a previous server"). The stated reason is "so two copies of one session never work in the same worktree" (`process/agentScope.ts:169-199,213`).
  - Agent scopes are off when `XDG_RUNTIME_DIR` is unset (`:202-205`). Live: it is unset in the container, so the home lab relies only on the PID registry.
- *Terminals:* on graceful shutdown, the manager's finalizer runs SIGHUP, then SIGTERM, then SIGKILL after 1 s on every PTY (`terminal/Manager.ts:2729-2800,3868-3885`; `DEFAULT_PROCESS_KILL_GRACE_MS = 1_000` at `:135`).
  - Shells go into a shared `app-t3code-agents.slice` (`survivesRestart: true`, `Manager.ts:3405`; `packages/shared/src/AgentScope.ts:11`). That only exempts them from the slice stop; the server still owns the PTY master fd.
  - `07-multiplexer-and-terminals.md` (T3 row) concludes: "No. Shells die. History is persisted…". On restart, `resume` re-attaches to history and close markers let unknown IDs recover (`Manager.ts:2407`).

**State storage**
- Base directory is `~/.t3`, or `T3CODE_HOME` / `--base-dir` (`apps/server/src/os-jank.ts:305`; `cli/app.ts:214`).
- Under `userdata/`: `statev2.sqlite`, `settings.json`, `keybindings.json`, `server-runtime.json`, `secrets/`, `attachments/`, `logs/{server.trace.ndjson,provider/events.log,terminals/}`. Alongside: `<base>/worktrees`, `<base>/workflows`, `<base>/caches` (`config.ts:147-183`). The folder is marked No-COW before the DB is created (`config.ts:187-194`).
- SQLite runs through `node:sqlite` with these PRAGMAs (`persistence/Sqlite.ts:72-89`):
  - `busy_timeout=5000`, `foreign_keys=ON`, `auto_vacuum=INCREMENTAL` (new DBs only)
  - `journal_mode=WAL`, `synchronous=NORMAL`
  - `checkpoint_fullfsync=ON`, `temp_store=MEMORY`, `journal_size_limit=128 MiB`
  - The code comment reads: "App crashes lose nothing; OS crashes or power loss can roll back post-checkpoint commits without corruption."
- Migrations go through the Effect `effect_sql_migrations` table (`persistence/Migrations.ts:326-430`). There are 135 numbered migrations plus 11 V2 foundation files, all forward-only (`01-t3-server-core.md` §11).
- Migrating an owned DB takes an ownership lock (`Sqlite.ts:55-66`).

**Crash recovery at startup**
- The startup phase `orchestration-v2.recovery` runs `providerRuntimeRecovery.recover` (`serverRuntimeStartup.ts:554`).
- It retires outbox effects tied to the lost process, cancels active turns, runs, attempts and nodes, and closes pending approvals and questions as cancelled. It writes a `system_notice` turn item titled "Server restarted" or "Server shut down" (`ProviderRuntimeRecoveryService.ts:700-760,805-838`).
- Comment at `:910`: "No provider process survives the server". Accepted-but-unstarted prompts are re-sent, capped at `MAX_RESENDS = 3` (`:62,488-494`).
- **Continuation:** `continueThreadsAfterServerUpdate` defaults to `true` (`packages/contracts/src/settings.ts:1479`). It writes a durable `provider-runtime.continue` outbox effect (`ProviderRuntimeRecoveryService.ts:1010-1052`).
  - The effect dispatches a new message: "Continue where you left off. Your last turn was cut short…" (`RestartContinuation.ts:39-40,325-345`).
  - It requires a strong native thread ref (`:200-216`). Claude declares `supportsNativeResume: true` and resumes with `--resume <sessionId>` in a **new** process (`ClaudeAdapterV2.ts:815,928,448`).
  - It stops after 3 consecutive crash recoveries, and skips threads waiting on approval, questions or secrets, and archived, snoozed or settled threads (`docs/user/updating.md:20-26`; `07_server-updates.md:37-44`).
- **Workflows** are Effect cluster workflows that replay from the top with journaled steps, and survive restarts (`02-t3-server-extended.md` §1.1).

### 2. The owner's home lab

The deployment lives in **soodoh/home-lab**, not dotfiles. DF only pins `"npm:t3" = "0.1.16"` (`DF mise.toml:100`) and merges `settings.json` and workflows via mise (`DF mise.personal.toml:45-48`).

**Compose service** (`HL services/t3code.yml`)

| Aspect | Value | Lines |
|---|---|---|
| Image | `ghcr.io/soodoh/dotfiles-linux@sha256:1d50…` | 13 |
| Identity | `container_name: t3code`, `hostname: t3-host` | 14-15 |
| Restart / init | `restart: unless-stopped`, `init: true`, **`stop_grace_period: 60s`** | 16-18 |
| User | `1000:1000` | 20 |
| Hardening | `no-new-privileges`, `cap_drop: ALL`, `mem_limit 32g`, `shm 2g`, `pids_limit 4096`, `core=0`, `nofile 65536` | 21-32 |
| Environment | `MISE_ENV: personal` (04's `personal,personal-linux` is stale; changed in commit `6ed33249`), `T3CODE_HOST/PORT`, `T3CODE_TELEMETRY_ENABLED=false`, `DOCKER_HOST=tcp://t3code-dind-internal:2376` with TLS | 36-52 |
| Volumes | bind `/srv/home-lab-state/t3code-data` → `/home/dev` (all state); DinD client certs read-only; `entrypoint.sh` and `sync-dotfiles.sh` read-only | 59-78 |
| Healthcheck | python TCP connect to `127.0.0.1:3773` every 30 s | 79-90 |
| DinD sidecar | `docker:29.10.2-dind-rootless`, `privileged: true`, 24g, internal net `t3code-dind-net` | 100-138 |

The entrypoint exports the secrets, runs `sync-dotfiles.sh`, seeds the cliproxy usage source, then runs `exec mise … exec -- t3 serve --host … --port …` (`HL services/data/t3code/entrypoint.sh:11-70`).

**Daily sync / restart policy** (`HL ansible/roles/t3code_dotfiles_sync/`)
- A host systemd timer `home-lab-t3code-dotfiles-sync.timer` fires at `OnCalendar=*-*-* 06:30:00`, `RandomizedDelaySec=5m`, `Persistent=true`. It runs a oneshot service under a host flock (`defaults/main.yml:2-8`; `tasks/main.yml:21-66`).
- The script `files/t3code-dotfiles-sync.sh`:
  - Exits if the local dotfiles HEAD equals remote `main` (`:21-24`).
  - Otherwise runs `sync-dotfiles.sh` in place through `docker exec` (`:29`).
  - Picks a restart reason only if `mise which t3` changed or `dotfiles/personal/t3/workflows/` changed (`:26-45`).
  - **The idle check is process names only, not the T3 API.** It is `docker exec t3code pgrep -f '(^|/)(claude|pi|agy|nvim)([[:space:]]|$)'`; any match means "deferring restart" and `exit 0` (`:53-56`). Otherwise it runs `docker restart t3code` (`:59`).
- **A deferred restart is never retried (my reading of the code, not observed).** The deferred run already pulled the dotfiles and installed the new `t3`. On the next day, `local_head == remote_head`, so the script exits at `:21-23`. When a later commit does arrive, `t3_before == t3_after` and the workflows diff covers only the new delta. The running server can therefore stay on the old version until some other restart happens.
- Live: the pgrep matches right now — this session's `claude` and T3's watchdog `sh` (whose argv contains `/claude`). Any active Claude thread defers the restart.
- I could not measure how often restarts are deferred; the docker-host journal is not reachable from the container.
- **What a container restart does:** docker sends SIGTERM to PID 1 (docker-init, because of `init: true`), waits the stop timeout (60 s here), then SIGKILL ([docker restart docs](https://docs.docker.com/reference/cli/docker/container/restart/)). When a PID namespace's init exits, "the kernel terminates all of the processes in the namespace via a SIGKILL signal" ([pid_namespaces(7)](https://man7.org/linux/man-pages/man7/pid_namespaces.7.html)). So no child can outlive a container restart.

### 3. Harness behaviour when the parent dies or the pipe breaks

Tested with `claude` 2.1.347 (`--model haiku --strict-mcp-config`) and `pi` 1.10.0 (`--mode rpc`, model `cliproxyapi/claude-haiku-4-5-20251001`). `agy` is installed but was not tested. `codex` is not installed.

| Scenario | Claude Code `-p --input-format/--output-format stream-json` | pi `--mode rpc` |
|---|---|---|
| stdin EOF at idle | Exits 0 at once with no output (`claude_eof`: `</dev/null`); exited 0 about 250 ms after EOF between turns | Exits 0 (`pi_tests.py idle_eof`) |
| stdin EOF mid-turn | **Finishes the turn**, emits `result success`, then exits 0 (`claude_eof.py midturn`: EOF at 0.15 s, result at 3.03 s, exit at 3.24 s) | **Aborts the turn** and exits 0 within about 40 ms, with no `agent_end` (`pi_mid.py`). Source: shutdown calls `runtimeHost.dispose()`, which calls `session.abort()` (`dist/modes/rpc/rpc-mode.js:587-602,658-661`; `dist/core/agent-session-runtime.js:329-330`). `docs/rpc.md:93` says stdin close means orderly shutdown |
| stdout reader gone (EPIPE) | **Not killed.** It completed the turn (the transcript has the assistant text), stayed idle for 30 s, then exited 0 on stdin EOF (`claude_epipe.py`). Matches T3's comment at `ClaudeAdapterV2.ts:464` | Alive until its next stdout write, then **exits 1** with `EPIPE` (`pi_epipe2.py`). Source: any write error other than ENOBUFS/EAGAIN calls `process.exit(1)` (`dist/core/output-guard.js:28-33,67-74`) |
| stdout held open but unread | Turn **completes**. With the pipe shrunk to 4 KiB and 8 KiB of output, the turn finished in the transcript within 20 s; the buffered output arrived when drained (`claude_fullpipe.py`) | Turn **stalls**. Even with the default 64 KiB pipe, a roughly 42 KB system-message event is emitted twice and fills the pipe. After 25 s the session had only system and user messages; the assistant message was saved as `aborted` at shutdown (`pi_fullpipe64.py`). The RPC loop awaits `waitForRawStdoutBackpressure` (`rpc-mode.js` `handleInputLine`) |
| SIGHUP | Exits 129 (`sig_idle.py`) | Exits 129. Handled as orderly shutdown; a second signal forces exit (`rpc-mode.js:287-301`; `docs/rpc.md:95`) |
| Who sends SIGHUP? | Nobody, unless the process has a controlling terminal. T3's claude is a setsid session leader with socket stdio (live `ps`, `/proc` fds) | Same |

- Per POSIX `_exit`, SIGHUP goes to the foreground process group only if the exiting process is a *controlling process*. It also goes, with SIGCONT, to a newly orphaned process group *only if a member is stopped*. Children are re-parented to a system process ([POSIX _exit](https://pubs.opengroup.org/onlinepubs/9799919799/functions/_exit.html)).
- **PTY master close.** POSIX: "If fildes refers to the manager side of a pseudo-terminal, and this is the last close, a SIGHUP signal shall be sent to the controlling process" ([POSIX close](https://pubs.opengroup.org/onlinepubs/9799919799/functions/close.html)).
  - Linux `TIOCNOTTY`: if the process was session leader, SIGHUP and SIGCONT go to the foreground process group ([TIOCSCTTY(2const)](https://man7.org/linux/man-pages/man2/TIOCSCTTY.2const.html)).
  - Test (`pty_hup.py`, kernel 6.12): closing the master sent SIGHUP to the session-leader `sh` and to a child in the same (foreground) process group. A child that had moved to **its own process group got no SIGHUP and kept running**.

### 4. SQLite durability and state paths

- **NORMAL vs FULL.** "WAL mode is always consistent with synchronous=NORMAL, but WAL mode does lose durability. A transaction committed in WAL mode with synchronous=NORMAL might roll back following a power loss or system crash. Transactions are durable across application crashes regardless of the synchronous setting or journal mode." FULL in WAL mode is ACID ([sqlite.org/pragma.html#pragma_synchronous](https://www.sqlite.org/pragma.html#pragma_synchronous)).
- **Where NORMAL syncs.** With NORMAL, "the checkpoint is the only operation to issue an I/O barrier or sync operation". FULL syncs the WAL on every commit ([sqlite.org/wal.html](https://www.sqlite.org/wal.html) §2.3).
- **WAL limits.** WAL requires every process to be on the same host and does not work over network filesystems ([wal.html](https://www.sqlite.org/wal.html) §1).
- **XDG paths** (spec 0.8):
  - `XDG_DATA_HOME` defaults to `~/.local/share`, for "user-specific data files".
  - `XDG_STATE_HOME` defaults to `~/.local/state`, for state that "should persist between (application) restarts", e.g. "actions history (logs, history…)" and "current state of the application that can be reused on a restart".
  - `XDG_RUNTIME_DIR` must be mode 0700, bound to the login, "MUST not survive reboot", may be cleaned up, and is not for large files ([basedir spec](https://specifications.freedesktop.org/basedir/latest/)).
- **macOS.** `~/Library/Application Support/<bundle-id>` "Contains all app-specific data and support files". `~/Library/Caches` holds regenerable data ([Apple File System Programming Guide](https://developer.apple.com/library/archive/documentation/FileManagement/Conceptual/FileSystemProgrammingGuide/MacOSXDirectories/MacOSXDirectories.html)).
- I did not check the rusqlite-specific API through Context7; the PRAGMAs above are plain SQLite.

### Unverified

- How often the home-lab restart is actually deferred: the host journal was not reachable. The "never retried" conclusion comes from reading the script, not from logs.
- What happens to T3's `__process-launcher` helper and its children (`@effect/platform-node-shared/NodeChildProcessProxy`) when the server dies. Whether pi and ACP children get a watchdog like Claude's: none was found in `provider-pi` / `provider-acp` by grep, so they may rely on the registry plus stdin EOF.
- Whether macOS T3 reaps provider children: `ProviderProcesses` is Linux-only (`providerProcesses.ts:47`), and the launchd comment says agents are preserved across child updates.
- Claude's in-process output buffer: whether it is bounded, and its behaviour with more than 64 KiB of unread output. I tested only 8 KiB in a 4 KiB pipe. T3 uses sockets, whose buffer sizes differ from pipes.
- pi's 42 KB system-message event size depends on the owner's pi extensions and config.
- `agy`/ACP EOF and EPIPE behaviour was not tested.
- In the PTY test, the same-group child's SIGHUP could have come from the kernel hangup or from the leader exiting; the test cannot tell which.

### Side effects of testing

- I made 6 trivial model calls (Claude haiku "pong" / count to 300; pi haiku).
- Claude test transcripts are in `~/.claude/projects/-tmp-stead-research-ct{2,3,4}/`.
- pi sessions are in `/tmp/stead-research/pisess*`, with scripts in `/tmp/stead-research/scripts/`.
- One `rm` of a test folder was blocked by the safety check, so `pisess/` still holds one leftover test session file; it is safe to delete.
- No test processes are left running, and the hame working tree is untouched.