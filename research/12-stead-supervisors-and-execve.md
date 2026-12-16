# Supervisors report (verified and corrected)

I re-checked every material claim against its cited source and re-ran the Docker and execve tests. Most claims hold. The corrections that matter for design are notes 1–4 in "Verification notes" below; the rest are citation fixes and additions.

Sources and versions used:
- **systemd:** main at commit `22853e3`, in the v263-rc period. `git ls-remote` shows v263-rc3 on systemd/systemd and v262.2 on systemd-stable. Sparse clone at `/tmp/stead-research/systemd`; I added `units/`, `meson_options.txt` and `meson.build` to it.
- **tmux:** tag 3.8a, commit `f07aba2`.
- **tini:** tag v0.19.0, commit `de40ad0`, the same build as the local `docker-init`.
- **Others:** s6 v2.15.1.1, s6-overlay `3420e2e`, supervisor `abc6046`.
- **Crate sources:** `/tmp/stead-research/crates/`, plus `~/.cargo/registry` for mio 1.2.6.
- **Test program:** `/tmp/stead-research/exectest/`. New scratch files are in `/tmp/stead-research/verify/`.

There is no systemd or macOS on this machine. The systemd findings come from source and docs; the launchd findings come from docs only.

## 1. systemd user service

**KillMode values** (`man/systemd.kill.xml:63-104`):
- **`control-group` (default):** every process left in the unit's cgroup is killed on stop, after `ExecStop=`.
- **`mixed`:** SIGTERM goes to the main process, then SIGKILL to everything left in the cgroup.
- **`process`:** only the main process is killed. The docs mark it "(not recommended!)".
- **`none`:** nothing is killed ("strongly recommended against!").
- Lines 79-82 say `process` and `none` let processes "escape the service manager's lifecycle and resource management".

**Deprecation warnings:** only `KillMode=none` gets one. `src/core/load-fragment.c:908-913` logs "Support for KillMode=none is deprecated and will eventually be removed."
- Nothing in `src/core`, `man/` or NEWS warns about `KillMode=process`.
- NEWS for v246 (`NEWS:13564-13566`) adds logging of leftover processes on stop and the warning about `KillMode=none`.
- On stop, each leftover process gets an info line: "Unit process … remains running after unit stopped." (`src/core/unit.c:6347-6364`).
- On the next start it gets a warning: "Found left-over process … while starting unit. Ignoring." (`unit.c:6326-6345`). The start only refuses when `SendSIGKILL=no` is combined with `control-group` or `mixed` (`service.c:2953-2957`).

**`setsid` and double-forking do not leave the cgroup.** `unit_kill_context` (`unit.c:5223`) calls `cg_kill_recursive` on the unit's cgroup path (`unit.c:5290`, SIGHUP pass at `:5309`).
- **`control-group`:** the cgroup is killed at the SIGTERM step.
- **`mixed`:** the cgroup is killed only at the KILL step (`unit.c:5258`).
- **Result:** with either mode, detached holders die on `systemctl --user stop` or `restart`.

**Crash with `Restart=always`:**
- **Non-zero exit or signal:** `service_enter_running` → `service_enter_signal(SERVICE_STOP_SIGTERM)` (`service.c:2834`).
- **Clean exit:** `service_enter_exited_or_stop` → `service_enter_stop` (`:2813-2822`).
- **Kill step:** both paths reach `unit_kill_context` (`service.c:2707`).
- **`mixed` with the main process already dead:** the SIGTERM step kills nothing, so the unit goes straight to `SERVICE_STOP_SIGKILL` (`service.c:2721-2722`), and the cgroup gets SIGKILL at once.
- **`process`:** only the (already dead) main process is targeted. Holders survive and stay in the service's cgroup, and the restart logs a left-over warning for each one.
- **Main-exit handling** is in `service_sigchld_event`, `service.c:4801ff`.

**Added: `ExitType=cgroup` (v250).** With it, "the service will be considered running as long as at least one process in the cgroup has not exited" (`man/systemd.service.xml:319-341`). The code does not act on the main process exiting while the cgroup still has processes (`service.c:4888-4890`). So if holders share stead's cgroup, a crash of stead would not be treated as a stop and no restart would happen. The default is `main`.

**`Delegate=` does not protect sub-cgroups.** It hands the subtree below the unit's cgroup to the unit to manage (`man/systemd.resource-control.xml:1416-1439`), and the kill is recursive over that subtree.

**Moving children out of the service cgroup:**
- **CLI:** `systemd-run --user --scope …`. `man/systemd-run.xml:709-733` shows this for screen. The process lands in a scope under `user@.service`, so it is not in the session scope.
- **D-Bus:** `Manager.StartTransientUnit` with a `PIDs` property (`au`, where 0 means the D-Bus sender; `src/core/dbus-scope.c:88-123`) or `PIDFDs` (`:143-164`).
  - Each PID goes through `unit_pid_attachable`. It refuses PID 1, the manager itself, and kernel threads (`unit.c:6408-6434`).
- **How tmux does it:**
  - **Where:** `compat/systemd.c:107-300`, called from the forked pane child before exec at `spawn.c:507-515`. The comment there says the purpose is "systemd-oomd isolation". It is only built with `--enable-systemd` and can be turned off with `--disable-cgroups` (`configure.ac:518-529`).
  - **What it creates:** `tmux-spawn-<uuid>.scope` holding the child's own `getpid()`, with:
    - `SendSIGHUP=yes`
    - the parent's user slice, falling back to `app-tmux.slice`
    - `CollectMode=inactive-or-failed`
    - `Before=` and `PartOf=` the unit that started the server (`:236-262`)
  - **History:** the feature arrived in tmux 3.4 (`CHANGES:980`, `:1020`). `PartOf=` was added in commit `8a0b4e0d`, first released in 3.7 (`CHANGES:468`).
  - `PartOf=` means "When systemd stops or restarts the units listed here, the action is propagated to this unit" (`man/systemd.unit.xml:778-785`). So tmux-style scopes are stopped or restarted along with the parent unit.
- **Varlink:** `io.systemd.Unit.StartTransient()` was added in v261 (`NEWS:2362`). In v263-in-progress it can also start scopes (`NEWS:462`).
- **Detaching from a scope:** `Scope.Abandon()` / `Manager.AbandonScope()` tell systemd the creating manager "lost interest" without stopping the scope (`man/org.freedesktop.systemd1.xml:12785-12787`).

**Rust options** (crates.io API, 2026-12-15):
- `zbus` 6.6.0.
- `zbus_systemd` 0.26201.0 with feature `systemd1`. It has generated `start_transient_unit` and `abandon_scope` (`src/systemd1/generated.rs:241`, `:273`) and a `zbus-async-tokio` feature (`Cargo.toml:64`).
- `systemd` 0.11.1, "A rust interface to libsystemd/libelogind provided APIs".
- `libsystemd` 0.7.2, pure Rust.
- `sd-notify` 0.5.0.

**User manager shutdown:**
- **Unit settings:** `units/user@.service.in` sets `KillMode=mixed`, `Delegate=pids memory cpu`, `DelegateSubgroup=init.scope`, `Type=notify-reload` and `BindsTo=user-runtime-dir@%i.service` (lines 13, 22, 29-31).
- **Stop sequence:** stopping user@ sends SIGTERM to `systemd --user`, which stops its own units according to their own KillMode. Then `mixed` SIGKILLs whatever is left under `user@UID.service`, which includes transient scopes and leftovers from `KillMode=process`.
- **Logout without lingering:** "After the user logs out of the last session, user@.service and all services underneath it are terminated" (`man/systemd-run.xml:734-742`). `loginctl enable-linger` keeps it running (`man/loginctl.xml:186-195`).
- **Runtime directory:** `user-runtime-dir@` removes `/run/user/UID` when it stops (`man/user@.service.xml:46-51`).
- **`RemoveIPC=`** defaults to yes. It covers SysV and POSIX IPC only, not Unix-socket files (`man/logind.conf.xml:385-391`).

**Started from a terminal, outside systemd:** the process stays in the cgroup it was launched from; `setsid` doesn't change that. For login sessions that is `session-N.scope`.
- `KillUserProcesses=yes` kills the session scope on logout; `no` "abandons" it. The docs say yes "will break tools like screen and tmux, unless they are moved out of the session scope" (`man/logind.conf.xml:104-129`).
- **Upstream default:** the meson boolean `default-kill-user-processes` has no `value:` (`meson_options.txt:91`). Meson booleans default to `true`, per the Meson Build-options docs via Context7. So the upstream default is `KillUserProcesses=yes`.
- **Debian:** builds with `-Ddefault-kill-user-processes=false` (salsa `systemd-team/systemd`, `debian/master`, `debian/rules:74`; changelog head 262.2-1).

## 2. launchd agent

From `launchd.plist(5)`. The source is an unofficial mirror of the Xcode man pages, https://keith.github.io/xcode-man-pages/launchd.plist.5.html, saved to `/tmp/stead-research/launchd-doc/`.
- **AbandonProcessGroup:** "When a job dies, launchd kills any remaining processes with the same process group ID as the job. Setting this key to true disables that behavior."
- **Expectations:**
  - A job MUST NOT call `daemon(3)` or fork and have the parent exit.
  - launchd "can perform" `setsid(2)` "on the process' behalf with the appropriate launchd.plist keys".
- **KeepAlive:** `true` will "unconditionally keep the job alive". "Jobs that exit quickly and frequently when configured to be kept alive will be throttled." KeepAlive implies RunAtLoad.
- **ThrottleInterval:** by default, jobs "will not be spawned more than once every 10 seconds".
- **ExitTimeOut:** the SIGTERM-to-SIGKILL gap "is system-defined".
- **Added: ProcessType.** If it is unspecified, "the system will apply light resource limits to the job, throttling its CPU usage and I/O bandwidth".

The documented kill is by process group only, and a holder that calls `setsid()` gets a new process group. I found no primary source on whether `launchctl bootout` or unload goes beyond the process group.

## 3. Docker `init: true` (tini 0.19.0)

- **Reaping:** `reap_zombies` loops `waitpid(-1, …, WNOHANG)` and reaps any child (`src/tini.c:541-603`).
- **Exit when the main child exits:** the main loop returns as soon as `child_exitcode != -1` (`tini.c:665-680`). The exit code is the child's status, or 128+signal (`:567-590`). It does not wait for other processes.
- **Re-tested** (rootless docker 29.10.2, `--init`, `oven/bun:1.4.5-alpine`):
  - A double-forked `(setsid sleep 300 &)` showed `PPID 1` under `docker-init`.
  - An exited orphan left no zombie.
  - When the main `sh` exited 7, `docker run` exited 7 at once with the orphan still running.
- **Shell restart loop, re-tested:** each daemon iteration that exited left its `setsid sleep` alive with PPID 1, and the container kept running.
- **s6-overlay:**
  - `s6-svscan` runs as PID 1 (README:277).
  - In stage 3 (README:167-173) every remaining process gets TERM, then KILL after `S6_KILL_GRACETIME` (default 3000 ms, README:858).
  - s6-supervise "always spawns its child in a new session" (`doc/s6-supervise.html:204`).
  - On timeout it kills only the service PID, unless `flag-timeout-killpg` exists (`doc/servicedir.html:190-194`).
  - The finish script gets the pgid, which the docs call "not an entirely reliable mechanism" (`:127-131`).
- **supervisord:**
  - `reap()` uses `waitpid(-1, WNOHANG)` and logs "reaped unknown pid" for processes it did not start (`supervisor/supervisord.py:291-306`, `options.py:1317-1328`).
  - `stopasgroup` and `killasgroup` default to false (`docs/configuration.rst:844-862`).

## 4. execve self-upgrade (Rust/tokio)

**CLOEXEC defaults:**
- **Rust std (rustc 1.100.1):** `SOCK_CLOEXEC` for `socket` (`library/std/src/sys/net/connection/socket/unix.rs:85`), `socketpair` (`:135`) and `accept4` (`:268`); `O_CLOEXEC` for `open` (`sys/fs/unix.rs:1235`).
- **mio 1.2.6:**
  - `new_socket`, which `bind` uses, ORs in `SOCK_NONBLOCK|SOCK_CLOEXEC` (`src/sys/unix/net.rs:30`).
  - `socketpair` does the same (`uds/mod.rs:116`), and so does `accept4` (`uds/listener.rs:86`).
  - On Darwin it falls back to `fcntl` (`listener.rs:125`).

**Test, re-run:** a tokio program with 4 workers binds a `UnixListener`, clears `FD_CLOEXEC`, passes the fd in `STEAD_LISTEN_FD`, and calls `Command::new("/proc/self/exe").exec()` from a `spawn_blocking` thread. Results:
- The fd had `cloexec_default=true`.
- The exec ran from tid 34963 and the PID stayed 34949.
- fd 6 was inherited.
- A client that connected during the gap (gen1 sleeps 2 s before `accept`) was served by gen1 after 1.80 s.

**Existing fd-handoff conventions:**
- **`sd-notify::listen_fds`** requires `LISTEN_PID == process::id()` (`lib.rs:317-349`).
- **`listenfd`** also accepts `LISTEN_PID` being absent or empty. It honours a non-standard `LISTEN_FDS_FIRST_FD` and calls `env::remove_var` (`unix.rs:110-124`).
- **CLOEXEC:** both crates set CLOEXEC on the fds they hand back.
- **Start fd:** both expect fds to start at 3 by default.
- **`notify_and_unset_env`** removes `NOTIFY_SOCKET` and is documented as safe only before any tokio runtime starts (`lib.rs:195-212`). If it is used, the exec'd image would not inherit `NOTIFY_SOCKET`.

**sd_notify:**
- `MAINPID=` is for when "the real main process is not directly forked off" (`man/sd_notify.xml:300-306`). Since exec keeps the PID, there is nothing to change.
- `RELOADING=1` must be followed by `READY=1` (`:191-203`).
- Since v259, `STOPPING=1` is final, and if the service doesn't exit within the stop timeout "all remaining processes in the unit will be killed" (`:212-215`).

**`Type=notify-reload`** (introduced in v253, `NEWS:9210`):
- It sends SIGHUP (configurable with `ReloadSignal=`).
- The service replies `RELOADING=1` plus `MONOTONIC_USEC=`, then `READY=1`.
- systemd checks that the signal is caught or blocked at the first `READY=1`, and startup aborts if not. It checks again before each reload, warning only (`man/systemd.service.xml:241-279`). The startup failure is new in v262 (`NEWS:1385-1390`).
- execve resets caught signals to their default action, and SIGHUP's default is to terminate. That is a kernel fact I did not test.

**fd store:**
- `FDSTORE=1` holds fds across restart or crash and hands them back through `LISTEN_FDS`.
- They are discarded on stop unless `FileDescriptorStorePreserve=` is set.
- It needs `FileDescriptorStoreMax=` > 0. Fds that hit EPOLLHUP or EPOLLERR are removed unless `FDPOLL=0` is set (`man/sd_notify.xml:396-426`).
- The fd store keeps fds open, not processes: holders still in the service cgroup are killed per KillMode regardless.

**launchd and exec:** I found no primary source.

## Unverified

- **No live systemd tests.** All systemd behaviour comes from source and docs.
- **Other distros' defaults:** only Debian's `KillUserProcesses` default was checked; Fedora, Arch and Ubuntu were not.
- **GUI terminals:** I don't know which cgroup their children land in (`app-*.scope` or a session scope); it depends on the desktop.
- **launchd:**
  - whether bootout or unload kills processes outside the job's process group
  - whether launchd keeps tracking a job whose main process calls execve
  - whether ProcessType limits are inherited by setsid'd children
- **Whether systemd keeps tracking the main process across execve** (pidfd / `MAINPIDFDID`). A pidfd refers to the process, not the program image, so it should; untested.
- **Race on crash:** whether moving a holder with `StartTransientUnit` `PIDs` from inside a `Restart=always` service can still lose a race against the kill when stead crashes.
- **Socket loss on logout:** holders that survive logout in an abandoned session scope would lose socket files under `/run/user/UID` when `user-runtime-dir@` stops. This is inferred from the docs, not tested.
- **tini `-s` and `-g`:** untested.
- **Inheriting a NOTIFY_SOCKET-relative `LISTEN_FDS` at fd 3 together with a stead-passed fd:** not tested.

## Verification notes

1. **`KillUserProcesses` default, corrected.** The original said the meson option has "no explicit value", which implied the upstream default was unknown. Meson booleans default to `true`, so upstream is `KillUserProcesses=yes`. Debian's override to `false` is now confirmed (`debian/rules:74`); before, it was only "believed".
2. **`ExitType=cgroup`, added.** If stead's unit used it with holders in the same cgroup, a crash would not trigger a restart.
3. **`mixed` on a crash, made precise.** When the main process is already dead, the SIGTERM step is skipped and the cgroup is SIGKILLed at once (`service.c:2721`).
4. **`Type=notify-reload` handler check:** the startup failure is new in v262, and the check passes for a blocked signal as well as a caught one.
5. **Rust std citation:** `accept4` is at `unix.rs:268`; line 252 is a comment.
6. **mio citations:** `uds/mod.rs:116` is the `socketpair` path. The listener bind path is `src/sys/unix/net.rs:30`, which is now added.
7. **listenfd:** it does not strictly require `LISTEN_PID`; absent or empty is accepted. It also calls `remove_var`, and it honours `LISTEN_FDS_FIRST_FD`.
8. **User manager shutdown:** made precise. `systemd --user` stops its units first, then `mixed` SIGKILLs what is left. Added `DelegateSubgroup=init.scope`.
9. **`RemoveIPC=`:** clarified that it doesn't cover Unix-socket files. Added the `/run/user` socket-loss caveat to Unverified.
10. **tmux:** added the build flag and the fallback to `app-tmux.slice`. Corrected the 3.7 citation to `CHANGES:468`.
11. **launchd:** noted that the source is an unofficial mirror, and added ProcessType's default CPU and I/O throttling.
12. **NEWS v246 lines:** 13564-13566, not 13565-13567.
13. **Re-tests:** the Docker reparent, exit-code and restart-loop tests and the exec test were re-run and confirmed. My first Docker re-test used a plain backgrounded `setsid`, which didn't orphan the process, so I re-ran it with a double fork.
14. **Cleanup:** all containers ran with `--rm` and were removed, and `exectest` exited by itself. I left `quizzical_antonelli` running because it isn't mine.