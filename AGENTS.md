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

T3 Code workflows from `soodoh/dotfiles` (`dotfiles/personal/t3/workflows/`) drive agents for this repo. Labelling an issue `needs-triage` or `ready-for-agent` starts an agent; a PR that changes `.github/` or the vendored skills always waits for the owner.
