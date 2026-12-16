# Facts for "Multiplexer adapter contract and the herdr plugin"

Gathered 2026-12-16 for https://github.com/soodoh/hame/issues/26. One researcher per area worked from primary sources at pinned versions, and an independent adversarial verifier re-checked each sheet.

- [herdr.md](herdr.md): herdr 0.9.5 status precedence, `pane.report_agent` holds, `resume_argv`, focus/open APIs, plugins, nesting.
- [focus-notify.md](focus-notify.md): `herdr-focus-notify` at 94e8e13: triggers, text, click-to-focus, dedup levers; the owner's effective herdr notification settings.
- [harness-osc.md](harness-osc.md): OSC 7501 and 7577 from Claude Code 2.1.347, pi 1.10.0 and agy 1.5.28 (PTY-tested), and herdr hooks under inherited `HERDR_*` env.
- [tmux.md](tmux.md): tmux 3.8a focus/open/liveness/metadata, tmux-resurrect and continuum, OSC 7501 on master.

Correction to [Multiplexers and persistent terminals](https://github.com/soodoh/hame/issues/18): herdr **0.9.5 has no OSC 7501 support**. The root-only parser cited there is on herdr master and the preview tag `preview-2026-12-05-47171967debc`, not a stable release.

This branch is never merged.
