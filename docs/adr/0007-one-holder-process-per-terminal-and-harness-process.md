# One holder process per Terminal and harness process

**Stead** must be able to crash, restart or upgrade without killing the **Terminals** and **Harness** processes it runs. So stead owns none of them directly. Each Terminal, each **Takeover** TUI, and each headless harness process gets its own small detached **holder** process: `stead hold`, from the same binary.

What a holder does:

- It owns the PTY or the stdio pipes.
- It reaps the child and keeps the exit status until stead acknowledges it.
- It keeps reading output the whole time. A PTY holder feeds a libghostty-vt emulator, so a View can attach with a snapshot. A harness holder appends to a durable spool, which stead consumes from a cursor it commits along with the **Thread log**.
- It relays the harness's links back to stead, and queues them durably while stead is away. These links are the stdio MCP shim, hook commands and the pi extension. A harness never talks to stead directly.

Because of this, stead is **crash-only**. Every start is a recovery, and an upgrade is an in-place `execve` that keeps stead's PID and listening socket.

## Considered Options

- **herdr-style handoff.** The old daemon passes PTY fds to its successor over SCM_RIGHTS. We rejected it because it covers planned upgrades only: a crash still kills everything. The successor also can't learn how a child exited, and the handoff doesn't cover pipes.
- **One shared session host** (shpool-style) that holds every PTY and pipe while stead restarts freely. We rejected it because upgrading or crashing the host kills everything, and it would still need a durable spool and relay.
- **No host, with T3-style recovery.** T3 kills leftover agents and resumes them natively with "continue where you left off". We rejected it because it loses running shells and editors. It also aborts pi turns, since pi stops on stdin EOF and stalls when nobody reads its output. We keep that recovery only for real loss: a reboot or a holder crash.

## Consequences

- The holder protocol is versioned separately from stead and changes only additively. Every stead speaks every holder protocol version shipped since 1.0, because a holder keeps running its old code until its object ends.
- Holders must sit outside stead's lifecycle.
  - On systemd, each holder runs in its own transient scope with no `PartOf=`, because `setsid` doesn't leave a cgroup.
  - Under launchd, the plist sets `AbandonProcessGroup`.
  - In a container, stead runs in a restart loop under tini, so a stead crash never takes down the container.
  - `hame stop --all` is the only command that kills holders.
- Each live object costs one extra process. A Terminal's holder takes a few MB for 10k lines of scrollback.
