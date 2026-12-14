# t3-tui

## Agent skills

Skills in `.agents/skills/` (`.claude/skills/` symlinks there) are vendored and pinned in `skills-lock.json`. Put local changes to a skill in `docs/agents/`, never in the skill files.

### Issue tracker

Issues, specs, and wayfinder maps are tracked as GitHub Issues in `soodoh/t3-tui` via the `gh` CLI. See `docs/agents/issue-tracker.md`.

### Triage labels

Default five-role triage vocabulary (`needs-triage`, `needs-info`, `ready-for-agent`, `ready-for-human`, `wontfix`). See `docs/agents/triage-labels.md`.

### Domain docs

Single-context layout (`GLOSSARY.md` and `docs/adr/` at the repo root). See `docs/agents/domain.md`.

### Automation

Automated coding workflows (`triage`, `to-tickets`, `implement`, `pr-lifecycle`, `sweep`, `retro`, `arch-review`) run on the self-hosted T3 Code server from [`soodoh/dotfiles`](https://github.com/soodoh/dotfiles) (`dotfiles/personal/t3/workflows/`). Unlabeled or `needs-triage` issues are triaged automatically, `ready-for-agent` issues are implemented in isolated worktrees, and PRs are reviewed, then wait for the owner to merge (`mergePolicy: "manual"` until this repo has CI). Protected Paths such as `.github/` and the vendored skills always need explicit approval in T3's Needs You queue.
