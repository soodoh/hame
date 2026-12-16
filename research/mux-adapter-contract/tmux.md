# tmux 3.8a, tmux-resurrect and tmux-continuum: verified facts for hame

I checked every claim again against fresh clones in `/tmp/hame-mux-verify-tmux/`. Nothing was built or run.

**Sources:**
- tmux tag 3.8a: commit f07aba2f, in `/tmp/hame-mux-verify-tmux/tmux-3.8a`.
- tmux master: commit 61b92c7c (2026-12-15), in `/tmp/hame-mux-verify-tmux/tmux`.
- tmux-resurrect: commit cff343c, in `/tmp/hame-mux-verify-tmux/tmux-resurrect`.
- tmux-continuum: commit 0698e8f, in `/tmp/hame-mux-verify-tmux/tmux-continuum`.

Unless I name another tree, citations refer to the 3.8a tree.

## 1. Focusing pane %N from an outside process

**Finding the server: CONFIRMED.**
- If `-S`/`-L` is not given, tmux uses `$TMUX` up to the first comma as the socket path (tmux.c:556-566).
- `$TMUX` has the form `socket,serverPID,sessionID` (environ.c:282).

**`switch-client -c <client> -t %N` does the whole job: CONFIRMED.**
- A `-t` value containing `:`, `.` or `%` (or equal to `=`) is treated as a pane target, with flags 0 (cmd-switch-client.c:68-71; tmux.1:1730-1740).
- tmux then makes that pane active (cmd-switch-client.c:140-152) and calls `session_set_current` (cmd-switch-client.c:153-156). If `-E` is not given, it updates the session environment from the client (cmd-switch-client.c:159-160). Finally it calls `server_client_set_session` (cmd-switch-client.c:162).
- `-Z` keeps the window zoomed if it was zoomed (tmux.1, the `-Z` paragraph just after 1742).
- If the command has no client, which happens when it runs from a hook or a config file, it does nothing and returns success (cmd-switch-client.c:137-138).

**`select-window` and `select-pane`: CONFIRMED.**
- `select-pane` only calls `window_set_active_pane`. It never calls `session_set_current` or `session_select` (cmd-select-pane.c:141, 283; tmux.1:4019-4028).
- `select-window` calls `session_select` (cmd-select-window.c:139).
- Neither command needs a client, and the change is visible to every client attached to that session.

**How %N is resolved to a session: CONFIRMED.**
- `%N` is always parsed as a pane, whatever kind of target the command expects (cmd-find.c:1101-1102).
- The pane is looked up with `window_pane_find_by_id_str`, then `cmd_find_best_session_with_window` (cmd-find.c:518-526, 192-218).
- Among the sessions that contain the window, the valid one with the newest `activity_time` wins (cmd-find.c:134-188).
- Inside that session, tmux uses the current winlink if it shows the window, otherwise the first winlink that does (cmd-find.c:220-245).

**Which client is used when `-c` is omitted: CONFIRMED** (cmd_find_current_client, cmd-find.c:1278-1305).
- The command client is not attached, so tmux runs `cmd_find_inside_pane` (cmd-find.c:80-101). It first matches the client's tty against the panes' ttys, then falls back to the `TMUX_PANE` value in the client's environment.
- The CLI sends its whole environment to the server (client.c:480-485).
- If a pane is found, tmux takes the best session containing that pane's window, then the best client of that session. Otherwise it takes the best session overall, then its best client.
- `cmd_find_best_client` (cmd-find.c:113-131):
  - If the session has no attached clients, it takes the newest client of any session.
  - It skips only clients with no session. Control-mode clients are not skipped; nor, by the code, are suspended or exiting clients.
- **Consequence for stead:** a stead started from a pane inherits that pane's `TMUX_PANE`, and possibly its tty as stdin. Default targeting therefore leans towards that pane's session. Always pass `-c`.

**`-c` matching: CONFIRMED.**
- `-c` matches the client name, the tty path, or the tty path without `/dev/`. A single trailing `:` is trimmed. Only clients with a session are considered (cmd-find.c:1309-1349).
- To list clients: `list-clients -F/-f/-t` (args `F:f:O:rt:`, cmd-list-clients.c:44; tmux.1:1241). The formats `client_activity`, `client_control_mode`, `client_name`, `client_session` and `client_tty` are at tmux.1:7310-7329.

**When the pane is in another session: CONFIRMED.** Only client X moves.

**When no client is attached: CONFIRMED.**
- Without `-c`: "no current client" (cmd-find.c:1302).
- With `-c`: "can't find client: X" (cmd-find.c:1344).
- Both are raised from the `CMD_CLIENT_CFLAG` check (cmd-queue.c:640-645). `cmdq_error` sets the client's exit status to 1 (cmd-queue.c:917).
- `select-window` and `select-pane` still succeed.

## 2. Creating a window or split without stealing focus

**New window in a chosen session:**
```
tmux -S <sock> new-window -d -P -F '#{pane_id}' -t '$S:' -c DIR -e K=V [-n name] -- prog arg...
```
CONFIRMED:
- Flags: args `abc:de:EF:kn:PSt:` (cmd-new-window.c:40-42).
- An empty window name means the next unused index (tmux.1:835-837). Spawn then takes the first free index at or above `base-index` (spawn.c:185-187).
- `-a`/`-b` call `winlink_shuffle_up` (cmd-new-window.c:128-133).
- `-e` may be repeated (cmd-new-window.c:144-148).
- `-d` sets `SPAWN_DETACHED`, so `session_select` is skipped (cmd-new-window.c:155-156; spawn.c:229-230).
  - Exception: `-k` replacing the session's current window clears detached (spawn.c:176-179).
- `-P -F` prints the format (cmd-new-window.c:172-177).
- `-c` is format-expanded (spawn.c:290-294).
- With more than one argument, tmux uses `execvp` and no shell. With exactly one argument, it runs `$SHELL -c` (spawn.c:549-569; tmux.1:1005-1012).

**Split next to a given pane:**
```
tmux -S <sock> split-window -d -t %N [-h|-v] [-b] [-l size] -P -F '#{pane_id}' -c DIR -e K=V [-T title] -- prog arg...
```
CONFIRMED:
- `split-window` args are `bB:c:de:EfF:hIkl:m:p:PR:s:S:t:T:vWZ` (cmd-split-window.c:62).
- `-d` sets `SPAWN_DETACHED` (cmd-split-window.c:138-139). The new pane is made active only if not detached or the window has no active pane (spawn.c:606-611).
- `-P` output: cmd-split-window.c:301-306.
- 3.8a also has `new-pane` (alias `newp`) for floating panes (cmd-split-window.c:39-55; tmux.1:3663ff).

**Pane environment order: CONFIRMED, with an addition.**
- The order is: global environment, session environment, `TERM`, `TERM_PROGRAM`, `TERM_PROGRAM_VERSION`, `COLORTERM`, `TMUX` (environ.c:255-283), then `-e` (spawn.c:409-410), then `TMUX_PANE` (spawn.c:411).
- So `-e` can override `TERM` and `TMUX` but not `TMUX_PANE`.
- **Addition:** next, for a command client that is not attached (an external `tmux` call), `PATH` is overwritten from the caller's own environment (spawn.c:418-422). So `-e PATH=...` has no effect when the caller has `PATH` set.

## 3. Checking that TMUX and TMUX_PANE are still live

**Cheapest check: CORRECTED.**
- `display-message`'s target is `CMD_FIND_CANFAIL` (cmd-display-message.c:46), and CANFAIL also means quiet (cmd-find.c:954-955, 1249-1250). So `display -p -t %N ...` with a missing pane prints no error, expands formats against an empty target, and **exits 0**.
- Reliable options:
  - **Exit status:** `tmux -S <sock> has-session -t %N`. `%N` is always parsed as a pane (cmd-find.c:1101-1102), has-session's target flags are 0 (cmd-new-session.c:60), and its exec always succeeds once the target resolves (cmd-new-session.c:89-92). A missing pane gives "can't find pane: %N" (cmd-find.c:1272) and exit 1.
  - **Output check:** `display -p -t %N '#{pid} #{pane_id} #{pane_dead}'`, then compare the printed `pane_id` with `%N`. An empty value means the pane is gone.

**No server: CONFIRMED.**
- With ECONNREFUSED (stale socket file): "no server running on <path>". Otherwise, for example ENOENT: "error connecting to <path> (...)". Exit 1 in both cases (client.c:289-297).
- Only `CMD_STARTSERVER` commands start a server (client.c:264-265). **CORRECTED:** those commands are new-session, attach-session, **start-server** (cmd-kill-server.c:50 is the start-server entry, not kill-server), list-commands and list-keys.

**Catching a server restart: CONFIRMED.**
- `#{pid}` is the server PID (tmux.1:7485). Compare it with field 2 of `$TMUX`.
- Pane ids come from the per-server counter `next_window_pane_id` (window.c:60), so `%N` can be reused after a restart.
- `#{pane_dead}`: tmux.1:7437.
- The wire protocol is internal: `PROTOCOL_VERSION` 8 (tmux-protocol.h:23).

**When a pane starts another multiplexer: CORRECTED and made more precise.**
- `server_client_check_nested` refuses only when `TMUX` is non-empty and the client's tty is a pane **of the server it connected to** (server-client.c:213-228).
- That refusal applies only to `attach-session` (cmd-attach-session.c:74-76) and to a new-session that is not detached, not a control client and has a tty (cmd-new-session.c:191-197).
- In practice:
  - A bare `tmux` inside a pane connects to the outer server through `$TMUX` and is refused.
  - `tmux -L other` or `TMUX= tmux` starts a real nested server.
  - `new-session -d` is never refused.
- An inner server copies its starting environment, including the outer `TMUX`/`TMUX_PANE`, into its global environment (tmux.c:418-420). It then overwrites `TMUX` (environ.c:282) and `TMUX_PANE` (spawn.c:411) for each of its panes.
- `TMUX` is not in the default `update-environment` list (options-table.c:1210-1217).
- Non-tmux multiplexers: UNVERIFIED.

## 4. Per-pane metadata

**User options: CONFIRMED.**
- Set with `set -p -t %N @hame_addr v` (set-option at tmux.1:4644ff; `-p` sets a pane option).
- A format may name an option directly (tmux.1:6776-6778).
- Lookup order (format.c:4624-4634): global server options, pane options, window options, global window options, session options, global session options.
- A server-level `@hame_addr` therefore shadows every pane's value, and a window-level one is inherited by the window's panes.

**Finding a pane by option: CONFIRMED.**
- `list-panes -a -F '#{pane_id}' -f '#{==:#{@hame_addr},X}'` (args `aF:f:O:rst:`, cmd-list-panes.c:41; tmux.1:3395-3423; `#{==:` example at tmux.1:6848).
- `kill-pane` (`af:t:`), `kill-session` (`aCgf:t:`) and `list-clients` (`F:f:O:rt:`) also take `-f`.

**Titles: CONFIRMED, with an addition.**
- `select-pane -T` is **format-expanded** (`format_single_from_target`, cmd-select-pane.c:258), so a literal `#` must be escaped.
- `-T` and `split-window -T` fire `pane-title-changed` (cmd-select-pane.c:266; cmd-split-window.c:273), and OSC 0/2 fire it too (input.c:808). The payload includes `hook_new_title`.
- `allow-set-title` is a window/pane flag, on by default (options-table.c:1291-1297; tmux.1:6305). OSC titles from programs are gated on it (input.c:2726).

**Hooks: CONFIRMED, with additions.**
- `pane-died`, `pane-exited` and `pane-title-changed` are `OPTIONS_TABLE_PANE_HOOK`, with window and pane scope (options-table.c:256-264, 2008, 2011, 2038).
- Hooks are looked up when the event fires: session options first, then pane, then window (hooks.c:122-136). Their commands are queued and run later (hooks.c:76-77).
- `pane-died` fires when `remain-on-exit` keeps the pane (server-fn.c:401). `pane-exited` fires before the pane is removed (server-fn.c:424).
  - The payload holds `pane` and `window` (the pane is reference-counted, so `#{hook_pane}` still resolves), `exit_status` or `exit_signal`, and `exit_success`. These become `hook_*` formats (server-fn.c:35-56; hooks.c:213; events-payload.c:484-503).
  - Of these names, only `hook_pane` and `hook_window` are documented (tmux.1:7370, 7374).
- **Addition:** `server_destroy_pane` is the only place that fires these hooks (server-fn.c:401, 424). Dismissing a `remain-on-exit` 3/4 pane calls it with `notify=0`, so no hook fires (server-client.c:1429).
- `kill-pane` uses `server_kill_pane` and fires no exit hook (server-fn.c:221-236).
- `after-kill-pane` exists because of `CMD_AFTERHOOK` (cmd-kill-pane.c:44). Its target falls back to the current state (cmd-queue.c:667-676). The killed id is available as `#{hook_flag_t}`, and the command line as `#{hook_arguments}` (cmd-queue.c:388-403).
- `kill-window`/`kill-session`: they do not go through `server_destroy_pane`, so no pane exit hook fires. I confirmed this by grepping the call sites.
- `set-hook -E` (user events), `-B` (monitor hooks) and `-R`: tmux.1 HOOKS section, starting at 6421.

## 5. tmux-resurrect, tmux-continuum, and native restore

**What resurrect saves: CONFIRMED, with a correction.**
- `list-panes -a` with fields for session, window, pane index, title, current path, `pane_current_command` and `pane_pid` (scripts/save.sh:28-54, 84-86). Panes in grouped sessions are skipped (save.sh:193-195).
- The full command comes from the strategy script (save.sh:108-113, 196).
- **CORRECTED:** the `ps` strategy runs `grep "^${PANE_PID}"` on `ps -ao ppid,args`. That is a **prefix** match, so pane pid 123 also matches ppid 1234 (save_command_strategies/ps.sh:13-18).
- The `linux_procfs` strategy uses `pgrep -P`, i.e. the pane process's children (linux_procfs.sh:6-19).
- If `hame view <addr>` is itself the pane process, its own argv is never recorded. If hame is started from a shell in the pane, it is recorded.
  - UNVERIFIED: whether a single-argument `new-window 'hame view x'`, run through `$SHELL -c`, leaves a shell parent. That depends on whether the shell execs its last command.
- `@` options and the environment are not saved. Titles are restored with `select-pane -T` (restore.sh:204).

**How resurrect restores programs: CONFIRMED, made more precise.**
- Panes are recreated with tmux's default command. With pane-contents restore, that is `cat <file>; exec <default-command or default-shell>` (restore.sh:122-170).
- Programs are restored with `send-keys "<cmd>" C-m` (process_restore_helpers.sh:38), only if they match the list:
  - The default list is `vi vim view nvim emacs man less more tail top htop irssi weechat mutt` (scripts/variables.sh:12). It can be overridden with `@resurrect-default-processes` (variables.sh:11). The docs omit `view` (docs/restoring_programs.md:9).
  - `@resurrect-processes` adds to it, `:all:` restores everything, and `false` restores nothing (process_restore_helpers.sh:1-8, 44-87, 141-150).

**Matching syntax: CONFIRMED.**
- A plain entry must match `^m ` or `^m$` (process_restore_helpers.sh:99-101).
- `~` matches anywhere in the command, as a regex (lines 92-97).
- `match->restore`: if the restore text contains ` *`, the `*` is replaced with everything after the matched word (lines 107-139; docs:26-33).
- Rules are parsed with `eval` and `sed`, which is fragile (docs:177-197).
- `"~hame view->hame view *"` would work for a hame started from a shell.

**Can a program declare its own restore command? CONFIRMED: no.**
- `@resurrect-strategy-<cmd>` points to the plugin's own `strategies/<cmd>_<name>.sh` (process_restore_helpers.sh:172-198).
- The hooks are `post-save-layout` (receives the state-file path), `post-save-all`, `pre-restore-all` and `pre-restore-pane-processes` (docs/hooks.md:9-25). All are configured by the user.

**tmux-continuum: CONFIRMED, with additions.**
- Saving piggybacks on `#(continuum_save.sh)` in `status-right` (continuum.tmux:11, 37-43).
- Defaults: save every 15 minutes; restore off (scripts/variables.sh:8, 14).
- Auto-save is installed only if no other tmux server is running (continuum.tmux:73-77).
- Auto-restore runs only if the server started within `@continuum-restore-max-delay` (default 10 s) and no other server is running (continuum.tmux:46-52, 79-81; scripts/continuum_restore.sh:22-28; variables.sh:18-19). It is disabled if `~/tmux_no_auto_restore` exists (variables.sh:16).

**Native restore in 3.8a: CONFIRMED that there is none.**
- No save/restore command appears in the `cmd-*.c` list, and CHANGES has no such entry.
- Nearest building blocks: `respawn-pane` (tmux.1:3926), `#{pane_start_command}` and `#{pane_start_path}` (tmux.1:7469, 7471).

## 6. OSC 7501

**Absent from 3.8a: CONFIRMED.**
- There is no "7501" in 3.8a's input.c, tty.c, tmux.1 or CHANGES. Unknown OSC numbers fall through to `log_debug` (input.c:2777-2779).
- 434ab3a2, 9e5702fb and b5fa845f are not ancestors of 3.8a (`git merge-base --is-ancestor`).
- Master CHANGES lists the feature under "CHANGES FROM 3.8a TO 3.9" (CHANGES:1, 79-81).

**Child ids on master: CONFIRMED that they are not kept.**
- Any `id` key discards the whole frame (master input.c:3027-3028).
- `state` must be one of idle, working, done, blocked, error or clear.
- `kind` is kept only when the state is blocked. A kind over 32 bytes is dropped, but the rest of the frame is kept.
- An `app` over 32 bytes drops the whole frame.
- `msg` is base64: at most 2732 encoded bytes and 2048 decoded, and a NUL drops the frame (master input.c:2993-3006, 3014-3121).
- The pane is updated only when something changed (master input.c:3080-3112).
- tmux answers `OSC 7501;?` itself (master input.c:3126-3131).
- **Addition:** the status is cleared by RIS (master input.c:1487-1491), by OSC 133;A unless the state is done or error (master input.c:3783-3789; window.c:2141-2149), and when the pane is destroyed (master window.c:1766).
- Formats: `pane_program_{kind,message,name,state}` (master tmux.1:7887-7890).

**Forwarding on master: CONFIRMED.**
- tmux sends `OSC 7501;state=S[:kind=][:app=][:msg=b64] ST`, or `state=clear`, without an id. It is deduplicated against the last frame sent (master tty.c:3244-3285).
- Who receives it:
  - clients whose current window's active pane is the changed pane (master server-client.c:3148-3158; window.c:2124-2136);
  - every client on a full redraw (master server-client.c:3052, 3136-3144);
  - a client once its terminal is detected (master tty-keys.c:1474-1479).
- Conditions:
  - the client is started, has a session, and is not a control or unattached client (master tty.c:3250-3253);
  - output is not blocked;
  - the terminal has the `programstatus` feature (master tty-features.c:412-417, 456; tmux.1:5366-5367). The feature is detected by tmux sending `OSC 7501;?` (master tty.c:479-480).
- tmux sends `state=clear` when it stops using the terminal (master tty.c:564-565).
- Latest commit: b5fa845f, authored 2026-12-14, "Keep the OSC 7501 kind of a blocked program status".

## Corrections

1. **Q3 cheapest check:** `display-message -t %N` is CANFAIL and quiet, so a missing pane exits 0 with empty formats instead of "can't find pane". Use `has-session -t %N`, which exits 1, or compare the printed `#{pane_id}`.
2. **Q3 auto-start list:** `CMD_STARTSERVER` covers start-server, not kill-server (cmd-kill-server.c:50 is the start-server entry).
3. **Q3 nesting:** the refusal applies only when the tty is a pane of the server being connected to, and only to attach-session or a new-session that is not detached and not a control client. `tmux -L other` nests freely, and `new-session -d` is never refused.
4. **Q2 environment:** for external, unattached callers, `PATH` is overwritten from the caller's environment after `-e`, so `-e PATH=` has no effect (spawn.c:418-422).
5. **Q2 flags:** `-W` is not exclusive to `new-pane`; `split-window` has it too (cmd-split-window.c:62).
6. **Q1 targeting:** `cmd_find_best_client` skips only clients with no session, so suspended or exiting clients can also be picked, not just control-mode ones. Also, `switch-client` with no command client does nothing and returns success.
7. **Q4 titles:** `select-pane -T` is format-expanded. Dismissing a `remain-on-exit` 3/4 pane fires no hook. The killed id after `kill-pane` is also visible as `#{hook_arguments}`.
8. **Q5 resurrect:** the `ps` strategy uses a prefix match on the ppid (false positives are possible). Panes are recreated with the default command, not necessarily the default shell. `@resurrect-default-processes` overrides the built-in list. Continuum auto-saves only when no other tmux server is running, and auto-restores only within 10 s of server start.
9. **Q6:** made more precise. An oversized `kind` is dropped while the frame is kept; an oversized `app` drops the whole frame. The status is cleared by RIS, by OSC 133;A (except for done or error) and when the pane is destroyed. Frames are deduplicated.
10. **Line numbers:** small line-number offsets were fixed throughout; no other substantive changes.