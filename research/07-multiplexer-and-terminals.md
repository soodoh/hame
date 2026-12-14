# 07 — Multiplexers and persistent terminals (facts, not decisions)

Gathered 2026-12-14. Scope: (1) how persistent server-side PTYs are shared by several clients, (2) how to co-exist with herdr/tmux/zellij/Rex, (3) what herdr/Rex can show for a headless agent, (4) Rust and Tauri building blocks.

Primary sources used. Sources that this session cloned or downloaded (local paths so they can be checked again):

| Source | Revision / version | Local path |
|---|---|---|
| T3 Code | tag `v0.1.16` | `/tmp/t3code-research/repo` |
| herdr | `0.9.5` (`Cargo.toml:3`), HEAD `fc0f99a` 2026-12-05; the installed server on this machine reports `server_version=0.9.5` (`~/.config/herdr/herdr-client.log`) | `/tmp/mux-src/herdr` |
| shpool | `libshpool 0.11.7`, HEAD `152a2c4` 2026-12-09 | `/tmp/mux-src/shpool` |
| zmx | `1.0.2` (`build.zig.zon:3`), HEAD `ee04cbf` 2026-12-14 | `/tmp/mux-src/zmx` |
| sshx | `0.4.1`, HEAD `3604e8e` 2026-09-21 | `/tmp/mux-src/sshx` |
| Rex docs (raw `.md` from superlogical.com/rex/docs/…) | fetched 2026-12-14 | `/tmp/rex-docs/*.md` |
| tmux man page, `options-table.c`, `CHANGES` (master) | master on 2026-12-14; latest tag `3.8a` | `/tmp/mux-src/tmuxman/` |
| zellij docs (HTML) | site shows v0.46.1 | `/tmp/mux-src/zellijdocs/` |
| abduco / dtach man pages | master | `/tmp/mux-src/small/` |

Cited paths that start `herdr/…`, `zmx/…`, `shpool/…` or `sshx/…` are relative to `/tmp/mux-src/`. T3 paths are relative to `/tmp/t3code-research/repo`.

---

## 1. How each system shares a persistent PTY

### 1.1 Summary table

| System | Where PTYs live | What a newly attached client receives | Resize policy with several clients | Transport(s) | Survives server restart? | Open source? |
|---|---|---|---|---|---|---|
| **T3 Code** v0.1.16 | Node server, node-pty (`apps/server/src/terminal/NodePtyAdapter.ts`) | **Cleaned raw-byte history replay.** The snapshot `history` string is capped at 5,000 lines / 8 MiB, or the client's `maxHistoryBytes`. An incremental delta is sent after an `afterSequence` cursor when `sessionGeneration` matches. The client emulates the VT. | **Smallest attached viewer wins on each axis** (`Manager.ts:2624-2637`) | Effect RPC over WebSocket. Terminal output is byte-windowed with ACKs (8 chunks / 64 KiB pending; `OutputProtocol.ts:17-18`). | No. Shells die. History is persisted to disk (`terminalLogsDir = logs/terminals`, `config.ts:178`) and `resume` re-attaches to history. | Yes |
| **herdr** 0.9.5 | Rust server; vendored `portable-pty 0.9.0` (`Cargo.toml:39,58`) | **Server-side VT emulation (vendored libghostty-vt)** with rendered frames. The default `SemanticFrame` encoding is a cell grid; `TerminalAnsi` sends already-diffed ANSI (`src/protocol/wire.rs:41-48`). There is a sparse `surface_delta` v1 (`src/protocol/surface_delta.rs:10-11`). | **Per tab.** One client: everything follows it. Several clients on the same tab: the last client to focus, select or interact with it controls the pane sizes (`docs/…/concepts.mdx` "Client and server"). Direct attach has a single writable owner (`--takeover`). | Local Unix sockets: `herdr-client.sock` for the binary client protocol, `herdr.sock` for the JSON API. Remote: `ssh … herdr remote-client-bridge` over SSH command stdio (`src/remote/attach.rs:1,417-425`). | Layout yes. Processes no, unless live `--handoff`. Screen history only with `[experimental] pane_history = true`. Agents come back through native resume (`session-state.mdx`). | Yes, Apache-2.0 |
| **Rex** (Superlogical) | Rex server (Linux, FreeBSD, Windows, macOS app) | The server "keeps each terminal's screen and history" (`what-is-rex.md`). `rex capture` emits text, HTML or **VT** from about 64 MiB of scrollback (`reference_cli.md:211-235`). A live stream is opened with a `data.connect` ticket, then a WebSocket to `/api/data`, subprotocol `rex.data.terminal.v1` (`reference_api.md:414-437`). **The wire format (bytes, snapshot or diff) is UNVERIFIED.** | **Owner-based.** "When the clients attached to a session want different things for a block, such as a terminal's size, the block follows its owner." Claims queue as `take`/`request` (`reference_api.md:1465-1489`). Non-owners render at the owner's size and scroll (Hashimoto, x.com/mitchellh/status/2105276075613815258; secondary source). | Unix socket by default. Also SSH (`ssh://`), built-in Tailscale, Tailscale Serve, a tailnet address, and plain HTTP with `--allow-anonymous` (`linux_remote-access.md`). | Sessions, tabs and panes are restored. Programs restart through OSC 7577 or resume rules (`features_session-restore.md`). | **No** (closed source; libghostty is MIT) |
| **tmux** (master; tag 3.8a) | tmux server | **Server-side grid.** The server redraws the client from its own screen. Control mode (`-C`) streams `%output pane-id value` (`tmux.1:9437-9541`). | `window-size` option: `largest`, `smallest`, `manual`, `latest`. **Default is `latest`**, the most recently active client (`options-table.c:2049-2057`; `tmux.1:6640-6663`). | Unix socket (path in `$TMUX`) | No | Yes, ISC |
| **zellij** 0.46.x | zellij server | Server-side grid. Web client, `zellij attach https://…`, and `zellij watch` for read-only. | Old behaviour: the smallest client (issue #4253). Since 0.46 there are "Per-Client Tab Sizes": each tab is sized only by the clients viewing it, and clients on the same tab converge (release notes, via search; PR #5715 proposes `resize_session_to`). **Exact algorithm UNVERIFIED.** | Unix socket. Built-in HTTPS web server on 127.0.0.1:8082 by default, with login tokens and read-only tokens (zellij.dev/documentation/web-client.html). Protobuf client/server contract since 0.44. | Session "resurrection" re-runs the layout and commands; processes do not survive | Yes, MIT |
| **shpool** 0.11.7 | shpool daemon | Raw bytes while attached, plus an in-memory `shpool_vt100` render. On reattach it redraws `"screen"` (default), `{lines=n}` or `"simple"` (SIGWINCH only) (`shpool/README.md:343-353`; `shpool/CONFIG.md:44-82`). | **Single client per session** (`README.md:366`) | Unix socket | No | Yes, Apache-2.0 |
| **zmx** 1.0.2 | One daemon per session | The daemon feeds PTY output to clients *and* to libghostty-vt. On reattach it sends "terminal snapshot to client stdout" (`zmx/docs/posts/architecture.md` "libghostty-vt"). Uses the libghostty `TerminalFormatter` with `.emit = .vt` (`src/terminal.zig:173`). | **Leader client.** "The leader controls terminal state and cols/rows". Typing makes a client the leader; terminal-generated replies do not (`src/loop.zig:653-655`, `src/terminal.zig:28-32`). When the leader leaves, the oldest client takes over (`loop.zig:743`). | Unix socket per session | No | Yes, MIT |
| **abduco** | One server per session | Raw bytes. No screen restore (zmx comparison table). | The "primary client" controls the size. `-l` attaches with the lowest priority. `-r` makes a client read-only (`abduco.1:105-126`). | Unix socket | No | Yes, ISC |
| **dtach** | One master per session | Raw bytes. On attach it asks for a redraw: `-r none`, `ctrl_l` (default) or `winch` (`dtach.1:144-163`). | The last attacher's WINCH applies (UNVERIFIED detail) | Unix socket | No | Yes, GPL |
| **WezTerm mux** | `wezterm-mux-server` | **Server-side terminal model.** The client caches lines. The server pushes `GetPaneRenderChangesResponse` deltas (dirty lines plus cursor) per client, keyed by the `SequenceNo` last sent. The client fetches missing lines with `GetLines` (deepwiki wezterm 2.2.2; `wezterm-client/src/client.rs`). | `Resize` RPC exists. **Multi-client policy UNVERIFIED.** | Unix domain, SSH domain (SSH bootstraps, then a Unix socket), TLS domain (SSH bootstrap, then TLS over TCP) (wezterm.org/multiplexing.html). Optional predictive local echo. | No | Yes, MIT |
| **mosh** | `mosh-server`, one client | **Server-side emulator.** SSP over UDP syncs a `Screen` object as diffs from the last acked state and may skip intermediate frames. Only the current screen is synced, with no scrollback (Winstein & Balakrishnan, USENIX ATC'12). | One client | UDP and AES-OCB, bootstrapped over SSH | No | Yes, GPL |
| **VS Code** | ptyHost process | `@xterm/headless` plus `SerializeAddon` per terminal. On reconnect it serializes the buffer to VT and replays it. `terminal.integrated.persistentSessionScrollback` defaults to 100 lines (code.visualstudio.com/updates/v1_60; vscode issue #338148). | One window owns the size (UNVERIFIED) | Local IPC, or the VS Code server protocol for remotes | Process "revive" restores the buffer and starts a new shell | Yes (MIT core) |
| **ttyd** | ttyd process | **A new process per WebSocket client by default.** Sharing is done by wrapping tmux (`ttyd tmux new -A -s ttyd`). Byte protocol: `'0'+data` (ttyd man page). | n/a (per-client process) | WebSocket (libwebsockets), browser runs xterm.js | No | Yes, MIT |
| **sshx** 0.4.1 | The host's `sshx` CLI owns the shells. The server relays. | **Raw-byte replay.** The server keeps the last **2 MiB** per shell (`sshx/crates/sshx-server/src/session.rs:26`). The browser `Subscribe(Sid, chunk_index)` call gets the chunks after that index (`web/protocol.rs:93-94`). Data is end-to-end encrypted (Argon2 + AES). | One size per shell window, set by `Move(Sid, Option<WsWinsize>)`; whoever moves or resizes last wins (`web/protocol.rs:89-90`) | gRPC (host↔server), WebSocket (browser↔server), xterm.js fork `sshx-xterm` (`package.json:26`) | No | Yes, MIT |

### 1.2 T3 Code terminal RPC in detail (v0.1.16)

| Fact | Value / behaviour | Citation |
|---|---|---|
| RPC methods | `terminal.open`, `terminal.attach` (stream), `terminal.observe` (read-only), `terminal.write`, `terminal.resize`, `terminal.clear`, `terminal.close`, plus `subscribeTerminalMetadata` | `packages/contracts/src/rpc.ts:595-601`; prior inventory `research/04-gui-feature-inventory.md` §9 |
| Terminal IDs | Chosen by the client; "the server never allocates them". Keyed by `(threadId, terminalId)`. | `packages/contracts/src/terminal.ts:241-246` |
| Scrollback retained on the server | 5,000 lines **and** 8 MiB | `Manager.ts:113-114`; `docs/user/terminal.md` |
| Incremental attach cursor | `afterSequence` + `sessionGeneration`. `sessionGeneration` rotates on restart or clear, so a stale cursor falls back to a full snapshot. The response has `incremental: true` when `history` holds only output after the cursor. | `terminal.ts:260-270, 352-380` |
| Delta ring | `MAX_OUTPUT_DELTA_ENTRIES = 4096`. Delta bytes are capped at `min(historyByteLimit, DEFAULT_MAX_TERMINAL_BUFFER_BYTES = 512 KiB)`. | `Manager.ts:118, 2343`; `terminal.ts:6` |
| Client history budget | `maxHistoryBytes`: "Snapshots carry only the history a client this bounded keeps" | `terminal.ts:264-265` |
| Cut sequences | `historySequenceState` and `supportsSnapshotSequenceState` let a viewer skip a discarded prefix that was cut inside an escape sequence | `terminal.ts:261-263, 361-364`; `Manager.ts:1642-1680` |
| Replay cleaning | Query traffic (DECRQM/DECRPM, DECRQSS/XTGETTCAP, kitty keyboard `?u`) is stripped from history so replay does not trigger fresh replies. The 1049 alt-screen round-trip is handled specially. | `Manager.ts:1425-1500` |
| Multi-viewer sizing | "Attached viewers share one PTY sized to the smallest of them". The same `viewerId` (one client connection) counts once. A caller's own size applies only when no viewer has reported one. | `Manager.ts:210-212, 2624-2647` |
| Grid broadcast | The PTY grid change rides on the `activity` event (`cols`, `rows`) because older clients reject unknown event types. The snapshot carries `cols`/`rows` "every renderer of this terminal should draw". | `terminal.ts:375-376, 469-477` |
| Query-reply ownership | "The first attached viewer to answer a query keeps answering until it detaches or falls behind". Replies from other viewers are dropped. | `Manager.ts:205-212, 2610-2622` |
| Overflow | A viewer whose stream overflowed is "behind" and misses queries. The stream re-subscribes and the `viewerId` stays attached until the whole stream ends. | `Manager.ts:222-228, 392` |
| Idle TTL | **No time-based TTL was found.** `closeIdle` closes running terminals with no running subprocess and no new activity. It is called on thread settle (`closeOnSettle`) and by the project setup-script runner. At most **128** exited/errored sessions are retained (`DEFAULT_MAX_RETAINED_INACTIVE_SESSIONS`) before LRU eviction. | `Manager.ts:136, 269-272, 3136-3160, 4892-4950`; `ProjectSetupScriptRunner.ts:610,699` |
| Subprocess detection | Polls the process table (1 s default, up to 60 s) to set `hasRunningSubprocess` and a label | `Manager.ts:120-134, 965-1090` |
| Resume after server restart | `resume: true` makes resubscriptions "preserve stopped terminals; unknown IDs recover after a server restart". Close markers are kept in memory. History files are under `terminalLogsDir`. | `terminal.ts:282-283`; `Manager.ts:2407, 4098-4150`; `config.ts:178` |
| Server shutdown | The manager finalizer drains all sessions and pending kills | `Manager.ts:3868-3880` |
| Write limits | `terminal.write` data ≤ 65,536 UTF-16 units. `bracketedPaste` / `plainWrite` phases. `binary` flag. | `terminal.ts:287-309` |
| Size bounds | cols 1–1000, rows 1–500. Default open size 120×30. | `terminal.ts:221-226`; `Manager.ts:138-139` |
| Client renderer | **Not xterm.js.** The web app uses its own adapter over the official `libghostty-vt` C ABI compiled to wasm (Canvas 2D renderer). The same ABI is used natively on Android. The pin is in `native/libghostty-vt/VERSION` (`573c4a21…`). | `apps/web/src/terminal/ghostty/README.md`; `apps/web/scripts/build-libghostty-wasm.sh` |

### 1.3 herdr server internals relevant to multi-client attach

| Fact | Citation |
|---|---|
| A server plus one or more clients. The server owns panes. Detach is `ctrl+b q`. The server ignores SIGHUP. | `docs/next/website/src/content/docs/persistence-remote.mdx`, `concepts.mdx` |
| Per-pane scrollback limit defaults to 10,000,000 bytes (log line `pane_scrollback_limit_bytes=10000000`) | `~/.config/herdr/herdr-server.log` |
| Binary client protocol: u32 LE length prefix, `PROTOCOL_VERSION = 22`, 2 MB max frame (32 MB with Kitty graphics) | `src/protocol/wire.rs:19-35` |
| A stable "endpoint generation" lets client and server versions differ. Capabilities `surface_interest` and `health_check` are required for saved SSH machines. | `socket-api.mdx` "Protocol stability" |
| Direct attach (`herdr terminal attach`, `agent attach`) "streams the current rendered terminal state, then live ANSI frames". One writable owner. | `persistence-remote.mdx` "Direct terminal attach" |
| Bridges: `herdr terminal session observe <target> --cols --rows` emits NDJSON `terminal.frame` records (base64 ANSI). Observers are read-only, and several can watch at once. `terminal session control … --takeover` reads NDJSON `terminal.input`/`resize`/`scroll`/`mouse`/`release` on stdin. A stalled observer is dropped after 30 s. | `persistence-remote.mdx`; `cli-reference.mdx:371-405` |
| Remote: `herdr --remote host` runs a local UI and starts `herdr remote-client-bridge` on the host over SSH stdio. It can install or upgrade the remote binary, and managed SSH config adds keepalive and ControlMaster. | `src/remote/attach.rs:1,417-440`; `persistence-remote.mdx` |
| Phones: "Herdr works on your phone without a mobile app or web dashboard", over any SSH client (e.g. moshi) | `how-to-work.mdx:49-58` |
| Pane history after a cold restart is opt-in (`[experimental] pane_history = true`, stored in `session-history.json`) because it may contain secrets | `session-state.mdx` |
| Live handoff (`herdr update --handoff`) transfers PTYs to a new server process. It batches more than 64 panes. Experimental. | `session-state.mdx` "Live handoff" |

---

## 2. Integration points for co-existing with herdr / tmux / zellij / Rex

### 2.1 Detecting the host multiplexer (environment inside a pane)

| Host | Variables set in child processes | Notes / citation |
|---|---|---|
| herdr | `HERDR_ENV=1`, `HERDR_PANE_ID`, `HERDR_TAB_ID`, `HERDR_WORKSPACE_ID`, `HERDR_SOCKET_PATH`, `HERDR_BIN_PATH`. Plugins also get `HERDR_PLUGIN_*`. | `add-herdr-support.mdx` "How it works"; `cli-reference.mdx:563-576`; `plugins.mdx` "Commands and environment". A pane moved across workspaces keeps its launch-time IDs, and the old ID is kept as an alias. |
| tmux | `TMUX` ("internal information", i.e. socket path, pid, session index), `TMUX_PANE` (`%N`, unique for the server's life) | `tmux.1:940-950, 8315-8325` |
| zellij | `ZELLIJ` (set to `0`), `ZELLIJ_SESSION_NAME` (not updated on rename for existing panes), `ZELLIJ_SESSION_ID` (stable), `ZELLIJ_PANE_ID` (terminal pane id) | zellij.dev/documentation/integration.html; cli-actions "A note about pane ids" |
| Rex | `REX_BLOCK` (block id `block:<uuid>`, which also names its session), `REX_SERVER` (server address), `REX_BIN_DIR` (prepended to PATH), `REX_APP` (client app path), `OSC7577_TOKEN` (resume MAC token; never log it), `BROWSER=rex-open` unless already set, `TERM=xterm-rex` when set up | `automate_cli.md` "Command Targets" and "PATH"; `reference_cli.md:264-290, 1726-1745`; `build_program-resume.md:319-347` |

### 2.2 Querying the current pane's cwd and workspace

| Host | Command / API | Returns |
|---|---|---|
| herdr | `herdr pane current [--current]`, `herdr pane get <id>`, or socket `pane.current` / `pane.get` / `pane.list` | `PaneInfo` with `cwd` (pane/workspace cwd) and **`foreground_cwd`** (cwd of the process controlling the PTY), `agent_session`, `terminal_title(_stripped)`. `pane.process_info` gives the shell pid and foreground pgid. (`socket-api.mdx:150-200, 708-725`) |
| tmux | `tmux display-message -p -t "$TMUX_PANE" '#{pane_current_path}'`; `list-panes -F` | Formats `pane_current_path`, `pane_current_command`, `pane_pid` (`tmux.1:7853-7879`) |
| zellij | `zellij action list-panes --json [--all]`; `zellij action current-tab-info --json` | `pane_cwd`, `pane_command`, `tab_id`, geometry, `exit_status` (cli-actions "list-panes") |
| Rex | `rex block inspect --json`; block method `com.superlogical.terminal.pwd` through `rex api call … '{"block_id":…}'` or `rex block call pwd` | `automate_server-api.md` "Block Methods". Lua events `terminal.pwd_changed` / `terminal.process_changed` (`reference_events.md:100-112`) |

### 2.3 Opening a new pane or tab running a command

| Host | Command | Returns new id? |
|---|---|---|
| herdr | `herdr pane split [--current] --direction right\|down [--ratio] [--cwd] [--env K=V] [--no-focus]`, then `herdr pane run <pane> <cmd>`. For agents: `herdr agent start <name> --kind KIND --pane ID [-- args]`, which **requires an idle shell pane** and returns when the agent is ready. Also `workspace create`, `tab create`, `worktree.create`, `layout.apply`. | Yes, `.result.pane.pane_id` (`cli-reference.mdx:207-270, 336-360`). `agent start` kinds: pi, claude, codex, gemini, cursor, devin, agy, cline, omp, mastracode, opencode, copilot, kimi, kiro, droid, amp, grok, hermes, kilo, qodercli, qwen, letta, maki, muse. |
| tmux | `tmux split-window [-h\|-v] -c DIR -P -F '#{pane_id}' -- CMD`; `tmux new-window -c DIR -P -F …` | Yes, with `-P -F`. The `split-window` synopsis has `-P`, `-F format`, `-c start-directory`, `-e environment` (`tmux.1:4296-4312`); `-P` "prints information about the new window" (`tmux.1:3857-3859`) (verified) |
| zellij | `zellij run [--cwd] [--name] [--floating] [--no-focus] [--notify] [--blocking\|--block-until-exit*] -- CMD` (alias of `zellij action new-pane`); `zellij action new-tab` | Yes, "Returns the created pane ID" since 0.44 (cli-actions "new-pane") |
| Rex | `rex split [--split right\|left\|above\|below] [--ratio] [-c DIR] [--label] [--focus=false] [--wait] [--json] -- CMD`; `rex run …` (new window); `rex new` (session) | Yes with `--json`. `--wait` returns the child's exit status (`reference_cli.md:46-117`). |

### 2.4 Reading agent / program status from the host

| Host | Mechanism | Notes |
|---|---|---|
| herdr | `herdr agent list/get/wait/explain`; socket `agent.*`; `events.subscribe` (`pane.agent_status_changed`, `pane.agent_detected`, …); `pane.read --source visible\|recent\|detection` | States are `blocked`, `working`, `done`, `idle`, `unknown`. `agent.wait`/`agent.prompt --wait` are server-side and event-driven (`concepts.mdx`; `socket-api.mdx:99-114, 819-841`). |
| tmux | Formats `pane_program_state`, `pane_program_name`, `pane_program_message`, `pane_program_kind` (from OSC 7501). tmux forwards the active pane's status to the outer terminal. | **In tmux master `CHANGES` "3.8a TO 3.9". The latest tag is 3.8a, so it is not in a release yet** (`CHANGES:79-81`; `tmux.1:5365, 7885-7888`). |
| zellij | Attention Inbox (0.46). `zellij action` mute commands. | Signals: OSC 7501, BEL, OSC 9/777/99, OSC 133/633 exit codes, command-pane exit, long-running commands, quiet output (zellij.dev/documentation/inbox-integrations.html). **Read API (verifier correction):** `zellij action list-panes --json` returns per-pane `attention`, `command_state` and `program_status` fields, and `list-tabs` returns `attention` (zellij.dev/documentation/programmatic-control.html, "Structured Output Reference"; the value shapes are not documented there). `zellij events` (added in 0.46.1) streams session changes as JSON lines, but its 21 event types (`pane_opened`, `pane_exited`, `pane_cwd_changed`, `pane_command_changed`, `tab_focused`, `client_attached`, …) include **no attention or program-status event** (zellij.dev/documentation/zellij-events.html). So inbox state can be polled, not subscribed to. |
| Rex | `rex block call -b <block> program_status` (OSC 7501 records) and `program_resume_records`; events `terminal.program_status_changed` / `_removed` / `terminal.program_resume_changed`; `rex events --json` | Block-method names come from a secondary source (flaviocopes.com/rex); the event names are primary (`reference_events.md:100-112`). |

### 2.5 Reporting status INTO the host

#### OSC 7501 Program Status Protocol (Superlogical spec rev 0.4, 2026-10-10)

`/tmp/rex-docs/build_program-status.md`:

- Syntax: `ESC ] 7501 ; key=value(:key=value)* ST`, where ST is `ESC \` or BEL. Probe with `OSC 7501 ; ? ST` (send `CSI c` after it so the probe never hangs).
- Keys: `state` (required: `idle|working|done|blocked|error|clear`), `id` (path `seg/seg`, segments `[A-Za-z0-9_.+-]{1,32}`, up to 8 deep, ≤ 128 bytes), `kind` (`permission|question|auth`, only for `blocked`), `progress` (0–100), `app`, `title` (base64, ≤ 192 B), `msg` (base64, ≤ 2048 B).
- Each report **replaces** its record. Root and child records coexist ("A program can be idle at its prompt while one of its workers is blocked"). Limit: 256 records per terminal.
- No heartbeat. `working` and `blocked` are dropped on process exit or OSC 133 A. `done` and `error` persist. RIS clears everything.

Who consumes it:

| Consumer | Support | Citation |
|---|---|---|
| Rex | Session-picker indicators, tab-header spinner and blocked symbols, Lua and server events | `build_program-status.md:45-58` |
| herdr 0.9.5 | **Root record only.** Any report with a non-empty `id` is rejected. `idle`, `done` and `error` all become Idle. `app` is mapped only to known agent labels. The parser also ignores `kind`, `progress`, `title` and `msg`, so a blocked reason is not shown. It rejects payloads over about 4 KiB, any key longer than 16 bytes, and an `app` longer than 32 bytes (`src/pane/osc.rs:591-622`, verified). The probe reply advertises `states=idle,working,done,blocked,error:kinds=permission,question,auth`. | `src/pane/osc.rs:590-625`; `src/pane/terminal.rs:47`; `src/detect/mod.rs:22-27,195-220` |
| zellij 0.46 | Inbox shows "exactly what the program reports". The doc lists `id` "Reports several tasks at once". `host_status true` forwards the neediest pane's status to an outer OSC-7501 terminal. | inbox-integrations.html |
| tmux | master only, as format variables (see 2.4) | `CHANGES:79-81` |
| Agents that already emit it | Claude Code ≥ 2.1.295, Codex ≥ 0.163.0, Pi ≥ 1.1.0, OpenCode ≥ 2.1.0, Copilot CLI ≥ 1.0.106, Qwen Code, Droid, goose, Crush, Kimi (opt-in inside muxes), Antigravity CLI ≥ 1.4.0 (`AGY_CLI_OSC7501=off`), Amp, Kiro. Gemini CLI does **not** yet emit it (gemini-cli#29710). | zellij inbox-integrations.html (checked 2026-11-09) |
| Libraries | Rust, Go, Python (`osc7501`), Node (OpenTUI 0.6.3), Swift | same page. crates.io has `osc7501` 0.1.0 ("A WIP implementation", 2026-10-09); whether zellij means it is **UNVERIFIED** |

#### OSC 7577 Program Resume Protocol (Rex)

`/tmp/rex-docs/build_program-resume.md`:

- Format: `OSC 7577 ; pid=…:time=…:argv=<b64>,<b64>…[:cwd=<b64>]:mac=<sha256 hex> ST`, or `clear=1` instead of `argv`.
- `mac` is the SHA-256 of the body plus a token that the terminal passes in the **`OSC7577_TOKEN`** environment variable. Feature detection is the presence of that variable.
- `argv[0]` is a bare command name or an absolute path. No environment variables can be sent.
- The terminal decides trust. In Rex this is resume rules; the saved command is stored in plain text (`features_session-restore.md` "Where State Is Kept").

#### herdr's own reporting API (not an OSC sequence)

Source: `add-herdr-support.mdx`, `socket-api.mdx:656-725`, `integrations.mdx` "Custom status labels".

- `herdr pane report-agent <pane> --source S --agent NAME --state idle|working|blocked [--message] [--seq N] [--agent-session-id ID] [-- resume argv…]`. The socket form is `pane.report_agent` with `resume_argv`.
- `pane report-agent-session` / `pane.report_agent_session` reports only the session.
- `pane release-agent` / `pane.release_agent` gives up the pane.
- `pane report-metadata` sets display-only `--title`, `--display-agent`, `--token k=v`, `--state-label`, `--ttl-ms`. There is a workspace-level `workspace.report_metadata` with `$token` sidebar rows.
- `resume_argv` rules: first element is a bare command on PATH, ≤ 64 args, ≤ 8 KiB, no apostrophes. The source must hold the pane first or the call returns `resume_not_accepted`. Needs herdr ≥ 0.9.2.
- `--seq` must increase monotonically per source.
- If the reporter exits without releasing, herdr clears the agent "once the pane is back at its idle shell prompt".

### 2.6 What `herdr integration install claude` installs, and how herdr detects agent state

| Item | Fact | Citation |
|---|---|---|
| Files | Writes `~/.claude/hooks/herdr-agent-state.sh` (or under `$CLAUDE_CONFIG_DIR`) and adds a **`SessionStart`** hook entry to `settings.json`. Matcher: `^(startup\|resume\|clear\|compact\|fork)$`. The config dir must already exist. | `integrations.mdx` "Claude Code"; `src/integration/claude_settings.rs:17-19` |
| Script | `HERDR_INTEGRATION_VERSION=11`. Exits unless `HERDR_ENV=1`, `HERDR_SOCKET_PATH` and `HERDR_PANE_ID` are set and `python3` exists. Skips subagents (`agent_id`) and Cursor. Sends one NDJSON `pane.report_agent_session` (`source: "herdr:claude"`, `agent_session_id`, `agent_session_path` = transcript path, `session_start_source`, `seq = time_ns`) over the Unix socket with a 0.5 s timeout. | `src/integration/assets/claude/herdr-agent-state.sh` |
| What it does *not* do | **Session identity only. Claude state comes from screen-manifest detection.** Older hook entries (PreToolUse, PostToolUse, Stop, PermissionRequest, …) are actively removed on reinstall. | `integrations.mdx`; `claude_settings.rs:21-60` (`HOOK_REMOVALS`) |
| Resume | After a server restart herdr runs `claude --resume <id>` (minimum integration version 6) | `session-state.mdx` table |
| State detection | Herdr finds the agent's process in the pane (foreground process group). It then matches TOML **detection manifests** against the live bottom of the screen and the OSC title. Examples: `osc_title_working` matches braille/half-circle spinners; `live_turn_working` matches "esc to interrupt". | `agents.mdx` "How status works", "Detection manifests"; `src/detect/manifests/claude.toml` |
| Manifest updates | Manifests are updated remotely from herdr.dev (`[update] manifest_check`). Local overrides live in `~/.config/herdr/agent-detection/<agent>.toml`. Debug with `herdr agent explain`. | `agents.mdx` |
| Reporting integrations | Pi, OMP, Kimi, OpenCode, Kilo and MastraCode report state themselves. When an integration reports, it overrides the screen. | `integrations.mdx` "How Herdr uses integrations" |
| Wrapped processes | `HERDR_AGENT=<agent>` on a sandbox wrapper chooses the manifest. `HERDR_PROCESS_DETECTION=child-groups` is an opt-in fallback. | `agents.mdx` "VMs and sandbox wrappers" |

### 2.7 herdr plugin manifest (`herdr-plugin.toml`) capabilities

Source: `plugins.mdx`.

| Field | Meaning |
|---|---|
| `id`, `name`, `version`, `min_herdr_version` (required); `description`; `platforms` | Package metadata |
| `[[build]] command=[…]` | Runs during GitHub `plugin install`, after a preview and confirmation. Gets no runtime env. |
| `[[startup]]` | One-shot command after session restore and on handoff. Not a supervised daemon. |
| `[[actions]] id,title,contexts,command` | Invoked from the UI, keybindings (`[[keys.command]] type="plugin_action"`) or `plugin.action.invoke` |
| `[[events]] on="worktree.created" …` | Event hooks. Gets `HERDR_PLUGIN_EVENT_JSON`. |
| `[[panes]] id,title,placement=overlay\|popup\|split\|tab\|zoomed,width,height,command` | Plugin terminal panes. A popup is a singleton with no pane ID. |
| `[[link_handlers]] pattern,action` | Ctrl-click on URLs is routed to an action |
| Runtime env | `HERDR_SOCKET_PATH`, `HERDR_BIN_PATH`, `HERDR_ENV=1`, `HERDR_PLUGIN_ID/ROOT/CONFIG_DIR/STATE_DIR/CONTEXT_JSON`, `HERDR_WORKSPACE_ID/TAB_ID/PANE_ID` |
| Limits | "There is no separate plugin SDK … The entire Herdr CLI is the plugin API". No runtime action registration and **no native non-terminal plugin UI in v1**. No storage API. No sandbox. |

---

## 3. A headless agent run by our server, and per-thread status from one TUI pane

| Question | herdr | Rex | zellij | tmux |
|---|---|---|---|---|
| Does an agent with no pane appear? | **No.** An herdr "agent is a process Herdr recognizes inside a pane". `agent.start` needs an existing idle shell pane. Agents are pane occupants (`concepts.mdx` "Agent"; `cli-reference.mdx` `agent start`). Nothing appears without a pane. | **No.** Status is attached to a block (terminal). The Rex server model is session → window → block, and "Today a block is always a terminal" (`what-is-rex.md`). | No. The inbox watches panes. | No. Formats are per pane. |
| Can a pane running our TUI report one status? | Yes. OSC 7501 root record, or `pane.report_agent` with a custom `--agent` name, plus `resume_argv` so herdr restarts our TUI on that thread after a restart. | Yes. OSC 7501 root record, plus OSC 7577 to resume (needs a Rex trust rule). | Yes (OSC 7501) | master only |
| Can that pane report **per-thread** status? | **No.** One semantic state per pane. OSC 7501 child `id`s are rejected (`src/pane/osc.rs` `"id" if !value.is_empty() => return None`). The workaround within herdr's model is display-only `report-metadata` tokens or state labels, or **one pane per thread** (each pane runs e.g. a thread-attached view of our TUI and reports its own state). | **Spec yes.** Child records `id=thread/<id>` coexist with the root (`build_program-status.md` "Records and ids"). Whether Rex's UI renders child records individually is **UNVERIFIED**; the spec says terminals "MAY use it for grouping" and the documented Rex UI is the session picker plus tab headers. | Docs list `id` for "several tasks at once". How the inbox displays them is **UNVERIFIED**. | Formats expose a single state per pane (UNVERIFIED whether child ids are kept) |
| Pushing status from outside the pane (e.g. from our server) | Possible with `pane.report_agent` over `HERDR_SOCKET_PATH`, but only targeting an existing pane id | Lua or server API `block.event` "Deliver an external event to a block" (`reference_api.md:40-62`). Semantics vs program status are **UNVERIFIED**. | Not found | `tmux set -p @var` user options (standard tmux; not re-checked) |

---

## 4. Rust building blocks, and terminal rendering in Tauri

### 4.1 Crates

Data from the crates.io API, 2026-12-14.

| Crate | Latest | License | Updated | Role | Can it serialize state for a reattach snapshot? | Notes |
|---|---|---|---|---|---|---|
| `portable-pty` | 0.9.0 | MIT | 2025-02-11 | Cross-platform PTY spawn (Unix and ConPTY); part of the wezterm repo | n/a | herdr vendors it with a ConPTY-loading patch (`herdr/vendor/portable-pty.patches.md`). Used by `tui-term` as an optional dependency. |
| `pty-process` | 0.5.4 | MIT | 2026-10-19 | Unix PTY spawn, tokio-friendly | n/a | Same author as `vt100` |
| `alacritty_terminal` | 0.26.0 | Apache-2.0 | 2026-04-06 | Full emulator (`Term`, grid, damage tracking, `renderable_content`) | **No VT serializer.** You walk the grid or cells yourself. The method list on docs.rs shows `damage`, `grid`, `renderable_content`, and no formatter. | Mature, used by Zed's terminal |
| `vt100` | 0.18.1 | MIT | 2026-10-19 | Parser plus screen model | **Yes:** `Screen::contents_formatted`, `contents_diff`, `state_formatted`, `state_diff`, `rows_diff`, `input_mode_formatted` (docs.rs method list) | Forks: `shpool_vt100` 0.1.3 (used by shpool), `vt100-ctt` |
| `libghostty-vt` (+ `-sys`) | 0.2.2 | MIT OR Apache-2.0 | 2026-09-28 | Safe bindings to Ghostty's VT library: `Terminal`, `RenderState`, `KeyEncoder`, `MouseEncoder`, `fmt::Formatter` (plain/VT/HTML) | **Yes** (`fmt` module: "Format terminal content as plain text, VT sequences, or HTML") | **Published 0.2.2 (verifier correction):** `rust-version` 1.90, and `libghostty-vt-sys` 0.2.2 has `default = ["vendored"]`, so the crates.io release builds the vendored sources with Zig by default (`pkg-config` and `link-dynamic` are opt-in features). The repo README on `main` describes a newer, unreleased setup: MSRV 1.96, and by default it probes an installed `libghostty-vt-static` through pkg-config, with `vendored` (Zig 0.17.x) opt-in. Wasm targets `wasm32-unknown-unknown` / `wasm64` are supported; iOS vendored builds exist (`uzaaft/libghostty-rs` README). |
| `ghostty-vt` | 0.9.0+ghostty-vt.1.0.1 | Apache-2.0 | 2026-11-14 | Another safe binding (repo `prabirshrestha/gpui-cn`) | Probably, through the same C ABI (UNVERIFIED) | herdr has its own unpublished `crates/ghostty-vt` that builds the vendored libghostty-vt with Zig (`herdr/crates/ghostty-vt/build.rs`). The vendored source commit is `44f2a44d` ("libghostty-vt-1.3.2-HEAD"). |
| `tui-term` | 0.3.4 | MIT | 2026-04-07 | ratatui `PseudoTerminal` widget. Normal dependencies `ratatui-core`/`ratatui-widgets`; **`vt100` and `portable-pty` optional**. An `unstable` feature adds a "Controller". | via vt100 | Renders a `Screen` implementation. Backends other than vt100 are UNVERIFIED. |
| `termwiz` | 0.23.3 | MIT | 2025-03-20 | wezterm's terminal toolkit: escape parsing, surfaces with change diffs, input decoding | `Surface` change-diffing (UNVERIFIED API detail) | wezterm's `mux`, `codec` and `wezterm-term` are **not published on crates.io** (`wezterm-term` and wezterm `mux` lookups returned not found; `mux` 0.1.1 on crates.io is an unrelated 2016 crate) |
| `avt` | 0.21.0 | Apache-2.0 | 2026-11-17 | asciinema's virtual terminal | UNVERIFIED | |
| `vte` | 0.15.0 | Apache-2.0 OR MIT | 2025-02-02 | Parser only (alacritty) | n/a | |
| `ratatui` | 0.30.2 | MIT | 2026-06-19 | TUI framework | | |
| `russh` | 0.66.1 | Apache-2.0 | 2026-12-05 | Pure-Rust SSH client and server | | Relevant to SSH transport. `wezterm-ssh` 0.4.0 (2022) is stale. |
| `tauri` | 2.13.1 (latest stable, published 2026-12-12); **3.0.0-alpha.7** published 2026-12-13 (crates.io `newest_version`; alphas since at least 2026-10) | Apache-2.0 OR MIT | 2026-12-13 | Desktop and mobile shell | | `tauri-plugin-pty` 0.3.1 (MIT, 2026-07-08) spawns a *local* PTY |

### 4.2 Who uses which emulator

| Project | Emulator | Where it emulates |
|---|---|---|
| T3 web/Android | libghostty-vt (wasm on web, native on Android) | client |
| herdr | libghostty-vt (vendored, Zig build) | server |
| zmx | libghostty-vt (Zig package, ghostty `53e5514`) | daemon, snapshots only |
| shpool | `shpool_vt100` | daemon, snapshots only |
| OpenTUI `EmbeddedTerminalRenderable` | libghostty-vt, statically linked | client (prior research `research/03-opentui-capabilities.md` §5) |
| VS Code | `@xterm/headless` + serialize (server); xterm.js (client) | both |
| WezTerm | `wezterm-term` | server (mux) |
| mosh | its own emulator | both (SSP) |
| Rex | libghostty | server and clients (the "server keeps screen" statement is primary; the server's implementation language is not stated in primary docs. "Go" comes only from secondary sources and is **UNVERIFIED**.) |

### 4.3 Rendering terminals in a Tauri app (desktop and mobile webviews)

| Option | Facts | Citation |
|---|---|---|
| **xterm.js** `@xterm/xterm` 6.0.0 (MIT, 2025-12-22) | Standard browser terminal. Headless sibling `@xterm/headless` 6.0.0 and `@xterm/addon-serialize` 0.14.0 can produce server-side snapshots in JS. | npm registry |
| **ghostty-web** 0.4.0 (MIT, coder/ghostty-web, 2025-12-09) | "Aims to be API-compatible with the xterm.js API". Bundles a wasm-compiled Ghostty parser (~400 KB). Builds Ghostty from a patched submodule. No tagged release on GitHub at fetch time. | github.com/coder/ghostty-web; npm |
| **restty** 0.3.2 (MIT, 2026-12-09) | "Browser terminal rendering library powered by WASM, WebGPU/WebGL2" | npm (not evaluated further) |
| **libghostty-vt via Rust → wasm** | `libghostty-vt` supports `wasm32-unknown-unknown`. A browser example exists (`example/wasm_rs`). This is how T3 does it (C ABI + Canvas 2D, its own adapter). | libghostty-rs README; T3 `apps/web/src/terminal/ghostty/README.md` |
| **Server → webview streaming** | Tauri v2 recommends `tauri::ipc::Channel` for "child process output" and ordered, high-throughput data. Events are "not designed for low latency or high throughput". | v2.tauri.app/develop/calling-frontend/ |
| **Native (non-webview) in Tauri** | No first-party native terminal view was found. Rendering cells with a native GPU view on iOS/Android would mean leaving the webview (UNVERIFIED feasibility). | — |

---

## 5. Open items / UNVERIFIED list

- Rex `rex.data.terminal.v1` wire format (raw bytes vs snapshot/diff) and Rex server implementation language.
- Rex UI rendering of OSC 7501 child records.
- zellij 0.46 exact per-tab sizing algorithm, whether PR #5715 merged, and the value shapes of the `attention`/`program_status` fields in `list-panes --json`.
- tmux handling of OSC 7501 child `id`s, and the 3.9 release date (only on master as of 2026-12-14).
- WezTerm mux policy for several clients with different sizes.
- VS Code multi-window size ownership.
- dtach multi-client resize precedence.
- `tui-term` support for non-vt100 backends; `termwiz` Surface diff API specifics.
- How herdr labels an OSC 7501 reporter whose `app` is not a known agent (e.g. our TUI). The code maps unknown `app` to `None` (`src/pane/osc.rs`); the resulting sidebar label was not traced.
- Which Rust OSC 7501 library zellij means. crates.io has `osc7501` 0.1.0 (MIT, 2026-10-09, "A WIP implementation of osc7501", 13 downloads, no repository field). Whether that is the library zellij refers to is UNVERIFIED.

---

## Verification (adversarial pass, 2026-12-14)

Sources re-read: the local clones under `/tmp/mux-src/`, `/tmp/rex-docs/`, and the T3 `v0.1.16` checkout. Remote sources: the crates.io API, the GitHub API, and the zellij documentation pages (fetched again).

### Claims checked

| # | Claim | Result |
|---|---|---|
| 1 | T3 scrollback is 5,000 lines and 8 MiB; delta ring 4096; default open size 120×30; 128 retained inactive sessions; subprocess poll 1 s to 60 s (`Manager.ts:113-139`) | Confirmed (all constants at `Manager.ts:113-139`) |
| 2 | T3 output backpressure is 8 chunks / 64 KiB (`OutputProtocol.ts:17-18`) | Confirmed |
| 3 | T3 sizes a terminal to the smallest attached viewer per axis; a caller's own size applies only when no viewer has reported one (`Manager.ts:2624-2647`) | Confirmed (`sharedViewerGrid`/`withSharedGrid`) |
| 4 | T3 terminal RPC names (`rpc.ts:595-601`) and `subscribeTerminalMetadata` | Confirmed (`rpc.ts:595-601,781`) |
| 5 | T3 limits: write ≤ 65,536 units, cols ≤ 1000, rows ≤ 500, 512 KiB delta cap, `terminalLogsDir = logs/terminals` | Confirmed (`terminal.ts:6,222,225,288`; `config.ts:178`) |
| 6 | The T3 web renderer is libghostty-vt wasm + Canvas 2D, "intentionally not an xterm compatibility layer", pinned at `573c4a21…` | Confirmed (`apps/web/src/terminal/ghostty/README.md`; `native/libghostty-vt/VERSION`) |
| 7 | herdr 0.9.5: `PROTOCOL_VERSION = 22`, 2 MB / 32 MB frames, `SemanticFrame`/`TerminalAnsi`, vendored `portable-pty =0.9.0` | Confirmed (`wire.rs:19-48`; `Cargo.toml:3,39,58`; HEAD `fc0f99a` 2026-12-05) |
| 8 | herdr multi-client sizing: the last client to focus, select or interact with a shared tab controls its pane sizes | Confirmed (`concepts.mdx:73`) |
| 9 | herdr OSC 7501: child `id` rejected; idle/done/error → Idle; probe reply string | Confirmed (`osc.rs:591-622`; `terminal.rs:47`). Added that `kind`/`msg` are ignored, plus the size limits |
| 10 | herdr Claude integration: `HERDR_INTEGRATION_VERSION=11`, SessionStart matcher, `source "herdr:claude"`, `seq = time_ns`, 0.5 s timeout, `HOOK_REMOVALS` of older hooks | Confirmed (`herdr-agent-state.sh:6,23,32,56,60,82,90`; `claude_settings.rs:17-60`) |
| 11 | herdr `agent start` needs an idle shell pane; the 24 listed kinds | Confirmed (`cli-reference.mdx:350-357`) |
| 12 | herdr `resume_argv` rules: ≤ 64 args, ≤ 8 KiB, no apostrophes, `resume_not_accepted`, needs ≥ 0.9.2 | Confirmed (`add-herdr-support.mdx:72-95`; `socket-api.mdx:692`). Precise wording: the first element must be "a plain command name, not a path" |
| 13 | herdr observer is dropped after 30 s stalled | Confirmed, with nuance: Linux/macOS only, when a socket write makes no progress for 30 s; quiet panes do not trigger it (`cli-reference.mdx:397-404`) |
| 14 | tmux `window-size` default is `latest` | Confirmed (`options-table.c:2049-2058`) |
| 15 | tmux OSC 7501 formats exist only in master "3.8a TO 3.9"; latest tag 3.8a | Confirmed (`CHANGES:1,79-81`; `tmux.1:7885-7888`; `git ls-remote` tags top out at `3.8a`) |
| 16 | tmux `split-window -P -F` (was UNVERIFIED) | **Now verified** (`tmux.1:4296-4312`) |
| 17 | zellij: no CLI/JSON read API for inbox state | **Wrong.** `list-panes --json` exposes `attention`, `command_state`, `program_status`. Corrected in §2.4 |
| 18 | zellij env: `ZELLIJ=0`, `ZELLIJ_SESSION_NAME` not updated on rename, stable `ZELLIJ_SESSION_ID` | Confirmed (`zellijdocs/integration.html`) |
| 19 | zmx leader model; terminal replies don't make a client leader; the oldest client takes over; `TerminalFormatter .emit = .vt` | Confirmed (`loop.zig:653-655,743`; `terminal.zig:26-32,173`) |
| 20 | sshx keeps 2 MiB per shell; `Subscribe(Sid, u64)`, `Move(Sid, Option<WsWinsize>)` | Confirmed (`session.rs:26`; `web/protocol.rs:90,94`) |
| 21 | shpool is single-client and has an in-memory `shpool_vt100` render | Confirmed (README; the single-client sentence is at `README.md:366`, cite fixed) |
| 22 | Rex: block follows its owner; claim `take`/`request`; `data.connect` → `/api/data`, `rex.data.terminal.v1`; "Today a block is always a terminal"; OSC 7501 rev 0.4 dated 2026-10-10, 256 records, `id` ≤ 128 B / 32 per segment / 8 deep, `msg` ≤ 2048 decoded | All confirmed (`reference_api.md:414-427,1475` and the claim-mode table; `what-is-rex.md:80`; `build_program-status.md:229-233,313-320`) |
| 23 | Crates: `portable-pty` 0.9.0, `vt100` 0.18.1, `alacritty_terminal` 0.26.0, `tui-term` 0.3.4, `ghostty-vt` 0.9.0+…, `russh` 0.66.1, `tauri-plugin-pty` 0.3.1, `avt` 0.21.0, `vte` 0.15.0, `ratatui` 0.30.2, `wezterm-term` not on crates.io | Confirmed |
| 24 | `libghostty-vt` MSRV 1.96, pkg-config by default | **Wrong for the published crate.** 0.2.2 has MSRV 1.90 and its `-sys` crate defaults to `vendored` (Zig). The README describes unreleased `main`. Corrected |
| 25 | `tauri` latest 2.13.1 (2026-12-13) | Partly wrong. 2.13.1 is the latest *stable* (published 2026-12-12). **3.0.0-alpha.7** was published 2026-12-13. Corrected |

### Corrections made in place

1. §2.3 tmux: removed "UNVERIFIED wording" and cited the man page.
2. §2.4 zellij: replaced "no read API found" with the `list-panes --json` `attention`/`command_state`/`program_status` fields. Noted that `zellij events` (0.46.1) has no attention events.
3. §2.5 herdr consumer row: herdr ignores `kind`/`progress`/`title`/`msg`, and the parser has size limits.
4. §4.1 `libghostty-vt`: corrected MSRV and default build mode for the published 0.2.2, and separated them from the unreleased README.
5. §4.1 `tauri`: added the Tauri 3 alpha line.
6. §2.5 libraries and §5: named the crates.io `osc7501` 0.1.0 candidate (WIP, 13 downloads).
7. §1.1 shpool cite line fixed.

### Residual doubts

- The value shapes of zellij `attention`/`program_status` JSON fields, and whether `program_status` keeps OSC 7501 child `id` records.
- Not re-checked: VS Code `persistentSessionScrollback` default (100), WezTerm mux deltas (deepwiki is secondary), the mosh paper description, abduco/dtach flags, and `ghostty-web` details.
- Whether Tauri 3 changes `ipc::Channel` or the mobile story (not checked).
- The Rex server implementation language remains UNVERIFIED (secondary sources only).

### Missing areas (briefly filled)

- **Reading a pane's rendered content from outside, per multiplexer.** This matters if our server or TUI must observe an agent running in a host pane:
  - herdr: `terminal session observe` gives NDJSON `terminal.frame` records with base64 ANSI and several read-only observers (`cli-reference.mdx:397-404`). It also has `pane.read --source visible|recent|detection`.
  - zellij: **`zellij subscribe --pane-id … --format json`** streams NDJSON `pane_update` events (`viewport[]`, `scrollback[]`) and `pane_closed`; `--ansi` keeps styling (zellij.dev/documentation/programmatic-control.html). `zellij events --pane-id/--tab-id/--type …` gives a structural change stream (0.46.1).
  - tmux: control mode `-C` streams `%output` (§1.1), and `capture-pane` takes a snapshot (standard; not re-checked).
  - Rex: `rex capture` (text/HTML/VT) plus the `data.connect` WebSocket (§1.1).
- **Session/handoff portability (not covered).** None of herdr, zellij, tmux or Rex can migrate a live PTY to another host. Only herdr's same-host `--handoff` moves PTYs between server processes (§1.3). Remote use in all of them is "run the mux on the remote host and attach over SSH or the web".
