# Remote auto-start over SSH and client/daemon version-mismatch handling (verified)

Every tool here starts a detached server on the remote and reuses it across SSH sessions. They differ on what happens when the running server's version is not the client's:

- **Zed:** a fresh connect always replaces the server for that workspace, whatever its version. A reconnect never replaces it.
- **VS Code:** runs one server per commit and rejects a client with a different commit.
- **herdr:** keeps the server if its protocol generation and capabilities match. Otherwise it either hands off live (only when the user opts in) or stops the server after interactive confirmation.
- **T3 Code:** replaces a managed server only when the runner script changed and the server is older than the client.
- **tmux and zmx:** refuse.
- **zellij:** keeps a separate socket directory per contract version.

Zed and herdr connect through an `ssh host <bin> proxy` stdio bridge that starts the server if needed. T3 forwards a port with `ssh -L` and runs a separate launch script.

**Sources** (all re-opened for this check):
- Zed `v1.32.0` (5304912), `/tmp/stead-research/zed`
- VS Code `main@5c6958a`, `/tmp/stead-research/vscode`
- herdr `v0.9.5` (2ecf19a), tmux `3.8a`, zellij `v0.46.1`, zmx `v1.0.2`, all under `/tmp/stead-research/`
- T3 Code `v0.1.16`, `/tmp/t3code-research/repo`
- VS Code docs fetched 2026-12-15

Nothing was run live: there is no sshd on this machine.

## 1. Zed remote development

**Installing the binary**
- The binary is `zed-remote-server-{channel}-{version}` in `~/.zed_server/` (`crates/remote/src/transport/ssh.rs:1025-1040`; `crates/paths/src/paths.rs:69-73`).
- If `<bin> version` succeeds on the remote, Zed reuses that binary (`ssh.rs:1042-1051, 1078-1080`).
- Otherwise the remote downloads it with curl, or wget if curl is missing (`ssh.rs:1151-1245`).
- If that fails, or the `upload_binary_over_ssh` setting is on, Zed downloads locally and uploads (`ssh.rs:1105-1145`). The upload uses SFTP or SCP (`ssh.rs:580-584`).
- Nightly asks for the latest build. Other channels ask for their exact version (`ssh.rs:1081-1091`).

**The proxy**
- The client runs `ssh -T … env [RUST_LOG=…] <bin> proxy --identifier <id> [--reconnect]` with `kill_on_drop(true)` (`ssh.rs:631-690`; `-T` at `ssh.rs:2211`).
- `execute_proxy` (`crates/remote_server/src/server.rs:969-1114`) reads `server_state/<id>/server.pid` (`server.rs:890-920`).
- With `--reconnect` and no live server, it exits with code 90 (`crates/remote/src/proxy.rs:4-24`; `server.rs:1008-1016`).
- Without `--reconnect`, it kills any running server for that identifier, removes the pid file and sockets, and spawns a new server (`server.rs:1018-1036, 1117-1140`).
- The new server is `current_exe() run --log-file … --pid-file … --stdin-socket … --stdout-socket … --stderr-socket …` with null stdio. The proxy polls every 20 ms, for up to 10 s, until all three sockets exist (`server.rs:1164-1262`).
- The proxy then pumps its own stdio to and from the three sockets (`server.rs:1040-1101`).
- `main.rs:46-56` passes the proxy's exit code through on purpose, so the client can decide whether to spawn a new server.

**Detaching**
- On Windows the server is spawned with `DETACHED_PROCESS | CREATE_BREAKAWAY_FROM_JOB`. The comment says this is "so closing the SSH session doesn't kill the daemon" (`server.rs:1211-1235`).
- On Unix it is a plain `Command::spawn` (`server.rs:1238-1262`; `crates/util/src/command.rs:16-18`). A grep of `crates/remote_server/src` finds no `setsid`, `setpgid`, or SIGHUP handling.

**Lifetime and reconnect**
- The server handles one connection at a time. Each time it goes back to accepting, it exits if no proxy connects within `IDLE_TIMEOUT` = 10 min (`server.rs:538-580, 588-660`).
- Heartbeats run every 5 s with a 5 s timeout. After `MAX_MISSED_HEARTBEATS` = 5, the client reconnects with `--reconnect`, at most `MAX_RECONNECT_ATTEMPTS` = 3 times (`crates/remote/src/remote_client.rs:162-171, 608-720`).
- Exit code 90 sets the client to `ServerNotRunning`. Any other exit code triggers another reconnect (`remote_client.rs:934-958`).
- Sent envelopes are buffered until acked. On reconnect, `FlushBufferedMessages` replays the unacked ones (`remote_client.rs:1718-1740, 1906-1908, 2025-2036`).
- The identifier is per workspace or setup, with a channel prefix outside stable (`remote_client.rs:355-386`).

**Version policy**
- The only version gate is the exact versioned binary filename.
- The handshake is an empty `RemoteStarted` message (`remote_client.rs:1672-1677`). A grep of `crates/remote`, `crates/remote_server`, and `crates/proto` finds no field or check for the server version.
- After a client upgrade, the next fresh connect runs the new binary's `proxy`, which kills the old server for that identifier. It would do the same with a same-version server.

## 2. VS Code Remote-SSH, `serve-web`, `tunnel`

**Commit pinning**
- If both commits are defined and differ, the server calls `rejectWebSocketConnection('Client refused: version mismatch')` (`src/vs/server/node/remoteExtensionHostAgentServer.ts:351-357`).
- The CLI installs each server under `<quality>-<commit>[-web]`, with `pid.txt` and `log.txt` inside (`cli/src/tunnels/paths.rs:89-116, 157-159`).
- `prune_stopped_servers` deletes the servers that are not running (`paths.rs:118-127`).

**Reconnection**
- `ReconnectionGraceTime` is 3 h and `ReconnectionShortGraceTime` is 5 min (`src/vs/base/parts/ipc/common/ipc.net.ts:304, 308`).
- `--reconnection-grace-time` overrides it: "Defaults to 10800 (3 hours)" (`serverEnvironmentService.ts:112`).

**Idle shutdown**
- `--enable-remote-auto-shutdown` (`serverServices.ts:248`) starts a `SHUTDOWN_TIMEOUT` = 5 min timer once the last consumer goes inactive. The consumers are extension hosts and the AgentHost (`remoteExtensionHostAgentServer.ts:494`; `serverAgentHostManager.ts:443`).
- `--remote-auto-shutdown-without-delay` skips that 5-minute delay for every shutdown after the first (`serverServices.ts:249`; `serverLifetimeService.ts:20, 133-143`).
- The default is "When `false` (default), the server never auto-shuts down" (`serverLifetimeService.ts:13-19, 116-120`).
- `code command-shell` has a hidden `--parent-process-id`: the server stops when that process exits (`cli/src/commands/args.rs:572-574`).

**`serve-web`**
- It routes requests by the `/<quality>-<commit>/` URL prefix and downloads and caches that commit (`cli/src/commands/serve_web.rs:348-372, 835-845`).
- `--commit-id` pins the commit (`args.rs:232-234`; `serve_web.rs:760-770`).
- A per-commit server with no connections is killed after `SERVER_IDLE_TIMEOUT_SECS` = 1 h (`serve_web.rs:52-57, 965-1001`).

**`tunnel`**
- `ServeParams.commit_id` is optional (`cli/src/tunnels/protocol.rs:65-67`). `ServerParamsRaw::resolve` uses the given commit, or fetches the latest if none was given (`cli/src/tunnels/code_server.rs:212-247`).
- A comment says "the client may request an older server commit" (`control_server.rs:819`).

**Docs**
- https://code.visualstudio.com/docs/remote/faq says the server "is started and stopped by VS Code and is not wired into any user or global login or startup scripts." It also says the server "is installed and updated automatically by VS Code when it connects."
- https://code.visualstudio.com/docs/remote/troubleshooting documents "Remote-SSH: Kill VS Code Server on Host" and `~/.vscode-server`.
- Neither page says how long the server lives after a disconnect.

## 3a. herdr `--remote`

**Bridge**
- The client runs `ssh … exec <herdr> remote-client-bridge [--idle-timeout-v1]` (`src/remote/attach.rs:397-415`).
- The SSH options are `ServerAliveInterval=15` and `ServerAliveCountMax=4`. `ControlMaster=auto` and `ControlPersist=600` are added only when herdr manages the SSH options and has a scoped control path (`attach.rs:1226-1251`).
- On the remote, `ensure_remote_server_running` handles three cases (`src/remote/host.rs:40-63`):
  - A server is listening and reports the same `endpoint_protocol_generation`, currently 1 (`src/protocol/endpoint.rs:15`). The bridge attaches.
  - A server is listening with a different generation. The bridge fails with "needs one final update … rerun `herdr --remote` from an interactive terminal".
  - Nothing is listening. The bridge calls `spawn_server_daemon` with null stdio and `setsid` in `pre_exec` (`src/server/autodetect.rs:204-233`; `src/platform/mod.rs:293-306`), then waits 5 s for the socket.
- After that the bridge pumps stdio (`host.rs:22-37`).
- With `--idle-timeout-v1`, the bridge exits after 60 s without input. Its clock counts time spent suspended (`src/platform/remote_bridge.rs:8-20`).

**Install and upgrade**
- herdr installs to `~/.local/bin/herdr` (`attach.rs:474-485`).
- An existing remote binary is used as-is if it reports the same generation and the required capabilities. Its exact version does not have to match (`attach.rs:1331-1350, 2193-2213`). Otherwise herdr asks for approval and installs (`attach.rs:1354-1378`).
- `remote_server_restart_reason` (`src/remote/restart_policy.rs:16-37`) returns the reason a restart is needed: generation, surface-interest or health-check capability, or the server not being a detached daemon.
- `remote_install_running_server_plan` (`restart_policy.rs:40-61`) turns that reason into a plan:
  - `KeepRunning` when there is no reason.
  - `LiveHandoff` only when the user passed `--handoff` and the server supports it (`src/cli/spec.rs:22`; `attach.rs:68`). The handoff runs `server live-handoff --import-exe … --expected-protocol … --expected-version …` (`attach.rs:428-450`).
  - `StopRequired` otherwise.
- With `KeepRunning`, the new binary is installed on disk while the older server keeps running (`attach.rs:2057-2066`).
- Without a TTY, `StopRequired` is an error (`attach.rs:2068-2078`).

**Local mismatch**
- `PROTOCOL_VERSION` = 22 must match exactly. The error says which side to upgrade (`src/protocol/wire.rs:20, 1750-1767`).

## 3b. T3 Code SSH-managed hosts

**Transport**
- `ssh -n -N -L <local>:<remote>` with `ExitOnForwardFailure=yes`, `ControlMaster=no`, `ControlPath=none`, `ServerAliveInterval=15`, and `ServerAliveCountMax=3` (`packages/ssh/src/tunnel.ts:1674-1696`).
- A separate ssh command runs the launch script (`tunnel.ts:1360-1385`).

**Runtime**
- The runtime lives in `~/.t3/runtime/versions/<version>`.
- A host `t3` is used only if `--version` prints exactly `t3 v<version>`.
- Installs take a noclobber lock, verify SHA256SUMS, and check that the binary runs before marking the install ready (`tunnel.ts:500-592`).

**Start and reuse**
- The server is started as `nohup env T3CODE_NO_BROWSER=1 <runner> serve --host 127.0.0.1 --port … </dev/null &`, recording pid, port, and `managed` in `~/.t3/ssh-launch/<key>/` (`tunnel.ts:1125-1132`).
- The script first tries to reuse a server it already knows about, in three places:
  - its own record;
  - `userdata/server-runtime.json`, which covers adopting a `t3 serve` or boot-service server;
  - a sibling key's record.
- Launches are serialized by `.launch.lock` (`tunnel.ts:651-660, 913-1060`).
- The launch script exits on HUP or PIPE so a dropped SSH session releases the lock (`tunnel.ts:675-677`).

**Version mismatch**
- `RUNNER_CHANGED` is a byte comparison (`cmp`) of the runner script, which embeds `T3_ARCHIVE_VERSION` (`tunnel.ts:481-495, 764-767`).
- When the runner changed, the launcher is this desktop, and `keeps_running_server` fails, T3 kills the managed server and relaunches it (`tunnel.ts:1012-1020`).
- `keeps_running_server` passes, keeping the server, when its `serverVersion` is the same as the client's or newer. The comment explains why: "An older client replacing a same-or-newer server would run below the database's migrations" (`tunnel.ts:813-817`; `apps/server/src/cli/sshHelper.ts:153-174`). This check exists only in archive mode. In the node-script runner mode a changed runner always replaces the server.
- A server launched by another desktop is borrowed and never replaced (`tunnel.ts:769-777`). Adopted ("external") servers are never replaced or stopped (`tunnel.ts:1007-1013, 1315`).

**Lifetime**
- The server survives an SSH drop. The script comment says "Reconnect owns the local tunnel, not the lifetime of an already running server" (`tunnel.ts:1014`).
- The managed server is stopped in two cases:
  - an explicit disconnect (`tunnel.ts:2462-2476`);
  - the tunnel entry's scope finalizer runs `stopRemoteServer` (`tunnel.ts:2194-2230`). The manager scope's finalizer closes all tunnels (`tunnel.ts:2001`), so a clean desktop shutdown appears to stop servers it launched.
- Closing a stale forward skips the remote stop (`tunnel.ts:2334-2337`).
- The stop script leaves alone any server another desktop launched and any external server (`tunnel.ts:1300-1330`).

## 4. Older or newer server: tmux, zellij, zmx, herdr

**tmux**
- `PROTOCOL_VERSION` = 8 (`tmux-protocol.h:23`).
- On a mismatch the server sends `MSG_VERSION` and marks the peer bad (`proc.c:139-145`).
- The client prints "protocol version mismatch (client %d, server %u)" and exits 1 (`client.c:659-667`). It refuses and does not restart the server.

**zellij**
- IPC sockets live under `contract_version_1` (`zellij-utils/src/consts.rs:37, 110-111, 352`).
- Within one contract, a server that cannot parse a request returns "may be running a different version of Zellij" (`zellij-server/src/lib.rs:120`).
- For the web server, a different version only gets a note suggesting `--stop`/`--start` (`src/lib.rs:404-417`).

**zmx**
- `PROTOCOL_VERSION` = 1 (`src/ipc.zig:6`).
- A frame with any other version makes the reader clear its buffer and return nothing, silently (`ipc.zig:228-234`).
- The v1.0.0 changelog says "Daemons and clients must be on the same version" (`CHANGELOG.md:33`).

**herdr:** it refuses and names the side to upgrade (see 3a).

## Common pattern

Zed and herdr follow the same steps:
1. Make sure a compatible binary is on the remote: Zed by versioned filename, herdr by generation and capabilities.
2. Run `ssh -T host <bin> proxy | remote-client-bridge`.
3. The proxy checks for a pid file or a listening socket. If needed it starts a detached server from the same executable and polls until the socket appears.
4. The proxy pumps its stdio to the server's Unix socket(s).
5. The proxy exits with a distinct code when the server is gone (Zed uses 90), so the client can tell "reconnect" from "start fresh".

How each tool detaches the server:
- **Zed:** null stdio, plus `-T` so there is no pty. It calls no `setsid` on Unix.
- **herdr:** `setsid` with null stdio.
- **T3:** `nohup … &`.

Idle reaping:
- **Zed:** the server exits after 10 min with no connection.
- **`serve-web`:** 1 h per commit.
- **VS Code server:** 5 min, and only with the opt-in flag.
- **herdr:** its 60 s timeout applies only to the bridge process.

| Tool | On mismatch |
|---|---|
| Zed | Fresh connect always kills and replaces the server for that identifier; the versioned binary path makes this an upgrade |
| VS Code | One server per commit; rejects a client with a different commit |
| herdr | Keep if generation and capabilities match; otherwise live handoff (opt-in `--handoff`) or an interactively confirmed stop |
| T3 | Replace a managed server only when the runner changed and the server is older (archive mode); never replace borrowed or external servers |
| tmux / zmx | Refuse (zmx silently drops frames) |
| zellij | Separate socket directory per contract version |

**Omission that matters for stead:** systemd-logind `KillUserProcesses=yes` ends the session scope and all its processes at logout. That includes servers started with `setsid` or `nohup` from an SSH session. The upstream default is "yes", the man page notes this "will break tools like screen(1) and tmux(1), unless they are moved out of the session scope", and it points to linger and `user@.service` as the alternative (logind.conf(5), copy at `/tmp/stead-research/man/logind.conf.5.html.txt`).

When tmux is built with `ENABLE_CGROUPS`, it moves each spawned pane into a transient `tmux-spawn-*.scope` through `StartTransientUnit` (`spawn.c:506-514`; `compat/systemd.c:107-160`). The code comment gives systemd-oomd isolation as the reason. Grepping Zed `crates/remote*`, herdr `src`, and T3 `packages/ssh/src` found nothing that escapes the session scope.

## Verification notes

- **Zed:** "replaces on mismatch" was too narrow. A non-reconnect proxy kills any existing server for its identifier, whatever its version. Also added:
  - the empty `RemoteStarted` handshake, i.e. no version handshake;
  - the per-channel identifier prefix;
  - the SFTP/SCP upload cite (`ssh.rs:580-584`);
  - the single-connection accept loop.
- **herdr:**
  - The plan is chosen by `remote_install_running_server_plan` (`restart_policy.rs:40-61`). `remote_server_restart_reason` only supplies the reason.
  - `LiveHandoff` needs the `--handoff` flag.
  - `ControlMaster` and `ControlPersist` are set only for managed SSH options. `ServerAliveCountMax=4` was missing.
  - Added that `KeepRunning` still installs the new binary under the old server.
  - The detach cite is now `autodetect.rs:204-233` plus `platform/mod.rs:293-306`.
- **T3:**
  - `keeps_running_server` applies only in archive mode.
  - `RUNNER_CHANGED` is a runner-script byte comparison.
  - External and adopted servers are never replaced.
  - The scope-finalizer stop is tied to `closeAllTunnels` on the manager scope.
  - Corrected cites: launch line 1125, comment line 1014, borrowed-server lines 769-777.
- **VS Code:**
  - Added `--remote-auto-shutdown-without-delay` and the lifetime consumers.
  - `tunnel` commit resolution is cited at `code_server.rs:212-247`. The earlier `control_server.rs:1297-1307` cite is `handle_acquire_cli`, not server start.
  - Both doc quotes are confirmed.
- **zellij:** added the unreadable-request message (`zellij-server/src/lib.rs:120`).
- **New omission:** systemd-logind `KillUserProcesses`, and tmux's transient scope.
- **Confirmed unchanged:** tmux and zmx cites, Zed timing constants and exit code 90, VS Code grace times and commit check, herdr `PROTOCOL_VERSION` 22 and generation 1.

## Unverified

- That a Zed (no setsid) or herdr (setsid) server survives SSH disconnect on Unix, and what happens to it under `KillUserProcesses=yes`. No sshd was available to test.
- That T3's manager scope closes on a normal desktop quit, which would stop the remote server.
- Whether T3 retries the tunnel automatically after an unexpected drop.
- Remote-SSH extension internals: the install path, exec-server mode, and whether it passes `--enable-remote-auto-shutdown`. The extension is closed source.
- Whether Zed cleans up old `zed-remote-server-*` binaries.
- herdr's live-handoff internals.
- Whether VS Code `main@5c6958a` matches current stable.
- Which distros ship logind with `KillUserProcesses=no` by default. This machine has no `/etc/systemd/logind.conf`.