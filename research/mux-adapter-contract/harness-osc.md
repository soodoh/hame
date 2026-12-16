# Verified fact sheet: harness-osc (OSC 7501 and 7577 in harness TUIs, herdr hooks when the env vars are absent or stale)

Most of the findings hold up. I corrected about a dozen details (listed at the end), and I filled several UNVERIFIED gaps by running each installed harness in a PTY I controlled. The PTY tests ran in a clean environment with isolated config folders (`env -i`, temp `HOME`, `CLAUDE_CONFIG_DIR`, `PI_CODING_AGENT_DIR`). No `HERDR_*` variables were set and no prompts were sent. The probe script is `/tmp/hame-mux-verify-harness-osc-scripts/probe.py`. Fresh clones and fetched docs are in `/tmp/hame-mux-verify-harness-osc/`.

Path shorthands (same as the findings, all re-checked):
- `CC` = `/home/dev/.local/share/mise/installs/aqua-anthropics-claude-code/2.1.347/claude`
- `PI` = `/home/dev/.local/share/mise/installs/npm-earendil-works-pi-coding-agent/1.10.0/node_modules/@earendil-works/pi-coding-agent`
- `TUI` = `…/1.10.0/node_modules/.mise/@earendil-works+pi-tui@1.10.0/node_modules/@earendil-works/pi-tui/dist`
- `AGY` = `/home/dev/.local/share/mise/installs/http-agy/1.5.28-5974023193100288/agy`
- `HERDR` = `/tmp/hame-mux-verify-harness-osc/herdr` at tag v0.9.5, commit 2ecf19a9
- `HMAIN` = the same clone at `origin/master` fc0f99a5
- `KC` = `/tmp/hame-mux-verify-harness-osc/kimi-code` at 46f3d6b
- `EXT` = `/home/dev/.local/share/dotfiles-repo/pi-extensions/packages/agent-state`
- `CCREPO` = `/tmp/hame-mux-verify-harness-osc/cc`, a clone of anthropics/claude-code

## 1. OSC 7501 per harness

### Claude Code 2.1.347: yes (CONFIRMED)

**Since:** v2.1.295 (`CCREPO`/CHANGELOG.md:4954, under the "## 2.1.295" heading at line 4951).

**2.1.326 fixes:** all three notes sit under "## 2.1.326" (heading at line 2598):
- CHANGELOG.md:2787: idle compaction, and background sessions opened with `claude agents`, `claude attach` or `--resume`.
- CHANGELOG.md:2788: the folder trust prompt now shows as waiting on you.
- CHANGELOG.md:2856: background commands, monitors and MCP tasks are listed, and a session waiting on them shows as working.

**Gate (docs):** "There is nothing to turn on". It checks for support first.
- Source: https://code.claude.com/docs/en/terminal-config.md, section "See session status in your terminal", lines 130-137 of the fetched file.
- Inside tmux: "checks tmux for support instead of your terminal, and `allow-passthrough` has no effect on that" (line 135).
- Opt-out: `CLAUDE_CODE_DISABLE_TERMINAL_TITLE=1` stops both the check and the reports (line 137; env-vars.md:296).
- Background sessions report only while attached, from 2.1.326 (line 136).
- Scope: "each interactive Claude Code session" (line 130).

**Binary strings:** all CONFIRMED.
- The `7501` hits are at byte offsets 101110632, 103321935, 103422510, 108687114 and 108687165.
- These match "…7501;state=clear", "probe: no reply to OSC 7501 ; ? (from 0)", "probe: OSC 7501 reply", "7501;?" and "attach: OSC 7501 reply".
- "state=clear:id=" is at 103288655.
- There are no `7577`, `OSC7577` or `HERDR_` strings.
- Correction: `ZELLIJ` appears twice, not once.
  - At 98553983 it sits in an env-var name list next to `TMUX_PANE` and `WEZTERM_PANE`. What that list is for is UNVERIFIED.
  - At 103321664 it is in a startup telemetry string.
  - Neither is tied to 7501; the PTY test below confirms it has no effect.

**PTY test (new primary evidence):**
- At startup Claude sends `ESC]11;?BEL`, `ESC[c`, `ESC[>0q`, `ESC[?u`, then `ESC]7501;?BEL` followed by its own `ESC[c`.
- With the probe answered first, it sent `ESC]7501;state=blocked:app=claude-code:kind=permission:msg=dHJ1c3QgdGhpcyBmb2xkZXI=BEL` while the folder trust prompt was open. The msg decodes to "trust this folder".
- On SIGTERM it sent `ESC]7501;state=clear BEL`.
- Reports end with BEL.
- On the onboarding theme picker it sent no reports, only the clear on exit.

**Gating results (CONFIRMED by test):**
- With no reply to the probe, nothing was sent.
- With `CLAUDE_CODE_DISABLE_TERMINAL_TITLE=1`, there was no probe and no reports.
- When the DA1 reply arrived about 300 ms before the probe reply, nothing was sent. So it gives up if DA1 wins; this is now CONFIRMED on 2.1.347, not just the lune claim.
- With `TMUX`, `ZELLIJ`+`ZELLIJ_SESSION_NAME`, `STY`, or `HERDR_ENV`/`HERDR_PANE_ID`/`HERDR_SOCKET_PATH` set, the behaviour was identical: same probe and same report.
- Under `TMUX`, the 7501 probe and reports were sent raw, not DCS-wrapped. Only the `OSC 11` query was wrapped in `ESC Ptmux;`.

**Child ids:** UNVERIFIED. The evidence is the "state=clear:id=" string and CHANGELOG.md:2856. I couldn't trigger them without an authenticated session.

**States:** observed `blocked` with `kind=permission`. The docs list working, waiting on you and done. The other states (idle, error, `kind=question` or `auth`, progress, up to 32 children) come only from lune #796 and are UNVERIFIED for 2.1.347.

### pi 1.10.0: yes, root record only (CONFIRMED)

**Code:**
- Root only: `TUI`/program-status.js:3.
- Formatter: sends state, app, kind and msg; kind only when blocked (program-status.js:32-41). The query is ST-terminated `ESC]7501;?ESC\` (line 9).
- The spec URL pi cites is https://www.superlogical.com/rex/docs/build/program-status (line 5).

**Gate:**
- It sends the kitty-keyboard query, the 7501 probe and DA1 together (`TUI`/terminal.js:206-217).
- A probe reply turns reporting on (terminal.js:161-166).
- The last DA1 reply owed ends the wait (terminal.js:218-229).
- `PI_PROGRAM_STATUS=1` forces reports; `=0` turns them off (terminal.js:212-214).

**PTY test:**
- With the probe answered, it sent `state=idle:app=pi`, then `state=clear` on SIGTERM.
- With no reply, or with DA1 answered first, it sent nothing.
- `TMUX` and `HERDR_ENV` made no difference.

**No multiplexer check:** grep finds `TMUX`/`ZELLIJ`/`STY` only in tui-alt-screen.js:195-197 (mouse mode) and terminal-image.js:46 (images). The docs say "tmux and screen do not forward them" (`PI`/docs/terminal-setup.md:262).

**States:** `PI`/dist/modes/interactive/program-status-reporter.js:31-112 and terminal-setup.md:254-260.
- `working`: during a run or compaction. The msg is the session name, or "Compacting context" during compaction.
- `blocked`: with a kind, while a dialog or login waits.
- `done`: the msg is the session name.
- `error`: the first line of the error.
- `idle`: at start or after a cancel.
- `clear`: on stop (terminal.js:372-381).
- `app` is APP_NAME (program-status-reporter.js:95).
- The reporter is constructed only in InteractiveMode (interactive-mode.js:401-402).

### agy 1.5.28: yes (CONFIRMED, with UNVERIFIED gaps now resolved)

**Since:** 1.4.0.
- Embedded changelog in the `AGY` strings dump, line 646838 under "## 1.4.0".
- Release page: `gh release view 1.4.0 -R google-antigravity/antigravity-cli`.
- Env vars: `AGY_CLI_OSC7501=off` turns it off; `=on` is "for a terminal that supports it but doesn't answer the check"; `AGY_CLI_OSC7501_MESSAGES=brief` drops the details.
- Missed in the findings: 1.5.10 (strings line 646503) keeps the status at `working` while background subagents or tasks run; daemon tasks don't count.

**Binary symbols:** CONFIRMED.
- `]7501;?`, `AGY_CLI_OSC7501` and `AGY_CLI_OSC7501_MESSAGES` are present.
- So are `termstatus.ModeFromEnv`, `termstatus.HasBackgroundWork`, `model.programStatus.supportQuery`, `onSupported` and `RootModel.ExitProgramStatus`.
- From the libraries: `ansi.ClearProgramStatusID` and `tea.RequestProgramStatusSupport`.

**PTY test, signed out:**
- The probe is BEL-terminated: `ESC]7501;?BEL`.
- The report was `state=blocked:kind=auth:app=antigravity:msg=U2lnbiBpbiByZXF1aXJlZA==` ("Sign in required"), BEL-terminated.
- On SIGTERM it sent `state=idle:app=antigravity` and no `clear`. This matches the maintainer's comment on google-antigravity/antigravity-cli#1591.

**Gating results:**
- With no reply, nothing was sent.
- With `AGY_CLI_OSC7501=on` and no reply, it reported immediately.
- `TMUX`, `ZELLIJ`+`ZELLIJ_SESSION_NAME`, `STY` and `HERDR_ENV` made no difference. **No multiplexer env gating; this was UNVERIFIED before.**
- Unlike Claude and pi, a probe reply arriving 300 ms late was still accepted. In my captures agy sent no DA1 query at all.
- How it decides "no support" (timeout or another sentinel) is UNVERIFIED. The reporter of issue #2244, a third party, says it races the probe reply against DA1.

**Root or children:** only root records were observed. Child ids remain UNVERIFIED. The 1.5.10 note describes background work being folded into the root `working` state.

## 2. OSC 7577

**pi: yes** (CONFIRMED).
- Gated on `OSC7577_TOKEN` (`TUI`/program-resume.js:11; terminal-setup.md:266).
- It removes the token from its own env at startup, in every mode (`PI`/dist/main.js:494-497; program-resume.js:17-21).
- Reports carry pid, time, argv/cwd or `clear=1`, plus `mac = sha256(body:token)`, ST-terminated (program-resume.js:30-48).
- When it updates or removes the command: terminal-setup.md:264-290.
- The reporter exists only in interactive mode (interactive-mode.js:458-459).

**Claude Code: no** (CONFIRMED; no `7577` strings in `CC`).

**agy: no** (CONFIRMED). There is no `7577;` string. The open feature request google-antigravity/antigravity-cli#1939 asks for it.

**Kimi Code: yes** (new).
- Code: `KC`/packages/pi-tui/src/program-resume.ts:28 and apps/kimi-code/src/tui/controllers/program-resume.ts.
- It deletes `OSC7577_TOKEN` in some entry modes (apps/kimi-code/src/main.ts:6, 11).

**herdr:** no 7577 support in v0.9.5 or in master (`git grep 7577` finds nothing).

**Spec:** https://www.superlogical.com/rex/docs/build/program-resume, section "Feature detection": "supported if the OSC7577_TOKEN environment variable is present. There is no query." It also says a multiplexer "sets its own token for each pane" and "MUST NOT pass on a token from its own environment".

## 3. herdr hooks and inherited `HERDR_*` env vars

### Where the env vars come from (CONFIRMED)

- herdr sets `HERDR_ENV=1` (`HERDR`/src/pane.rs:202; src/main.rs:3-4).
- It sets `HERDR_SOCKET_PATH` (src/integration/env.rs:28-29; src/api/mod.rs:20).
- For managed panes it sets `HERDR_PANE_ID`, in the form `<workspace>:p<n>` (pane.rs:205-215; src/workspace.rs:143-145).
- It strips `CLAUDECODE` and `CLAUDE_CODE_*` child markers from panes (pane.rs:186-197) but not inherited `HERDR_*`.
- So a stead started from a pane inherits all three and passes them on to every harness it starts.

### Claude hook (`HERDR`/src/integration/assets/claude/herdr-agent-state.sh, version 11)

- **Action:** only the `session` action does anything (lines 15-18).
- **Install:** the `SessionStart` hook is added with matcher `^(startup|resume|clear|compact|fork)$` (src/integration/claude_settings.rs:19, 76-82). Correction: lines 44-45 are the table of *legacy hooks to remove*, not the install.
- **Event check:** the script drops anything other than `SessionStart` (lines 53-55).
- **Gates:** `HERDR_ENV=1`, `HERDR_SOCKET_PATH` and `HERDR_PANE_ID` must all be set, and `python3` must exist (lines 20-23). It skips Cursor (line 51) and subagents with an `agent_id` (lines 56-58).
- **What it sends:** `pane.report_agent_session` with pane_id, `source=herdr:claude`, `agent=claude`, seq, agent_session_id, an optional transcript path and session_start_source (lines 68-84).
- **Delivery:** 0.5 s socket timeout; every error is swallowed (lines 88-99).
- **herdr 0.9.5 has no OSC 7501 support** (`grep -r 7501` finds nothing).

**Missed in the findings: this hook is not limited to the TUI.** Claude runs SessionStart hooks in `-p` and Agent SDK sessions too (https://code.claude.com/docs/en/hooks.md lines 1389 and 1492, `initialUserMessage` for `-p`/SDK; line 731, settings hooks run under `-p`). So any Claude process stead starts with inherited `HERDR_*` would report its session, whether it is a headless Thread or a Takeover.

Local state: `~/.claude/settings.json` on this machine has no herdr hook (grep finds nothing).

### Owner's pi extension (`EXT`)

- **Gates:**
  - `createHerdr` needs `HERDR_ENV==="1"`, `HERDR_SOCKET_PATH` and `HERDR_PANE_ID` (herdr.ts:36-40).
  - It returns early if `PI_SUBAGENT_CHILD==="1"` (index.ts:21).
  - Only `ctx.mode==="tui"` instances report (index.ts:113-120, 132-154; README.md:23-27).
- **What it sends:**
  - `pane.report_agent` with the snapshot state (herdr.ts:78-86). The message "Waiting for input or attention" is added when blocked.
  - `pane.report_agent_session` with `session_start_source` set to pi's `event.reason` (herdr.ts:70-77; index.ts:120).
  - Both go out as `source herdr:pi`, `agent pi` (herdr.ts:53-66).
- **Delivery:** first attempt 500 ms timeout, one retry with a **1500 ms timeout**, skipped if a newer report for the same key is queued (herdr.ts:46-51; socket-queue.ts:70-79). Correction: the retry has a 1500 ms timeout; it is not scheduled "at 1500 ms". Any reply data counts as delivered (socket-queue.ts:52).
- **Effect for hame:** if stead runs pi in RPC/JSON/print mode, the extension stays silent. Local `~/.pi/agent/settings.json` lines 14-16 disable herdr's own `herdr-agent-state.ts`, so only `EXT` is active.

### What herdr does with a report (`HERDR`/src/app/api/panes.rs:1554-1645)

**Pane closed or unknown:** `parse_pane_id` returns None and herdr replies `pane_not_found` (panes.rs:1559-1561, 1604-1606; src/app/ids.rs:107-144). Both hooks ignore the reply. A missing socket fails silently in both. CONFIRMED.

**Pane id reuse (was UNVERIFIED, now partly resolved):**
- Within one server run, no:
  - Workspace ids come from a counter that only increases (`NEXT_WORKSPACE_ID`, workspace.rs:104-110).
  - Pane numbers within a workspace only increase (`next_public_pane_number = max(…, n+1)`, workspace.rs:1143-1146).
  - Unregistering doesn't lower the counter (workspace.rs:1148-1150).
- Across a server restart, the pane counter is restored from the snapshot (persist/restore.rs:331-338).
- The workspace counter is re-reserved from the restored workspaces' maximum + 1 (workspace.rs:151-171, called at persist/restore.rs:311). So a workspace closed before the restart whose id was the highest could have its id reissued. This is inferred from the code, UNVERIFIED end to end.

#### Pane still exists but shows a hame View (herdr sees no known agent there, UNVERIFIED)

**`herdr:claude` (session-only, not full-lifecycle):** CONFIRMED.
- `herdr:claude` is not in `full_lifecycle_hook_authority` (src/detect/mod.rs:330-340).
- `known_agent_label_conflicts_with_detected_agent` returns false when no agent is detected (src/terminal/state.rs:1698-1704).
- An owner conflict happens only if the pane holds another source's session (state.rs:1330-1336, 1611-1621).
- Otherwise `persisted_agent_session` becomes the Claude session (state.rs:1660-1670; function at 1461-1690).
- So yes, it reports into a pane that isn't showing Claude.
- Native agent restore is on by default (src/config/model.rs:278) and resumes with `claude --resume <id>`. Source: `HERDR`/docs/next/website/src/content/docs/session-state.mdx:73-95 at the v0.9.5 tag; versioned docs stop at 0.9.3.
- A herdr server restart could therefore relaunch Claude in that pane. Inferred, UNVERIFIED end to end.

**`herdr:pi` (full-lifecycle):** CONFIRMED.
- State reports when pi isn't detected in that pane: herdr stores them as a `pending_replacement_report` and ignores them (state.rs:930-1062).
- Session reports with a recognised `session_start_source` (startup, clear, resume, compact, new, fork, select; state.rs:1419-1424): herdr records `replacement_session_ref` and returns None (state.rs:1526-1584).
- **Partly resolved (was UNVERIFIED):** when a pi process is next detected in that pane, `clear_full_lifecycle_hook_suppression_for_detected_agent` adopts the stored `replacement_session_ref` as `persisted_agent_session`, and the pending state as `hook_authority` (state.rs:1149-1240).
- So a later real pi in that pane can initially pick up the misrouted session. Whether the real pi's own reports then override it is UNVERIFIED.

### Unreleased herdr master (`HMAIN` fc0f99a)

- **Probe reply:** answers the probe with `ESC]7501;?:states=idle,working,done,blocked,error:kinds=permission,question,auth` (src/pane/terminal.rs:46-47).
- **Parsing:** reads only the root record; a non-empty `id` drops the whole report. It keeps only state and app, ignoring kind and msg. idle, done and error all map to Idle (src/pane/osc.rs:540-544, 591-622). CONFIRMED.
- **Release status:** added in 3e31b84e "feat: honor osc 7501 program status (#6349)". It is in the preview tag `preview-2026-12-05-47171967debc` but no stable release (the latest stable is v0.9.5).

## 4. Harnesses that only emit inside a multiplexer

**None of the three the owner runs gates OSC 7501 on multiplexer env vars.** Each decides only by probing its own PTY plus its override env var. PTY-tested with `TMUX`, `ZELLIJ`/`ZELLIJ_SESSION_NAME`, `STY` and `HERDR_ENV` all set or unset:

| Harness | Answer needed | Notes |
|---|---|---|
| Claude Code | probe reply before the DA1 reply | under tmux it probes tmux, sends raw |
| pi | probe reply before the DA1 reply | — |
| agy | probe reply (a late one still worked) | no DA1 query observed |

The override variables:
- Claude has only an opt-out, `CLAUDE_CODE_DISABLE_TERMINAL_TITLE=1`. I found no force-on switch.
- pi: `PI_PROGRAM_STATUS=1` forces reports, `=0` turns them off.
- agy: `AGY_CLI_OSC7501=on` forces reports, `=off` turns them off.

**Kimi Code is the reverse case: off inside a multiplexer unless enabled** (`KC`/packages/pi-tui/src/terminal.ts:309-327).
- If `TMUX`, `STY`, `ZELLIJ` or `ZELLIJ_SESSION_NAME` is set, it doesn't probe and reports only with `PI_PROGRAM_STATUS=1`.
- `REX_SESSION` or `REX_BLOCK` makes it report without probing, unless `PI_PROGRAM_STATUS=0`.
- Under `TMUX` it wraps reports in `ESC Ptmux;…ESC\` (terminal.ts:24-28).
- It doesn't check `HERDR_*`.
- It supports child `id`s (program-status.ts:17-18, 59-65) and uses them (apps/kimi-code/src/tui/controllers/program-status.ts:111).

**What this means for Takeover:** stead owns the PTY. It must answer `OSC 7501 ; ?` before it answers DA1, or set the override variable (Claude has none). Otherwise Claude and pi stay silent; agy also accepted a late reply in testing.

**Spec:** the normative spec is https://www.superlogical.com/rex/docs/build/program-status, revision 0.4 dated 2026-10-10 (see its "Revision history" table). https://mitchellh.com/writing/program-status-osc7501 is the announcement post (2026-10-06) and links to it. The spec says nothing about multiplexers. A program "MAY send reports without querying first" (section "Feature detection").

## Corrections

1. Claude `ZELLIJ` strings: two occurrences (98553983 in an env-var list, 103321664 in telemetry), not one. Neither affects 7501.
2. Claude: "gives up if DA1 arrives first" and "no multiplexer env gating; not DCS-wrapped under tmux" are now CONFIRMED by PTY test on 2.1.347. Observed record: `state=blocked:app=claude-code:kind=permission:msg=…`, BEL-terminated, `clear` on exit.
3. agy multiplexer gating: resolved from UNVERIFIED to "none" (PTY test). Also new: BEL-terminated probe and reports, `kind=auth` observed, a late probe reply still accepted, and the 1.5.10 background-work fix.
4. pi: confirmed by PTY test, including that DA1-first means silence; no line changes. The DA1 handling is at terminal.js:218-229 (the findings said 220-229).
5. Kimi Code also emits OSC 7577. herdr doesn't support 7577 in v0.9.5 or master.
6. claude_settings.rs:44-45 is the legacy-hook removal table; the SessionStart install is at lines 76-82, with the matcher at line 19.
7. The herdr Claude hook also fires in `-p` and Agent SDK sessions (hooks.md:1389, 1492, 731), so headless Claude under stead reports too. This was missing from the findings.
8. pi extension retry: a second attempt with a 1500 ms *timeout*, skipped if a newer report for the same key is queued. It is not a retry "at 1500 ms".
9. Pane id reuse: within one server run, no (counters only go up). Across a restart, the highest closed workspace id can be reissued (inferred).
10. `herdr:pi` misrouted session: herdr adopts it when pi is next detected in that pane (state.rs:1149-1240). This was UNVERIFIED before.
11. herdr 7501 support is in preview tag `preview-2026-12-05-47171967debc`, not only on unreleased main.
12. The native-restore doc citation is now docs/next at the v0.9.5 tag (session-state.mdx:73-95) plus config/model.rs:278.
13. Spec location: the normative spec is superlogical.com rev 0.4 (2026-10-10); the mitchellh.com page is the announcement post.