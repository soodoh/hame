I've answered all three sections from primary sources: code pinned to a named tag/commit, man pages and official docs. Clones are in `/tmp/stead-research/`. `repo@ref path:line` means a file at that tag or commit. herdr is at v0.9.5 = 2ecf19a9, with master = fc0f99a. Unless I say otherwise, these Linux man pages are the current man7.org versions: unix(7), execve(2), `PR_SET_CHILD_SUBREAPER(2const)`, pidfd_open(2), pid_namespaces(7), logind.conf(5), systemd-run(1), systemd.kill(5) and systemd.service(5).

Headline facts:
- herdr is the only tool here that keeps child processes alive across a server replacement. It hands each PTY master fd to the new server over a Unix socket (SCM_RIGHTS, on Linux and macOS), and the new server cannot learn how a pane exited.
- tmux, shpool and zellij have no live-upgrade path. zmx, dtach and abduco avoid the problem by running one holder process per session.
- Calling `execve` on the server itself keeps its PID, its children and any fds not marked close-on-exec. HAProxy and nginx upgrade this way.
- On macOS a daemon spawned from a terminal needs a private Mach bootstrap call. tmux and herdr both make it.

## 1. How existing tools survive their own restart

### herdr: "live handoff" (opt-in, experimental)
- **Trigger:** `herdr update --handoff` or `herdr --remote X --handoff` (`src/main.rs:710`; docs `docs/versions/0.9.0/website/src/content/docs/session-state.mdx:91-108`). It only works with herdr's own updater, not Homebrew, mise or Nix (same file :108). It is Unix-only; elsewhere it returns `"live handoff is only supported on Unix"` (`src/server/headless/lifecycle.rs`).
- **Mechanism (fd passing to a fresh process, not re-exec):**
  - The old server pauses every PTY reader (`lifecycle.rs:60-69`) and builds a JSON `HandoffManifest`. It spawns `herdr server --handoff-import <sock> <token>` with `setsid` (`src/server/handoff.rs:69-112`, `src/platform/mod.rs:293-307`).
  - It binds a 0600 socket at `<data_dir>/herdr-handoff-<pid>.sock` (`handoff.rs:64-66,142-148`). It checks a token line, sends the manifest, and waits for `validated`.
  - It then sends one `dup`'d **PTY master fd per pane** with `sendmsg` SCM_RIGHTS, in batches of 64 (`handoff.rs:25-29,387-421`). The code comment gives the per-message limits as 253 fds on Linux and 254 on macOS.
  - The handshake continues `restored` → (old server removes its public sockets) → `ready` → `committed` → `owned` (`handoff.rs:183-305`; `lifecycle.rs:160-215`). If anything fails before commit, it rolls back: resume the readers, kill the import child, restore the sockets (`lifecycle.rs:265-285`).
- **What is serialized:**
  - The manifest carries a version (1), source version/protocol, optional expected version/protocol, a session snapshot, the API window title and a host shutdown intent (`handoff.rs:36-54`).
  - Each pane carries `pane_id, child_pid, rows, cols, cell px, keyboard protocol flags, input_state, terminal_title, initial_history_ansi (≤8 KiB replay), agent_state` (`src/handoff_runtime.rs:13-32`; `handoff.rs:31`). Master adds `program_status` (`git diff v0.9.5 fc0f99a`).
  - The import side refuses a version or protocol it doesn't expect (`handoff.rs:242-268`).
- **What is not preserved:** In the project's own words, in-flight requests, waits, subscriptions, client sockets and pane-to-pane messages are dropped, and clients reconnect and retry (`handoff_runtime.rs:6-11`; `session-state.mdx:97`).
- **Child parentage and exit status:**
  - Panes stay children of the old pid and are not re-adopted. The import side gets only `master_fd` plus state (`handoff_runtime.rs:43-48`).
  - `ChildExitReason::Handoff` is documented as "Imported runtimes have no child wait handle in the replacement server" (`src/platform/mod.rs:154-157`).
  - Pane death is detected by EOF on the PTY reader, and "their exit cause is unknowable" (`src/pane.rs:2629-2637`).
  - I found no `PR_SET_CHILD_SUBREAPER` anywhere in `src/` (grep).
  - Liveness checks use `kill(pid,0)` (`src/platform/linux.rs:844`, `macos.rs:1196`). PID reuse is guarded by a process start-time token (`linux.rs:669-681`).
- **What the client sees:**
  - The first client to attach after a handoff triggers a resize "nudge" so the children redraw (`lifecycle.rs:254-262`; `src/pty/actor/unix.rs:228-247`).
  - The update flow prints "pane processes should still be running" (`src/update.rs:1363`). If the handoff fails it reports whether the old server was kept (`update.rs:1380-1401`).
- **Scope limit:** only PTYs are handed over. There are no pipe fds for headless agents.

### shpool (v0.11.7 = 030ceae)
- **Architecture:** one daemon holds every session. Shells are forked onto a PTY with `shpool_pty::fork::Fork::from_ptmx()` (`libshpool/src/daemon/server.rs:1131-1132`).
- **Auto-start:**
  - A client tries to connect. On ECONNREFUSED it deletes the stale socket, spawns `shpool daemon`, then polls with exponential backoff for about 5 s (`libshpool/src/daemonize.rs:40-123`).
  - The daemon double-forks, calls `setsid`, and takes a non-blocking `flock` on a pidfile. That lock is what rejects a second daemon (`daemonize.rs:148-201`).
  - The default socket is `$XDG_RUNTIME_DIR/shpool/shpool.socket`, else `~/.local/run/...` (`libshpool/src/lib.rs:89-90,416-418`).
- **systemd:**
  - It accepts exactly one fd via `LISTEN_FDS` (`daemon/systemd.rs:33-51`).
  - Its units use `ListenStream=%t/shpool/shpool.socket` with `KillMode=mixed` (`systemd/shpool.socket`, `shpool.service`). Master adds `OOMPolicy=continue`.
  - `KillMode=mixed` sends SIGKILL to the rest of the cgroup on stop (systemd.kill(5)), so stopping or restarting the service kills every shell.
  - The README tells you to run `loginctl enable-linger` (README:34).
- **Upgrade:** there is no handoff or fd-passing code (grep). A version mismatch only produces a warning (`libshpool/src/protocol.rs:135-200`). The maintainer, in issue #377: "You can also just restart your daemon if you are ok with dropping your existing sessions" (https://github.com/shell-pool/shpool/issues/377).

### zmx (v1.0.2 = 89bced5)
- **One daemon process and one socket per session**, an idea taken from abduco (`docs/posts/architecture.md:24-27,48,73`).
- The session daemon is created with a double fork and `setsid`, and the PTY comes from `forkpty` (`src/daemonize.zig:94-198`).
- **Snapshot on attach:**
  - The daemon feeds all PTY output to `libghostty-vt` (`architecture.md:31-44`).
  - On attach it resizes the VT to the leader client's size, serializes the terminal state, sends it, and only then resizes the PTY. The shell's SIGWINCH redraw therefore arrives after the snapshot (`src/loop.zig:1044-1070`).
- **Versioning:**
  - Each IPC header carries `protocol_version` (currently 1), and the daemon drops frames that don't match (`src/ipc.zig:6,51,228`).
  - The v1.0.0 changelog says "Daemons and clients must be on the same version" (`CHANGELOG.md:33`).
  - Socket dir: `$ZMX_DIR` → `$XDG_RUNTIME_DIR/zmx` → `$TMPDIR/zmx-<uid>` (`src/cfg.zig:44-57`).

### dtach (master b027c27) and abduco (master 8c32909)
- **dtach:**
  - Each session has one "master" process that runs `setsid` and `forkpty` and unlinks the socket when it exits (`master.c:451-470,640-660`).
  - Its `SIGCHLD` handler only returns (`master.c:69-82`). I found no exit-status reporting.
- **abduco:**
  - It double-forks with `setsid`, then a `forkpty`, so there is one server per session (`abduco.c:418-434`).
  - The server reaps the child with `waitpid(-1, …, WNOHANG)` and stores `WEXITSTATUS` (`server.c:124-131`). It sends that status to clients that attach later (`server.c:274-277`).

### tmux (3.8a = f07aba2f)
- **Auto-start:**
  - The client tries `connect()`. On ECONNREFUSED or ENOENT it takes `flock(LOCK_EX|LOCK_NB)` on `<socket>.lock`.
  - If the lock is busy it waits for it, then retries the connect. Even with the lock it "always retr[ies] at least once" to cover a lost race. Then it unlinks the stale socket and calls `server_start` (`client.c:78-176`).
  - `proc_fork_and_daemon` creates a `socketpair` and forks, and the child calls `daemon(1,0)`. The first client is attached over that socketpair (`proc.c:375-395`; `server.c:177-232`).
  - The socket is `$TMUX_TMPDIR` (else `_PATH_TMP`) + `/tmux-<uid>/<label>`, with `default` as the label (`tmux.h:94-95`; `tmux.c:213-227`).
  - The client passes its own stdin/stdout fds to the server over imsg/SCM_RIGHTS (`client.c:472-475`; `compat/imsg-buffer.c:798`).
- **Version mismatch:** `PROTOCOL_VERSION 8` (`tmux-protocol.h:23`). The server answers a mismatch with `MSG_VERSION` (`proc.c:139-142`), and the client prints `protocol version mismatch (client %d, server %u)` and exits 1 (`client.c:659-666`).
- **Live upgrade:** I found no server re-exec or handoff code in the tree.
- **systemd (`--enable-systemd`, `configure.ac:494-514`):**
  - Socket activation: `systemd_create_socket` uses `sd_listen_fds`, and a socket-activated process skips client mode (`compat/systemd.c:39-55`; `client.c:283-288`). Added in 3.3 (CHANGES:1148).
  - `--disable-cgroups`, which defaults on when systemd is enabled, moves each new pane into its own transient scope through D-Bus `StartTransientUnit`. The scope is `tmux-spawn-<uuid>.scope` with `SendSIGHUP=yes`, the parent's slice (default `app-tmux.slice`), and `CollectMode=inactive-or-failed` (`compat/systemd.c:107-237`; `spawn.c:506-514`). The in-code comment says this is for systemd-oomd isolation. Added in 3.4 (CHANGES:1020).
  - 3.7 added `Before=`/`PartOf=` on the unit that started the server, so systemd doesn't kill panes early at shutdown (`systemd.c:248-262`; CHANGES:468).
  - I found no `default-client-command`-style systemd hook.

### zellij (v0.46.1 = af1cb356)
- **One server process per session:**
  - The client runs `current_exe --server <session socket>` with stdio redirected to null (`zellij-client/src/server_launch.rs:44-110`).
  - The server daemonizes with the `daemonize` crate (`zellij-server/src/lib.rs:3286-3300`).
- **Versioning:** the socket dir is suffixed `contract_version_<N>`, with N=1 (`zellij-utils/src/consts.rs:37,110-111,343-353`). Clients on different contract versions therefore don't see each other's sessions.
- **Resurrection, not live upgrade:** sessions are serialized every 60 s by default ("tabs/panes, cwds and running commands") and later resurrected by re-running commands (`zellij-utils/assets/config/default.kdl:263-269,608-631`).

### Rust crates and the kernel facts behind them
**Crates** (crates.io API, 2026-12-15):
- `sendfd` 0.4.5
- `passfd` 0.1.6, last released 2023
- `tokio-seqpacket` 0.9.1
- `uds` 0.4.2: "fd-passing and seqpacket"
- `command-fds` 0.3.4: passes fds when spawning a child
- `listenfd` 1.0.2: systemd/catflap socket activation
- `shellflip` 2.1.3

**shellflip:**
- The new process is spawned as a **child of the old one** and handed a state pipe, a readiness pipe and the coordination socket. Those fds pass by inheritance (`clear_cloexec` plus env vars), not SCM_RIGHTS (`shellflip/src/lib.rs:28-42,420-450`).
- It also signals readiness through sd_notify (`lib.rs:167-185`).
- Its goal: "No old code keeps running after a successful upgrade" (README).

**SCM_RIGHTS on Linux:**
- unix(7) defines SCM_RIGHTS.
- `SCM_MAX_FD` = 253, and larger arrays make `sendmsg` fail with EINVAL.
- No restriction on fd type is documented.

**SCM_RIGHTS on macOS** (xnu f6217f89):
- `fg_sendable()` allows only `DTYPE_VNODE, DTYPE_SOCKET, DTYPE_PIPE, DTYPE_PSXSHM, DTYPE_NETPOLICY` (`bsd/kern/kern_descrip.c:390-402`). Pipes and sockets can be passed; kqueue fds cannot.
- `UIPC_MAX_CMSG_FD` is 512 (`bsd/kern/uipc_usrreq.c:121`).
- tmux's configure notes "macOS CMSG_FIRSTHDR is broken" and redefines it (`configure.ac:1010-1015`).
- A PTY master in practice: herdr passes them on both Linux and macOS.

**Keeping or watching children after a restart:**
- **execve:** "All process attributes are preserved during an execve(), except…". Close-on-exec fds are closed. `PR_SET_PDEATHSIG` is cleared (execve(2)). An exec'd server therefore keeps its PID, children and non-CLOEXEC fds.
- **Subreaper:** orphans reparent to the "nearest still living ancestor subreaper", which receives SIGCHLD and can `wait()`. The attribute is not inherited by fork but is preserved across execve. Linux ≥ 3.4 (`PR_SET_CHILD_SUBREAPER(2const)`).
- **pidfd:** a pidfd becomes readable when its target exits. `waitid` on it only works for a child of the caller. `pidfd_getfd(2)` can copy another process's fd, subject to a `PTRACE_MODE_ATTACH_REALCREDS` check (pidfd_open(2), pidfd_getfd(2)).
- **Exit code by pidfd:** `PIDFD_INFO_EXIT`/`exit_code` exist in `include/uapi/linux/pidfd.h` at v6.15 but not at v6.14.
- **macOS:** kqueue `NOTE_EXIT` works for any process, but `NOTE_EXITSTATUS` is "Valid only on child processes" (`xnu bsd/man/man2/kqueue.2:547-550`). I found no subreaper equivalent.

## 2. Auto-start and lifetime gotchas

### Linux: logind and systemd
- **KillUserProcesses:**
  - logind.conf(5) says the default is "yes". It also says it "will break tools like screen(1) and tmux(1), unless they are moved out of the session scope".
  - Upstream the default is a build option (`meson_options.txt:91`). Debian (`debian/rules:74`), Fedora (`systemd.spec:1014`) and Arch (`PKGBUILD:173`) all build with `-Ddefault-kill-user-processes=false`.
- **The documented workaround** is `systemd-run --scope --user screen`, which puts the program under `user@.service`. That manager itself goes away after the last logout unless `loginctl enable-linger` is set (systemd-run(1) Example 5; loginctl(1)).
- **fd store:** `FileDescriptorStoreMax=` with `FDSTORE=1` lets a service keep fds in systemd across a restart, and they come back through `sd_listen_fds`. `FileDescriptorStorePreserve=` controls when they are released (systemd.service(5)). Child processes in the unit's cgroup are still subject to `KillMode`.

### macOS
- **Terminal survival:** `setsid` leaves the controlling terminal's session (credentials(7) describes the semantics).
- **Bootstrap namespace:**
  - herdr: "setsid() does not detach from Aqua's Mach bootstrap namespace. Select the per-user endpoint before any children inherit the logout-scoped one." It uses the private `bootstrap_look_up_per_user` and `task_set_bootstrap_port` (`src/platform/macos/bootstrap.rs:63-100`). Handoff children inherit the source's context instead (`bootstrap.rs:22-50`).
  - tmux does the same in `compat/daemon-darwin.c:63-76`, called from its own `daemon()` (`compat/daemon.c:72`; `configure.ac:1016-1017`).
  - Background: the system `daemon(3)` moved a process into the root bootstrap namespace, which lost pasteboard access. tmux 2.6 absorbed the reattach-to-user-namespace workaround (reattach-to-user-namespace@12b7713 `README.md:9-12`, `NOTES:69-85`).
- **launchd socket activation:** `launch_activate_socket(name, &fds, &cnt)` is available from macOS 10.10. It returns ESRCH when the caller isn't managed by launchd (MacOSX11.3 SDK `launch.h:165-196`). shpool's Homebrew path uses `brew services` (shpool README).

### "Auto-start, or run as a service"
- **gpg-agent:**
  - Clients auto-start it under a dotlock on `<homedir>/gnupg_spawn_agent_sentinel`, then re-check the connection before spawning `--daemon` (`common/asshelp.c:280-316,530-536`).
  - systemd activation is deprecated. Commit eae28f1b removed the example units, citing "the race between systemd based autolaunching and the explicit gnupg based and lockfile protected autolaunching". `--supervised` was renamed `--deprecated-supervised` in 2.5.3, having been deprecated since 2.3.6 (`NEWS:854-856`; `doc/gpg-agent.texi:170-176`).
  - It deliberately does not use `XDG_RUNTIME_DIR`, because that directory's lifetime is bound to login. It uses `/run/user/<uid>/gnupg`-style bases instead (`common/homedir.c:1371-1400`).
- **emacs:** `emacsclient -a ""` runs `emacs --daemon` if no server is running (emacsclient.1:63-66). Socket activation and a user unit arrived in Emacs 26 (`etc/NEWS.26:198-208`). The current unit is `Type=notify`, `ExecStart=emacs --fg-daemon` (`etc/emacs.service`).
- **Rootless Docker:** the docs say to `loginctl enable-linger` (docker/docs `engine/security/rootless/_index.md:80`).

### Socket location and limits
- **XDG_RUNTIME_DIR:** mode 0700, and its lifetime is bound to login (it is removed at full logout) (freedesktop basedir spec).
- **Path length:** `sun_path` is 108 bytes on Linux (unix(7)) and 104 on macOS (xnu `bsd/sys/un.h:79`).
- **Races:** tmux uses `flock` on `<socket>.lock` with a retry. shpool uses a pidfile `flock`. gpg uses a dotlock (all cited above).

## 3. Docker and containers
- If PID 1 of a PID namespace exits, the kernel SIGKILLs every process in it. Orphans reparent to that namespace's init unless a subreaper exists (pid_namespaces(7)).
- `docker stop` sends SIGTERM to the main process, then SIGKILL after a grace period (docker/cli `container_stop.md:22-23`).
- `--pid=container:<name>` joins another container's PID namespace (`container_run.md:191-196,244-251`). By pid_namespaces(7), the joining container's processes die when the owning container's PID 1 does.
- **tini** reaps zombies and forwards signals, and is what `docker run --init` provides. If it isn't PID 1 it needs `-s` or `TINI_SUBREAPER` to act as subreaper (tini README:18-20,45-46,160-171).
- **Re-exec prior art (not container-specific):**
  - HAProxy master-worker: on SIGUSR2 "the master process … reexecut[es] itself", and `-x <unix_socket>` fetches listening sockets from the old process (`doc/management.txt:544,694-698`).
  - nginx: on USR2 the old master starts the new binary as its child (https://nginx.org/en/docs/control.html#upgrade).
  - Combined with execve(2), a PID-1 daemon that execs a new binary from a volume keeps its PID, so the namespace is not torn down. That is my inference from the man pages; I found no project documenting it for containers.

## Unverified
- herdr's "254 on macOS" per-message figure. xnu bounds at 512 / `MCLBYTES/sizeof(int)`; I didn't compute the effective number.
- Whether a macOS PTY master opened via `posix_openpt` is `DTYPE_VNODE`. I believe so and herdr relies on it, but I didn't trace it in xnu.
- Ubuntu's KillUserProcesses build flag (Launchpad returned 403). Presumably Debian's `false`, not confirmed.
- Whether `PIDFD_INFO_EXIT` returns the exit code to a non-parent after reaping. The header confirms the field exists; I didn't read the kernel docs on semantics.
- What macOS does to setsid'd processes at GUI logout, beyond what herdr's and tmux's comments imply.
- Zellij's exact resurrection UX (for example, whether commands wait for Enter). I didn't confirm when the contract-version directory was introduced (that git search timed out).
- Distro-packaged gpg-agent systemd units (Debian's salsa tree had none I could find).
- Any tmux FAQ guidance on attaching to an old-version server (`/proc/<pid>/exe`). It is not in the current wiki FAQ.
- Prior art specifically for upgrading a daemon in place inside a long-lived container (binary on a volume plus re-exec): I didn't find any.