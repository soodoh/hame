# Verified fact sheet: herdr-focus-notify @ 94e8e1394e1b (plugin v0.8.0) with herdr v0.9.5 and alerter

I cloned everything fresh into `/tmp/hame-mux-verify-focus-notify/` and did not build or run any of it.

| Source | Clone | Revision |
|---|---|---|
| Plugin | `plugin/` | 94e8e1394e1bdbaa3dd55d4d83e0e3f98ecab743 |
| herdr | `herdr/` | tag v0.9.5, 2ecf19a92fc3a7fff75b6ce3655ef04f4625ec01 |
| alerter | `alerter/` | HEAD 57b5d7dee389 |

The alerter README comes from HEAD, not from the version installed on the Mac. Paths without a prefix are in the plugin; `herdr:` and `alerter:` paths are in those clones.

Almost every claim in the findings checked out. I marked a claim CORRECTED only where the source says something different.

## 1. What triggers a notification

**Manifest — CONFIRMED.**
- It subscribes to `pane.agent_status_changed` and `pane.focused`, and both run the same binary (`herdr-plugin.toml:24-30`).
- It has a startup hook `--cleanup` (`:11-12`) and two actions, `test` and `clear-terminal-bindings` (`:14-22`).
- It sets `platforms=["macos"]` (`:6`) and `min_herdr_version="0.7.5"` (`:4`).

**Event input — CONFIRMED.**
- The plugin reads `HERDR_PLUGIN_EVENT` and `HERDR_PLUGIN_EVENT_JSON` (`src/main.rs:103,107`).
- herdr sets these, plus `HERDR_SOCKET_PATH`, `HERDR_ENV=1`, `HERDR_BIN_PATH`, `HERDR_PLUGIN_STATE_DIR`, `HERDR_PLUGIN_ID` and `HERDR_PLUGIN_CONTEXT_JSON`, and `HERDR_PANE_ID`, `HERDR_WORKSPACE_ID` and `HERDR_TAB_ID` when available (`herdr: src/app/api/plugins/runtime.rs:39-72`, `src/app/api/plugins/env.rs:15-29`).

**`pane.focused` never notifies — CONFIRMED, with one addition** (`src/main.rs:107-131`).
- It reads the front app once with `lsappinfo` (`src/focus.rs:442-446`).
- It binds that app to the pane's workspace (`src/focus.rs:414-433`). It skips this when a click-origin marker is younger than 15s (`src/state.rs:11,60-72`).
- CORRECTED: the ignored apps are Chrome, Safari, Firefox, Edge, Arc, Brave, Finder **and `com.apple.notificationcenterui`** (`src/state.rs:181-193`).
- If the front app equals the bound terminal, it also **writes the `.cleared` marker** (`src/main.rs:125`, `src/state.rs:195-199`) before running `alerter --remove herdr-<pane>` (`src/main.rs:127`, `src/notifier.rs:23-37`). The findings mentioned only the removal.

**State filter — CONFIRMED.**
- Only `blocked` and `done` notify. This is hard-coded (`src/event.rs:26-30`) and applied at `src/event.rs:41-52`; the check at `src/main.rs:149` repeats it.
- The event also needs a non-empty `pane_id` (`src/event.rs:54-56`).
- Addition: a reporter cannot send `done`. The API's report states are only `idle`, `working`, `blocked` and `unknown` (`herdr: src/app/api_helpers.rs:88-93`).

**No filter on agent name or kind (plugin side) — CONFIRMED.**
- `agent` and `display_agent` feed only the subtitle and the icon (`src/event.rs:58-61`).
- Icon matching lowercases the name and keeps only alphanumerics (`src/icons.rs:236-241`). It tries an exact match, then a substring match (`src/icons.rs:191-206`).
- "hame" matches no exact name or substring (the substring list is at `src/icons.rs:28-131`), so it notifies with no `--app-icon`.
- "claude" matches the claude icon (`src/icons.rs:38-43`).

**herdr side — CONFIRMED, plus details the findings left UNVERIFIED.**
- `pane.report_agent` accepts any non-empty label. Known labels are canonicalized; others are kept verbatim (`herdr: src/app/api_helpers.rs:191-200`, `src/app/api/panes.rs:1554-1585`).
- New: if the source is `herdr:claude` and the agent is `claude`, herdr treats it as a reserved native source. It records only the session reference and **ignores the state** (`herdr: src/app/actions.rs:1500-1505`, `src/agent_resume.rs:163-175`).
- New: herdr's own installed Claude hook (v11) sends only `pane.report_agent_session` on `SessionStart`, with source `herdr:claude` (`herdr: src/integration/assets/claude/herdr-agent-state.sh:32,53-55,82`). So on the Mac, Claude's blocked/done state comes from herdr's screen detection, not from hooks.
- New: any other source with agent "claude" is rejected in two cases:
  - herdr detected a *different* known agent in that pane (`herdr: src/terminal/state.rs:733-735,1698-1704`);
  - herdr recently saw a claude process exit there (`:714-720`).
- New: for an unknown label like "hame", the known-agent checks do not apply. Hook authority is always effective (`herdr: src/terminal/state.rs:2032-2037`). Its state becomes the effective state unless a blocker visible on screen overrides it (`:2412-2420`).
- UNVERIFIED: I did not fully trace the session-owner and sequence checks (`:736-770`).
- `PaneAgentStatusChanged` has no agent filter. herdr emits it when the public status changes **or when presentation (title, display_agent, state_labels) changes** (`herdr: src/app/api.rs:712-737`).

**What `done` means — CONFIRMED.**
- `done` means Idle and not seen (`herdr: src/app/api_helpers.rs:96-107`).
- Any non-Idle state sets `seen=true`.
- On a Working/Blocked→Idle transition, `seen` is set to `is_active_tab && outer_terminal_focus != Some(false)` (`herdr: src/app/actions.rs:22-25,38-43,1844-1848`).
- `is_active_tab` requires the pane's workspace to be the active workspace *and* its tab to be the active tab (`herdr: src/app/actions.rs:375-385`).

**Visibility check — CONFIRMED.**
- The plugin calls `herdr agent get <pane>` within a shared 2s budget (`src/main.rs:40,158-159`, `src/focus.rs:120-127`).
- A reply about another pane, or no reply, counts as unfocused (`src/focus.rs:228-241`).
- The decision is made at `src/focus.rs:378-388,511-520`:

| Situation | Result |
|---|---|
| Pane not focused | Send |
| Pane focused, front app is the workspace's bound terminal | Skip |
| Pane focused, front app is something else, both known | Send, plus a monitor that runs every 2s (`src/script.rs:164-171`) |
| No binding, or front app unknown | Send |

- The monitor is added only if the workspace has a binding (`src/script.rs:71-75`).
- New: `agent get` returns NotFound for a pane that is not an agent terminal (`herdr: src/app/agents.rs:378-380`; `src/terminal/state.rs:2349-2351`). In that case the plugin sends.
- Previously UNVERIFIED, now answered: the `focused` flag is server-wide. It is computed from the single shared app state (`state.active`, the workspace's `active_tab` and `focused_pane_id`) at `herdr: src/app/creation.rs:334-338` (`state.rs:797`). The plugin's own comment says every attached client mirrors the same focused pane (`src/terminal/mod.rs:4-5`).
- README nuance: `README.md:62` says "Herdr is frontmost and the matching pane is focused → Skipped". The code skips only if a binding exists and matches the front app; with no binding it sends (`src/focus.rs:515-519`).

## 2. Notification text — CONFIRMED

**Base fields** (`src/event.rs:58-90`):
- Title is "Blocked" or "Done".
- Subtitle is `display_agent`, else `agent`, else "Agent".
- Body is the event `title`, else `state_labels[status]`, else fixed text.

**Enrichment** (`src/event.rs:113-136`, `src/focus.rs:131-260`):
- The title gets `· <workspace label>` from `herdr workspace list`.
- It then gets `· <tab label or number>` from `herdr tab get <tab_id>`.
- The subtitle gets `· <branch>[*] · +N/-M` from `herdr worktree list --cwd` plus git.
- The body is replaced by `terminal_title_stripped` from `agent get` when that is non-empty.

**Where the text comes from.**
- The event's `title`, `display_agent` and `state_labels` come from agent metadata (`herdr: src/terminal/metadata.rs:395-406,418-430`; schema at `src/api/schema/events.rs:540-552`).
- New: that metadata can be set with `pane.report_metadata`. Its parameters are `title`, `display_agent`, `state_labels`, `tokens`, `ttl_ms`, and so on (`herdr: src/api/schema/panes.rs:400-428`, `src/api/schema.rs:208`).
- New: `terminal_title_stripped` is the pane's OSC terminal title (`herdr: src/app/creation.rs:356-357`, `src/terminal/state.rs:266-270`). Whatever process owns the pane's title (a hame View, or claude's bytes passed through during Takeover) therefore supplies the body.

**`--message` is not shown — CONFIRMED.**
- The event schema has no message field.
- The message is stored in hook authority (`herdr: src/terminal/state.rs:795-802`), and the plugin never reads it.

**alerter call — CONFIRMED.**
- Group is `herdr-<pane_id with non-[A-Za-z0-9_-] replaced by '->` (`src/util.rs:117-132`).
- Text is passed as `--title=` / `--message=` / `--subtitle=` (`src/script.rs:99-101,111-129`).
- `--app-icon` is added when an icon matches.
- Buttons are `--actions Focus --close-label Dismiss`, with `--timeout 3600` (10 for `--test`) (`src/script.rs:17,87-93,151-162`).

## 3. How a click focuses — CONFIRMED

- The script runs alerter in a background subshell. On output `Focus`, `@ACTIONCLICKED` or `@CONTENTCLICKED` it runs `HERDR_BIN_PATH=<herdr> exec <plugin binary> --focus-pane <pane_id>` (`src/script.rs:150-190`).
- It is started with `nohup sh … &` (`src/notifier.rs:60-75`), so it inherits the plugin process's env, including `HERDR_SOCKET_PATH`.

`focus_pane` (`src/focus.rs:268-293`) works as follows:
1. If the workspace has no bound terminal, it does nothing (`:270-272`).
2. Otherwise it writes the focus-origin marker (`:273`).
3. If `HERDR_SOCKET_PATH` is set, it tries to raise the container of the attached client with the most recent input (`src/terminal/mod.rs:76-97`). Clients are found with `lsof -a -U -c herdr` against the client socket (`src/terminal/client.rs:45-82`). Adapters exist only for iTerm2 and kitty (`src/terminal/mod.rs:60`; `README.md:68-83`). Each focus command gets 2s (`src/terminal/mod.rs:64`).
4. It runs `open -b <bound bundle id>` (`src/focus.rs:360-372`).
5. It sends `pane.focus` with id `herdr-focus-notify:focus` over the API socket. It checks the reply's id, `result.type=="pane_info"` and `result.pane.pane_id`, with a 5s read timeout (`src/focus.rs:13-16,295-358`).

If any step fails, it clears the marker (`:288-290`). If `HERDR_SOCKET_PATH` is missing, the app is activated but focus returns an error (`:284`).

What gets focused is the pane id. The README says herdr then switches workspace, tab and pane for all attached clients (`README.md:66`). The app activated is the workspace's learned bundle id. Ghostty has no adapter, so for Ghostty the click only activates the app (`README.md:83`, plugin README).

## 4. Configuration and defaults

There is no config file ("zero configuration", `README.md:44-52`). The settings are hard-coded constants:

| Setting | Value | Location | Status |
|---|---|---|---|
| Notifying states | `blocked`, `done` | `src/event.rs:28-30` | CONFIRMED |
| alerter timeout | 3600s (test: at most 10s) | `src/script.rs:17,87-93` | CONFIRMED |
| Lookup budget | 2s | `src/main.rs:40` | CONFIRMED |
| Focus socket timeout | 5s | `src/focus.rs:16` | CONFIRMED |
| Focus-origin marker | 15s | `src/state.rs:11` | CONFIRMED |
| Script retention | 30 days | `src/state.rs:9,234-235` | CONFIRMED |
| Temp-file and `.cleared` retention | 1 day | `src/state.rs:10,238-239` | CONFIRMED |
| Terminal-adapter command timeout | 2s | `src/terminal/mod.rs:64` | new |

Environment variables:
- `HERDR_BIN_PATH` (`src/executable.rs:4-16`).
  - CORRECTED: without it, the plugin searches `PATH`, then `~/.local/bin/herdr`, `/opt/homebrew/bin/herdr`, `/usr/local/bin/herdr`. If none is found it falls back to the bare name `herdr` (`src/executable.rs:15,56-63`).
  - herdr always sets this variable for plugins (`herdr: runtime.rs:49-54`).
- `HERDR_PLUGIN_STATE_DIR`, falling back to `$TMPDIR/herdr-focus-notify` (`src/state.rs:13-17`).
  - CORRECTED: under herdr this is always set, to `$XDG_STATE_HOME/herdr/plugins/herdr-focus-notify`. Without `XDG_STATE_HOME` it is `~/.local/state/herdr/plugins/herdr-focus-notify` (`herdr: src/app/api/plugins/env.rs:15-29`, `src/plugin_paths.rs:50-54,96-111`, `src/config/io.rs:37-42,88-94`). The `$TMPDIR` path is used only when the plugin runs outside herdr.
  - Contents: `terminal-memory.json`, `focus-<hash>.sh`, `herdr-<pane>.cleared`, `focus-origin-*.marker`, `icons/` (`src/state.rs:177-179`, `src/icons.rs:232-234`).
- `HERDR_SOCKET_PATH` (`src/focus.rs:279`).
- `HERDR_CLIENT_SOCKET_PATH`. If unset, it is derived as `<api-socket-stem>-client.sock` (`src/terminal/client.rs:48,75-82`).

alerter lookup — CONFIRMED: `PATH`, then `/opt/homebrew/bin`, `/usr/local/bin`, `~/.local/bin` (`src/notifier.rs:8-13,39-48`, `src/executable.rs:18-26`).

CLI flags — CONFIRMED: `--test`, `--cleanup`, `--clear-terminal-bindings`, `--check-pane-visibility <id>`, `--focus-pane <id>`, plus `-h/--help` and `-V/--version` (`src/cli.rs:13-52`).

## 5. Dedup

- CONFIRMED: there is no input (CLI, env or config) that tells the plugin "someone else already notified".
- Previously UNVERIFIED, now confirmed from the alerter README (HEAD, not version-matched): one notification per pane. "For any 'group' only one notification will ever be shown, replacing previously posted notifications" (`alerter: README.md:208-211`).
- External removal — CONFIRMED: anyone can run `alerter --remove herdr-<sanitized pane>` (`src/notifier.rs:23-37`; `alerter: README.md:224-227`).
- New: `alerter --list <group>` returns JSON for active notifications. An outside party could use it to check whether the plugin already notified for a pane (`alerter: README.md:233-236`).
- `.cleared` marker — CONFIRMED that it is racy, not an API.
  - The script exits early if the marker exists (`src/script.rs:146-149`).
  - The plugin deletes it right before writing and spawning each new script (`src/main.rs:185`, `src/state.rs:201-207`).
  - It writes the marker itself only on a qualifying `pane.focused` (`src/main.rs:125`).
- New: re-notification. herdr re-emits `pane.agent_status_changed` whenever presentation (metadata title, display_agent, state_labels) changes, even when the status does not (`herdr: src/app/api.rs:721-723`). So a pane that stays `blocked` or `done` while its metadata changes produces another notification, which replaces the previous one in the same group.
- New: when a pane goes from `done` to `idle` because the user focused it, the plugin does nothing (`src/event.rs:50`). Removal happens only through the `pane.focused` path or the visibility monitor.
- Upstream levers — CONFIRMED: never report `blocked`; let herdr mark the pane seen; or rely on the plugin's own skip for "focused + bound terminal in front".
- Also relevant: herdr's built-in sound is on by default (`[ui.sound] enabled = true`). It plays Request on Blocked, and Done on a completion that is not suppressed by the active tab (`herdr: src/app/actions.rs:45-64`, `src/config/sound.rs:154-162`).

**Env inheritance (relevant to hame).**
- Confirmed: the plugin runs from herdr's own plugin runtime with an env herdr builds (`herdr: runtime.rs:39-72`), so env vars inherited by stead do not reach it.
- New and important: herdr's Claude hook acts only when `HERDR_ENV=1`, `HERDR_SOCKET_PATH` and `HERDR_PANE_ID` are all set, and it reports to `$HERDR_PANE_ID` (`herdr: src/integration/assets/claude/herdr-agent-state.sh:20-22,34-35`). If stead inherits these from the first pane and launches claude, claude's session would be reported to that pane.
- Inference, not verified at runtime: herdr's screen and process detection sees the pane's foreground process. In a hame View that is hame, not claude.

## Owner's dotfiles (read only) — CONFIRMED

- **Pin:** `mise.toml:42` (`94e8e139…`). herdr is `aqua:herdrdev/herdr` 0.9.5, macOS only (`mise.toml:67`).
- **Install:** `dotfiles/common/herdr/plugin.py:42-49`, Darwin only. Prerequisites are cargo, alerter and xcrun. Provisioning is described at `dotfiles/common/herdr/README.md:176-181`.
- **herdr config:** neither `dotfiles/common/herdr/config.toml` nor `dotfiles/macos/herdr/config.toml.tera` has a `[ui.toast]` or `[ui.sound]` section. The tera file renders the common file and adds `kitty_graphics` and browser keys (`config.toml.tera:1-15`); it is deployed via `mise.macos.toml:144`. The only related key is `open_notification_target = "prefix+o"` (`config.toml:29`).
- **Effective defaults:** `[ui.toast] delivery="off"`, `delay_seconds=1`, `herdr.position="bottom-right"`, `clipboard.enabled=true` (`herdr: src/config/model.rs:61-69,1249-1258,1899-1912`), and `[ui.sound] enabled=true` (`herdr: src/config/sound.rs:154-162`). Delivery options are off, herdr, terminal and system. The settings UI can write `ui.toast.delivery` (`herdr: src/config/write.rs:35-43`).
- UNVERIFIED: the live file on the Mac.
- **Owner's notes:**
  - `dotfiles/common/herdr/README.md:217-221`: use `delivery="herdr"` or `"off"` to avoid duplicates; a click focuses a herdr pane, not necessarily the originating Ghostty window.
  - `README.md:342-344` and `pi-extensions/packages/agent-state/README.md:14-16`: the `blocked`/`done` filter is deliberately unchanged, and `done` means idle and unseen.
- **Claude hooks** (previously UNVERIFIED, now resolved): `mise.toml:265-275` runs `herdr integration install claude` and `python3 dotfiles/common/herdr/agent-detection.py claude` on Darwin. The installed hook reports only the session id and path on `SessionStart` (see §1); I did not read `agent-detection.py`. The `mise.toml` comment says it adds a background-shell rule to herdr's detection.

## Corrections

1. The non-terminal app ignore list also includes `com.apple.notificationcenterui`, not just browsers and Finder (`src/state.rs:191`).
2. On `pane.focused`, the plugin also writes the `.cleared` marker before `alerter --remove` (`src/main.rs:125`).
3. The herdr binary search order is `PATH`, then `~/.local/bin`, `/opt/homebrew/bin`, `/usr/local/bin`, with a bare `herdr` fallback (`src/executable.rs:15,56-63`). herdr sets `HERDR_BIN_PATH` anyway.
4. Under herdr the state dir is `~/.local/state/herdr/plugins/herdr-focus-notify` (or the `$XDG_STATE_HOME` equivalent), not `$TMPDIR`, because herdr always sets `HERDR_PLUGIN_STATE_DIR`.
5. Resolved UNVERIFIED: the `focused` flag is server-wide (`herdr: src/app/creation.rs:334-338`).
6. Resolved UNVERIFIED: alerter group replacement is confirmed (`alerter: README.md:208-211`). `alerter --list` exists as a way to detect an existing notification.
7. Resolved UNVERIFIED: hook-authority rules. An unknown label is always effective. `herdr:claude` + `claude` reports have their state ignored. Other "claude" reports are dropped if they conflict with a detected agent or a recent claude process exit.
8. Added: herdr re-emits `agent_status_changed` on presentation-only changes, so a pane can be re-notified while it stays `blocked` or `done` (`herdr: src/app/api.rs:721-723`).
9. Added: the notification body is the pane's OSC terminal title. `pane.report_metadata` is how to set the event's title, display_agent and state_labels.
10. Added: herdr's Claude hook is session-identity-only and is gated on `HERDR_ENV`, `HERDR_SOCKET_PATH` and `HERDR_PANE_ID`. A stead that inherits these vars would send claude's session report to the wrong pane.
11. Added: herdr's built-in sound is on by default.
12. Resolved UNVERIFIED: the Claude hook content in the dotfiles (`mise.toml:265-275`).
13. Clarified a citation: "Ghostty only gets app activation" comes from the plugin's `README.md:83`, not the dotfiles README.
14. Noted: `README.md:62` overstates the skip. The code requires a matching binding.