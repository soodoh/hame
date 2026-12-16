# herdr 0.9.5: verified fact sheet for the hame/stead mux design

I checked every claim against a fresh clone.

- **Repo:** `/tmp/hame-mux-verify-herdr/herdr`, checked out at `v0.9.5` = `2ecf19a92fc3a7fff75b6ce3655ef04f4625ec01` (2026-10-14).
- **Paths:** file:line references point at the tag unless marked [master]. [master] is `origin/HEAD` = `fc0f99a5`; its `state.rs` is extracted to `/tmp/hame-mux-verify-herdr/master_state.rs`.
- **Docs:** the docs are `docs/next/website/src/content/docs/*.mdx` at the tag. They are byte-identical to the published `docs/versions/0.9.5` on master; `diff -r` against `/tmp/hame-mux-verify-herdr/d095/` is empty.

Status words used below:
- **CONFIRMED:** I checked the claim against the source.
- **CORRECTED:** I changed it, with a citation.
- **NEW:** a fact the original findings missed.
- **"Code reading":** I read the code but did not run herdr.

---

## 1. Status precedence in one pane

**OSC 7501 is not in v0.9.5.** CONFIRMED.
- Nothing in `src/` mentions 7501.
- `src/pane/osc.rs:484-528` handles only OSC 0/2 and OSC 9.
- Both OSC 7501 commits (`c82c6e37`, `3e31b84e` from 2026-12-05) fail `merge-base --is-ancestor v0.9.5`. `git tag --contains 3e31b84e` lists only `preview-2026-12-05-47171967debc`.
- `CHANGELOG.md` `## Unreleased` is empty on master.
- On [master], `program_status` comes first, both in the state choice (`master_state.rs:2584-2594`) and in `effective_agent_label` (`:2204-2213`). Treat this as unreleased.

**0.9.5 precedence lives in `recompute_effective_state`** (`src/terminal/state.rs:2404-2420`). CONFIRMED:
1. **`visible_blocker_overrides_hook` → `Blocked`** (`state.rs:2078-2089`). All of these must hold:
   - no live full-lifecycle hook;
   - the screen blocker is not older than the hook report (`fallback_not_older_than_hook`, `:827`);
   - the hook state is not `Blocked`;
   - `parse_agent_label(hook label) == detected_agent`.
2. **The hook authority state, if `hook_authority_is_effective`** (`:2032-2037`).
   - Hooks that are not full-lifecycle are always effective.
   - Full-lifecycle hooks are `(herdr:pi,pi)`, `(herdr:omp,omp)`, `(herdr:mastracode,mastracode)`, `(herdr:opencode,opencode)`, `(herdr:kilo,kilo)` and `(herdr:kimi,kimi)` (`src/detect/mod.rs:330-340`). They count only while that process is detected.
3. **`fallback_state`** from screen detection.

The label follows the same order (`state.rs:2039-2050`).

**Code path.** CONFIRMED:
- Report path: `handle_pane_report_agent` (`src/app/api/panes.rs:1554-1596`) → `AppEvent::HookStateReported` (`src/app/actions.rs:1491-1519`) → `set_hook_authority_at` (`state.rs:701-825`) → `recompute_effective_state`.
- Screen path: detector (`src/pane.rs:1157-1187`) → `set_detected_state_with_screen_signals_at` (`state.rs:359-658`).

**Screen manifests apply only to a process-detected agent.** CONFIRMED.
- `detect_agent_with_osc(None, …)` returns `Unknown` without reading a manifest (`detect/mod.rs:305-318`).
- The agent comes from the foreground process name, `argv0`, or wrapper argv (`detect/mod.rs:381-391`; probe at `pane.rs:1013-1060`).
- So a `hame` process passing claude bytes through never matches the claude manifest.
- Detected state is ignored under a live full-lifecycle hook: `should_ignore_detected_state_under_full_lifecycle_hook` is at **`state.rs:844-855`** (CORRECTED; the findings said 887-895). Detection is paused via `src/app/api.rs:478-497`.

**Special source/agent pairs.** CORRECTED for precision:
- **Reserved native pairs.** A report is downgraded to a session-reference-only update (`set_agent_session_ref`) only for these exact pairs: `(herdr:claude,claude)`, `(herdr:codex,codex)`, `(herdr:copilot,copilot)`, `(herdr:devin,devin)`, `(herdr:droid,droid)`, `(herdr:qodercli,qodercli)`, `(herdr:qwen,qwen)`, `(herdr:cursor,cursor)` and `(herdr:grok,grok)` (`src/agent_resume.rs:163-176`; `actions.rs:1500-1506`). A plain source such as `copilot` is not reserved.
- **NEW: session-identity-only pairs.** `(herdr:hermes,hermes)`, `(herdr:qwen,qwen)`, `(herdr:letta,letta)` and `(herdr:antigravity_cli,agy)` are dropped entirely by `set_hook_authority_at` (`detect/mod.rs:342-349`; `state.rs:711-713`).
- Docs: don't start `--source` with `herdr:` (`add-herdr-support.mdx:48`).

**NEW consequence.** Suppose a custom source holds a pane with an unknown label such as `hame`, and a real known agent (e.g. claude) is detected there. The hook state and label win completely. The visible-blocker override can't fire, because `"hame"` doesn't parse to the detected agent (`state.rs:2078-2089`).

## 2. Unknown vs known `--agent`, label, manifest, what "holding" means

**Acceptance.** CONFIRMED.
- `normalize_reported_agent_label` (`src/app/api_helpers.rs:191-200`) trims the label and maps known names and aliases to their canonical form (table at `detect/mod.rs:198-220`). Anything else is kept as given. An empty label gives `invalid_agent`.
- Known labels can be rejected by `known_agent_label_conflicts_with_detected_agent` (`state.rs:1698-1704`) or by the recent-exit guard (`:714-720`). Unknown labels are never rejected by either.

**Labels and display.** CONFIRMED.
- Sidebar name: `display_agent ?? name ?? agent ?? title` (`src/client/shell/agent_sidebar.rs:275-280`).
- Sidebar rows: a known label uses that agent's rows (`agent_sidebar.rs:291-294`; `src/config/sidebar.rs:433-437`). An unknown label uses the default rows.
- Pane border: metadata title → manual label → (if `show_agent_labels`) `display_agent` → effective label (`state.rs:2391-2402`).
- The pane counts as an agent pane if it has `agent_name` or an effective label (`state.rs:2349-2351`).
- Docs say to use your own agent's name (`add-herdr-support.mdx:47`).

**Manifest.** The reported label never selects a manifest; only the detected process does. CONFIRMED.

**A reporter that is not the foreground process can hold the pane.** CONFIRMED.
- There is no PID or caller check in `handle_pane_report_agent` or `set_hook_authority_at`.
- **Owner-conflict guard:** a report is rejected if the pane's current session identity belongs to a different `(source, agent)` (`state.rs:1330-1336`, enforced at `:735-745`).
  - Custom sources never get a `session_ref`: `session_ref_from_report` returns `None` unless `is_official_agent_source` (`agent_resume.rs:116-133, 328-345`).
  - So a custom source can be blocked by an official session but never blocks anyone itself.
- **Takeover:** the last accepted writer wins. The previous holder's resume command is dropped (`reconcile_reported_resume`, `state.rs:1996-2009`).

**NEW hazard (code reading):**
- Claude's herdr hook script exits unless `HERDR_ENV=1` and `HERDR_PANE_ID` are set. Otherwise it sends `pane.report_agent_session` as `herdr:claude` (`src/integration/assets/claude/herdr-agent-state.sh:20-22, 82`).
- If stead inherited a pane's `HERDR_*` variables and passes them to claude in its own PTY, the pane gets a `herdr:claude` persisted session. The path `set_agent_session_ref_for_session_start` (`state.rs:1461-1640`) applies it even with no claude process detected.
- Later hame reports with a custom source then fail the owner-conflict check. They are silently ignored, but the API still returns `ok`.

**What "hold the pane" means.** CONFIRMED.
- `hook_authority` is `Some` with this exact `(source, agent_label)`.
- `can_record_reported_resume` (`state.rs:1933-1944`) allows a resume command only for the holder. Without a hold, it allows one only if the label matches the currently detected agent process.
- Otherwise the call fails with `resume_not_accepted` (`panes.rs:1668-1690`).

**Acquiring a hold.** CONFIRMED.
- Make an accepted `pane.report_agent`. The `seq` check is per source (`hook_report_is_newer`, `state.rs:1946-1953`; `accept_hook_report`, `:1742-1750`).
- Once any `seq` has been accepted for a source, an unsequenced report is ignored.
- Ignored reports still return `ok` (`panes.rs:1554-1596`). The better doc citation is `add-herdr-support.mdx:49`; `socket-api.mdx:771` is about metadata.

**Releasing.** CONFIRMED.
- Path: `pane.release_agent` → `panes.rs:1890-1910` → `actions.rs:1603-1619` (a no-op for official sources) → `release_agent_with_mutation` (`state.rs:1811-1875`).
- It does nothing if:
  - a different `(source, agent)` holds the pane;
  - the label is neither current nor the persisted owner;
  - the `seq` is stale (release uses up a `seq`).
- On success it clears the hook, the resume command, and (if no known process owns it) the detected agent and the agent name.
- **Event:** `pane.agent_detected` with `released: true` and `final_status` is emitted at **`src/app/api.rs:697-709`** (CORRECTED; `:308-319` is the `pane.exited` emission).
- `pane.clear_agent_authority` also exists (`panes.rs:1873-1888` → `state.rs:1762-1809`).

**Reporter exits without releasing.** CONFIRMED.
- This applies only to an unknown label (`self_reported_agent_active`, `state.rs:1879-1884`).
- About once a second the detector checks `pane_shell_is_idle` (`pane.rs:383-411`). "Idle" means the foreground process group is the shell PID, the job has only that process, and its name is a shell (`src/platform/mod.rs:484-495`).
- When idle, `ReportedAgentShellReturned` → `clear_self_reported_agent` (`state.rs:1887-1918`; `actions.rs:1534-1542`). Docs: "a second or two" (`add-herdr-support.mdx:89`).
- This never fires if the pane's root process is not a shell, for example an argv-launched View.
- A known label with no matching process has no auto-clear (code reading).

**Pane process exits.** CONFIRMED.
- `publish_pane_process_exit_if_agent` (`actions.rs:1801-1827`) returns `None` when there is no known or detected agent and no full-lifecycle hook. So an unknown-label hold produces no release event.
- `pane.exited` is still emitted (`api.rs:304-316`), and the pane closes (`runtime_exit_action`, `api.rs:538-551`).
- A shell is respawned only for panes imported through handoff that have a `launch_argv` (`src/persist/restore.rs:690-694`).

**Persistence.** CONFIRMED, with additions.
- The hold itself is not saved. A reported resume command is saved and restored (`restore.rs:600-603, 702-703`).
- **Handoff:** only live full-lifecycle authorities are transferred (`handoff_agent_state`, `state.rs:233-243`). A custom hold is lost, and so is its `seq` table, so a re-report with any `seq` is accepted.
- **NEW:** the reported resume command does survive handoff (`restore.rs:702-703` runs for imported panes too).
- Docs say subscription streams may be interrupted by a handoff, so reconnect (`session-state.mdx:123`).

## 3. States, "done", `--message`, events

**States.** CONFIRMED.
- `PaneAgentState` is `idle | working | blocked | unknown` (`src/api/schema/common.rs:149-155`; CLI usage at `src/cli/pane.rs:1159`).
- `done` is rejected. It exists only in the output enum `AgentStatus` (`common.rs:157-164`).

**How "done" is derived.** CONFIRMED.
- `Idle && !seen` → `Done` (`api_helpers.rs:96-107`).
- `seen` becomes false only on a `Working|Blocked → Idle` transition, and only when the pane is not in the server's active tab or the outer terminal reported unfocus (`actions.rs:21-28, 38-43, 1844-1848`; active-tab check at `:375-385`).
- `seen` becomes true when:
  - the state is any non-idle value;
  - `switch_tab` runs (`src/workspace.rs:451-459`);
  - `mark_active_tab_seen` runs (`actions.rs:453-472`);
  - `pane.focus` is called (`panes.rs:491-507`);
  - `agent.focus` is called (`src/app/agents.rs:75-88`).
- A reporter must pass through `working` (or `blocked`) to produce `done`.
- **NEW:** the CLI/API use the server's `seen`, but "Each TUI client tracks viewed completions independently, so its Done badge can differ from the CLI or another client" (`cli-reference.mdx:361`).

**`--message`.** Stored in `HookAuthority.message` (`state.rs:22`).
- Code search finds no reader outside `state.rs`. The only other `hook_authority` users (`src/app/creation.rs:419`, `src/persist/snapshot.rs:354`) read `session_ref` only.
- So it is not shown anywhere (code search; I didn't run the UI).
- For visible text, use `pane.report_metadata` with `display_agent`, `title` and `state_labels` (`socket-api.mdx:727-760`).

**Events.** CONFIRMED.
- Hook reports and screen detection share the path `handle_internal_event` → `PaneStateUpdate` → `emit_pane_state_update` (`api.rs:85-87, 383-386, 689-737`).
- `pane.agent_status_changed` fires when the derived status or presentation changes.
- `pane.agent_detected` fires when the label changes or the agent is released.
- Toasts and sounds use the same change (`actions.rs:1851-1857`).

## 4. `resume_argv`: when it runs, cwd, env

**Validation.** CONFIRMED.
- The argv must be non-empty, at most 64 args and 8192 bytes, with no control characters and no `'`.
- `argv[0]` must match `[A-Za-z0-9_.-]+` and not start with `-` (`agent_resume.rs:7-8, 58-88`).
- A violation fails the whole report with `invalid_resume_argv` (`panes.rs:1564-1566`).

**When it runs.** CONFIRMED.
- Only on a cold restore, with `[session] resume_agents_on_restore` (default `true`; `src/config/model.rs:270-279`).
- A reported resume beats an official session reference (`restore.rs:813-830`).
- It is never planned for panes imported through handoff (`restore.rs:587-591`).
- It waits until a client provides a terminal area: no candidates while the area is 0 (`src/app/agent_resume.rs:99-103`).
- It also waits for the theme, or 750 ms (`src/app/mod.rs:43`; `agent_resume.rs:235-238`). Runs are spaced by `startup_per_agent_delay_ms` (default 100; `model.rs:279`; `agent_resume.rs:79-83`).
- Duplicates are dropped by the key `(source, agent, cwd, argv)` (`agent_resume.rs:38-53`; `restore.rs:836-851`).

**How it runs.** CONFIRMED.
- herdr spawns the default shell in the saved `cwd`. If the directory is missing, the pane gets `restore_error` (`agent_resume.rs:256-263`).
- It then types the POSIX-quoted argv plus CR into the shell (`agent_resume.rs:265-319, 356-381`).

**NEW: cold restore of argv panes.** A pane originally launched with an argv (plugin tab, `layout.apply` command) comes back as a plain shell plus history replay. `launch_argv` is used only for imported panes (`restore.rs:540, 690-694`). Without a `resume_argv`, a View pane is not re-launched.

**Environment.** CONFIRMED.
- It inherits the server process env (portable-pty base env = `std::env::vars_os`; `vendor/patches/portable-pty/0003…patch:86-88`).
- `TERM`/`COLORTERM`/`TERM_PROGRAM=herdr`/`TERM_PROGRAM_VERSION` are set.
- These host variables are removed: `ITERM_SESSION_ID`, `LC_TERMINAL*`, `WEZTERM_PANE`, `KITTY_WINDOW_ID`, `WT_SESSION`, `TMUX`, `TMUX_PANE`, `STY`, `ZELLIJ*` (`pane.rs:99-134`).
- Agent child variables are removed: `CODEX_THREAD_ID`, `OMPCODE`, `CLAUDECODE`, `CLAUDE_CODE_*` (`pane.rs:184-198`).
- These are set: `HERDR_ENV=1`, `HERDR_SOCKET_PATH`, `HERDR_BIN_PATH`, and `HERDR_WORKSPACE_ID`/`HERDR_TAB_ID`/`HERDR_PANE_ID` (`pane.rs:199-218`; `src/integration/env.rs:28-33`; `pane_launch_env`, `src/app/ids.rs:40-58`, called at `agent_resume.rs:249-251`).

## 5. Focus and open from an external process

**Focusing a pane.** CONFIRMED.
- Socket: `pane.focus {pane_id}` (`src/api/server.rs:675`; `common.rs:34-36`; `panes.rs:491-507`). It switches workspace and tab, marks the tab seen, and sets Terminal mode.
- The CLI `herdr pane focus` is direction-only (`src/cli/pane.rs:294-302`; `cli-reference.mdx:220`).
- CLI alternatives:
  - `herdr workspace focus <id>`;
  - `herdr tab focus <tab_id>`;
  - `herdr agent focus <target>`, where the target must be an agent pane or a live agent name (`src/app/terminal_targets.rs:74-104`).

**With several attached clients.** CONFIRMED.
- A successful public-socket `workspace.focus`, `tab.focus`, `pane.focus` or `agent.focus`, or a `workspace.create`/`tab.create` with `focus:true` that changes the target, calls `focus_all_shell_clients_on_default_target`. Every shell client moves (`src/server/headless/client_views.rs:810-905`, `:163-186`).
- The CLI uses the public socket. Only requests coming from a client's own endpoint are scoped to that client (`client_views.rs:910-940`).
- **NEW (code reading):** `layout.apply` and `plugin.pane.open` with `focus:true` are not in that set (`client_views.rs:850-854`). They only trigger `reconcile_client_shell_locations`, which keeps each client's location unless it became invalid (`src/server/clients.rs:109-129`). So attached clients probably don't follow; I haven't run this.
- `pane.focused` events don't identify the client (`socket-api.mdx:826-829`).

**Listing workspaces with cwd.** CONFIRMED.
- `WorkspaceInfo` has no cwd field (`src/api/schema/workspaces.rs:62-85`).
- Use `pane.list` or `session.snapshot` instead. `PaneInfo` has `cwd` and `foreground_cwd` (`src/api/schema/panes.rs:449-458`; `socket-api.mdx:723`; `session.rs:9-23`).

**Find a workspace by cwd.** There is no such API; the caller must match. The only cwd-based lookup is the Git-scoped `worktree … --cwd` (`src/app/api/worktrees.rs:170-221`). CONFIRMED.

**Creating a workspace.** CONFIRMED.
- Params: `{cwd?, label?, env?, focus=false, source_workspace_id?}` (`workspaces.rs:7-20`; handler `src/app/api/workspaces.rs:39-85`).
- Response: `.result.workspace.workspace_id`, `.result.tab.tab_id`, `.result.root_pane.pane_id` (`cli-reference.mdx:170`).

**Creating a tab.** CONFIRMED.
- `tab.create {workspace_id?, cwd?, label?, env?, focus=false}` has no command field; it always starts a shell (`tabs.rs:7-19`; `src/app/api/tabs.rs:47-100`).
- Focus is unchanged by default (`cli-reference.mdx:203`). Herdr-managed variables override caller env (`cli-reference.mdx:548`; `pane.rs:199-218`).

**Running a command in a new tab: NEW `layout.apply`.**
- `layout.apply {workspace_id?|tab_id?, tab_label?, focus, root}` creates a fresh tab.
- A pane node carries `cwd`, `label`, `env` and an argv `command`. The root leaf's argv runs directly through `create_tab_argv_command`, with no shell (`src/api/schema/panes.rs:148-158, 180-205`; `src/app/api/layouts.rs:34-226, 577-583`; `socket-api.mdx:212-245`).
- It returns `LayoutApply{layout}` with the workspace, tab and pane ids. It is socket-only; there is no CLI subcommand.
- The pane gets the full `HERDR_*` identity and agent detection is enabled (`src/workspace.rs:525, 984-991`; `src/workspace/tab.rs:146`).

**Other ways to run a command.** CONFIRMED.
- `herdr pane run` types into a shell.
- `plugin.pane.open` with `placement:"tab"` (`src/app/api/plugins/panes.rs:184-234`).
  - **NEW:** its params have no argv field; only the manifest `command` runs (`schema/plugins.rs:417-437`). Pass per-call data through `env` or `cwd`.

**IDs.** CORRECTED.
- Ids look like `w1`, `w1:t1`, `w1:p1`, but numbers use a bijective base-32 alphabet `123456789ABCDEFGHJKMNPQRSTVWXYZ0`, so they are not decimal (`workspace.rs:100-124, 143-149`). Treat them as opaque strings.
- A cross-workspace `pane move` changes the pane id. The old id stays as an alias (`cli-reference.mdx:236`).

**Inherited env.** CONFIRMED.
- `HERDR_PANE_ID` drives `--current` and the default `pane split` target (`src/cli/target.rs:203-210`; `cli-reference.mdx:229-233`).
- Socket resolution order: `--session` > `HERDR_SOCKET_PATH` > `HERDR_SESSION` > default (`socket-api.mdx:643-648`).

## 6. Plugins

**`HERDR_PLUGIN_CONTEXT_JSON` fields** (`src/api/schema/plugins.rs:363-395`). CONFIRMED.
- `workspace_id`, `workspace_label`, `workspace_cwd`, `worktree`, `tab_id`, `tab_label`
- `focused_pane_id`, `focused_pane_cwd`, `focused_pane_agent`, `focused_pane_status`
- `selected_text`, `invocation_source`, `correlation_id`, `clicked_url`, `link_handler_id`

How they are filled:
- `focused_pane_cwd` = `PaneInfo.cwd`. There is no `foreground_cwd` field (`src/app/api/plugins/context.rs:356-377`).
- `workspace_cwd` = the focused pane's cwd, falling back to the workspace default.
- Missing fields come from the server's active workspace (`context.rs:5-38`).

**Action commands.** CORRECTED; this was UNVERIFIED before.
- They run via `std::process::Command` with cwd = plugin root, and stdout/stderr piped to logs. There is no PTY (`runtime.rs:121-129`; `src/plugin_command.rs:5-10`).
- stdin is inherited from the server daemon, which starts with stdin = `/dev/null` (`src/server/autodetect.rs:226-230`). So they are not interactive.
- Env: `HERDR_SOCKET_PATH`, `HERDR_ENV`, `HERDR_PLUGIN_ID`, `HERDR_PLUGIN_CONTEXT_JSON`, `HERDR_BIN_PATH`, and `HERDR_WORKSPACE_ID`/`TAB_ID`/`PANE_ID` from the context (`runtime.rs:39-81`).
- **NEW (code reading):** these do not go through `apply_pane_terminal_env`, so they also inherit any `TMUX` etc. from the server env.

**Popup.** CONFIRMED.
- Runs the manifest argv in a real PTY, with agent detection disabled (`src/app/popup.rs:67-97`). Docs: receives all input, including Escape (`plugins.mdx:306-312`).
- cwd = plugin root unless `--cwd` is given (`plugins/panes.rs:19, 339-347`).
- **No `HERDR_PANE_ID`:** `without_pane_identity` removes it (`popup.rs:139`; `pane.rs:216-218`; docs `plugins.mdx:333-335`).
- `HERDR_WORKSPACE_ID`/`TAB_ID` are not set by herdr, but are inherited if they exist in the server env (`pane.rs:204-218`).
- The underlying pane id is available as `focused_pane_id` in the context JSON (`plugins.mdx:335`).
- **NEW:** it opens on the server's active workspace and tab (`popup.rs:119-133`), and the response is `Ok {}` with no pane id (`plugins/panes.rs:41`).
- Only one popup at a time: `ui_busy` (`src/app/api/plugins/mod.rs:501-503`; `popup.rs:116-118`).
- It renders and blocks input only for clients on its owner tab (`src/server/headless.rs:1204-1205`; `render.rs:319-323`). It closes when its process exits (`api.rs:210-218`) or the owner tab disappears (`client_views.rs:131-137`).

**Popup flow "TUI → `herdr tab create --focus` → exit".** Works per code reading; not run.
- Nothing blocks the call.
- `tab.create` with focus moves every client (`client_views.rs:850-897`), so they leave the popup's owner tab.
- The popup closes when its process exits.

**Manifest versions.** CONFIRMED.
- `version` is a required non-empty string (`src/app/api/plugins/manifest.rs:145-149`).
- `min_herdr_version` is required semver. Install fails with `plugin_requires_newer_herdr` if it is newer than the running Herdr (`manifest.rs:227-253`; `cli-reference.mdx:476`).

**Monorepo subdirectories.** Yes. CONFIRMED.
- `herdr plugin install [--ref REF] [--yes] <owner>/<repo>[/subdir...]` (`src/cli/plugin.rs:17-19, 1059-1066`; `plugins.mdx:192-195, 380-388`).
- Build commands run on install only. `plugin link` does not build (`plugins.mdx:236-237`).

## 7. Nesting

**herdr inside herdr.** CONFIRMED.
- With `HERDR_ENV=1`, the TUI and the hidden `client` mode exit unless `[experimental] allow_nested = true` (`src/main.rs:452-478`, called at `:576` and `:798`; `src/config/model.rs:1078-1079`).
- CLI subcommands are dispatched earlier (`main.rs:558`), so they work inside panes.
- **NEW:** `herdr server` (`main.rs:566-568`) and the `--remote` launch (`main.rs:787-795`) return before the guard, so they are not blocked.

**tmux inside a herdr pane.** CONFIRMED.
- `TMUX`, `TMUX_PANE`, `STY`, `ZELLIJ*` and other host ids are removed from every pane, plugin pane and popup (`pane.rs:119-134`, applied at `pane.rs:2393, 2435, 2482`).
- Detection sees `tmux` as the pane process (`agents.mdx:109`).
- Docs recommend guarding tmux auto-attach with `HERDR_ENV != 1` (`agents.mdx:111-117`).

**herdr inside tmux.** CONFIRMED.
- Supported (`agents.mdx:109`).
- When the client sees `TMUX` set:
  - it uses modifyOtherKeys mode 2 (`src/input/model.rs:299-320`);
  - it wraps notifications in tmux passthrough (`src/terminal_notify.rs:46-50`);
  - it turns off the direct graphics profile (`src/client/handshake.rs:85-95`);
  - NEW: it turns off direct image-file transfer (`src/client/image_files.rs:78-91`).
- The auto-started server inherits the client's env; only `STARTUP_CWD` is set, and the socket variables are removed for explicit sessions (`autodetect.rs:224-250`). Panes have `TMUX` stripped.

**For stead.** CONFIRMED.
- If stead is auto-started from a herdr pane, it inherits `HERDR_ENV=1`, `HERDR_SOCKET_PATH`, `HERDR_BIN_PATH` and `HERDR_WORKSPACE_ID`/`TAB_ID`/`PANE_ID` from that pane. The CLI would then treat that pane as `--current`.
- Any child stead launches without scrubbing these (e.g. claude) would report to that pane; see the Q2 hazard.

---

## Corrections

1. **Q5:** the claim that you must use `pane run` or `plugin.pane.open` to run a command was incomplete. `layout.apply` creates a tab in a given workspace with a direct argv command, plus `env`, `cwd`, label and `focus` (socket-only; `layouts.rs:34-226`, `socket-api.mdx:212-245`).
2. **Q5:** the multi-client effect of `plugin.pane.open` / `layout.apply` with `focus:true` is now resolved by code reading: they do not call `focus_all_shell_clients`, so clients probably stay put. This is still not run-verified.
3. **Q2/Q3:** the `pane.agent_detected` release emission is at `api.rs:697-709`; `:308-319` is `pane.exited`.
4. **Q1:** `should_ignore_detected_state_under_full_lifecycle_hook` is at `state.rs:844-855`, not 887-895.
5. **Q1:** reserved native sources are exact `(herdr:X, X)` pairs. Added the session-identity-only pairs, which `set_hook_authority_at` drops entirely.
6. **Q2 (new hazard):** claude's herdr hook, given an inherited `HERDR_ENV`/`HERDR_PANE_ID`, stores a `herdr:claude` session on the pane. Later hame reports from a custom source are then rejected by the owner-conflict check (code reading).
7. **Q2/Q4:** handoff keeps the reported resume command but loses the custom hold and its `seq` table. Cold restore re-creates argv panes as shells.
8. **Q3:** added that TUI clients track `done` / seen independently of the server and CLI (`cli-reference.mdx:361`).
9. **Q2:** the citation for "ignored reports still return ok" should be `add-herdr-support.mdx:49`; `socket-api.mdx:771` is about metadata.
10. **Q5:** ids use base-32, not decimal, and a pane id changes on cross-workspace move.
11. **Q6:** action-command stdio is resolved (was UNVERIFIED): pipes only, no PTY, stdin from the daemon's `/dev/null`.
12. **Q6:** popups don't set `HERDR_WORKSPACE_ID`/`TAB_ID` themselves but may inherit them from the server env. They open on the server's active tab, return no pane id, and have detection disabled. `plugin.pane.open` has no per-call argv.
13. **Q7:** `herdr server` and `--remote` bypass the nesting guard. Added that the client turns off image-file transfer under tmux.
14. **Sources:** confirmed the published 0.9.5 docs on master are identical to the tag's `docs/next`, and that OSC 7501 appears only in the preview tag.