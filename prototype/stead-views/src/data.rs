#![allow(dead_code)]
//! PROTOTYPE fake data. Nothing here is real; it exists to fill the screens.

use ratatui::style::Color;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Harness {
    Claude,
    Pi,
    Agy,
}

impl Harness {
    pub fn tag(self) -> (&'static str, Color) {
        match self {
            Harness::Claude => ("claude", Color::Rgb(217, 119, 87)),
            Harness::Pi => ("pi", Color::Rgb(120, 180, 255)),
            Harness::Agy => ("agy", Color::Rgb(150, 220, 120)),
        }
    }
    pub fn can_steer(self) -> bool {
        !matches!(self, Harness::Agy)
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum Status {
    Working,
    NeedsYou,
    Idle,
    Limited,
    Failed,
}

impl Status {
    pub fn glyph(self) -> (&'static str, Color) {
        match self {
            Status::Working => ("●", Color::Yellow),
            Status::NeedsYou => ("◆", Color::Magenta),
            Status::Idle => ("○", Color::Gray),
            Status::Limited => ("⏸", Color::LightRed),
            Status::Failed => ("✗", Color::Red),
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum Section {
    Pinned,
    Active,
    Archived,
    /// Deleted for good (the prototype only hides it).
    Deleted,
}

#[derive(Clone)]
pub struct ThreadMeta {
    pub id: usize,
    pub title: &'static str,
    pub harness: Harness,
    pub profile: &'static str,
    pub status: Status,
    pub section: Section,
    pub env: &'static str,
    pub branch: &'static str,
    pub age: &'static str,
    pub workflow: bool,
    pub origin: Option<&'static str>,
    pub project: &'static str,
}

pub fn threads() -> Vec<ThreadMeta> {
    use Harness::*;
    use Section::*;
    use Status::*;
    vec![
        ThreadMeta { id: 1, title: "Worktree cleanup races holder exit", harness: Claude, profile: "claude-opus", status: Working, section: Pinned, env: "devbox", branch: "wt/cleanup-race", age: "now", workflow: false, origin: Some("forked from “Refactor holder spool” at turn 4"), project: "stead" },
        ThreadMeta { id: 2, title: "Pick a libghostty-vt build strategy", harness: Pi, profile: "pi-sonnet", status: NeedsYou, section: Active, env: "devbox", branch: "main", age: "3m", workflow: false, origin: None, project: "stead" },
        ThreadMeta { id: 3, title: "Migrate settings schema to steady.toml", harness: Agy, profile: "agy-default", status: Limited, section: Active, env: "devbox", branch: "wt/settings-schema", age: "41m", workflow: false, origin: Some("migrated from agy history (12 Nov)"), project: "stead" },
        ThreadMeta { id: 8, title: "Bench vt snapshot sizes", harness: Claude, profile: "claude-sonnet", status: Idle, section: Active, env: "docker-host", branch: "main", age: "2h", workflow: false, origin: None, project: "stead" },
        ThreadMeta { id: 4, title: "Tidy README install section", harness: Claude, profile: "claude-sonnet", status: Idle, section: Archived, env: "devbox", branch: "main", age: "1d", workflow: false, origin: None, project: "stead" },
        ThreadMeta { id: 5, title: "Refactor holder spool", harness: Claude, profile: "claude-opus", status: Idle, section: Archived, env: "devbox", branch: "wt/spool", age: "2d", workflow: false, origin: None, project: "stead" },
        ThreadMeta { id: 6, title: "implement: #44 steady.toml schema validation", harness: Claude, profile: "workflow-implement", status: Working, section: Active, env: "docker-host", branch: "wt/issue-44", age: "6m", workflow: true, origin: None, project: "stead" },
        ThreadMeta { id: 9, title: "triage: #49 crash on resize", harness: Pi, profile: "workflow-triage", status: Idle, section: Archived, env: "docker-host", branch: "main", age: "1h", workflow: true, origin: None, project: "stead" },
        ThreadMeta { id: 7, title: "Old spike: zellij plugin", harness: Pi, profile: "pi-sonnet", status: Idle, section: Deleted, env: "devbox", branch: "main", age: "3w", workflow: false, origin: None, project: "stead" },
        ThreadMeta { id: 10, title: "abbr-tips binds space in vi normal mode", harness: Claude, profile: "claude-sonnet", status: Idle, section: Active, env: "devbox", branch: "main", age: "20m", workflow: false, origin: None, project: "dotfiles" },
        ThreadMeta { id: 11, title: "Route steady through Traefik", harness: Pi, profile: "pi-sonnet", status: Idle, section: Archived, env: "docker-host", branch: "main", age: "4d", workflow: false, origin: None, project: "homelab" },
    ]
}

pub const HIDDEN_WORKFLOW_THREADS: usize = 811;

#[derive(Clone, Copy, PartialEq)]
pub enum Mark {
    None,
    Takeover,
    External,
    Rewound,
}

#[derive(Clone)]
pub enum Item {
    User(&'static str, Mark),
    Assistant(&'static str, Mark),
    Tool { name: &'static str, detail: &'static str, ok: bool, mark: Mark },
    Subagent { _sid: usize, name: &'static str, status: &'static str, summary: &'static str },
    SessionStart { label: &'static str },
    Fresh,
    Plan { steps: &'static [&'static str] },
    PrCard,
    IssueLink,
    Question { q: &'static str, options: &'static [&'static str] },
    UsageLimit,
}

pub fn log_for(id: usize) -> Vec<Item> {
    use Item::*;
    use Mark::*;
    match id {
        1 => vec![
            SessionStart { label: "session 1 · claude-opus · native (forked log from “Refactor holder spool”)" },
            User("The worktree for an archived thread sometimes survives. Find out why.", None),
            Assistant("Looking at how steady removes worktrees after the holder exits.", None),
            Tool { name: "Read", detail: "crates/steady/src/worktree.rs", ok: true, mark: None },
            Tool { name: "Grep", detail: "\"remove_worktree\" in crates/", ok: true, mark: None },
            Subagent { _sid: 1, name: "Explore: who calls remove_worktree", status: "done · 2m", summary: "3 callers; archive path skips holder-exit wait" },
            Assistant("Tried a lock around removal; reverted, it deadlocked with spool flush.", Rewound),
            Tool { name: "Edit", detail: "crates/steady/src/worktree.rs (+14 −3)", ok: true, mark: Rewound },
            User("(typed in claude TUI) also check the systemd scope path", Takeover),
            Tool { name: "Bash", detail: "cargo test -p steady worktree", ok: false, mark: Takeover },
            Assistant("Ran `git worktree prune` from a shell outside stead.", External),
            SessionStart { label: "session 2 · pi-sonnet · Handoff (budget 12k tokens)" },
            Assistant("Picked up from the handoff summary. The race is archive → remove before holder reaps.", None),
            Fresh,
            SessionStart { label: "session 3 · claude-opus · current" },
            User("Plan the fix.", None),
            Plan { steps: &["Wait on holder exit event before removal", "Retry removal once on EBUSY", "Add regression test with fake holder"] },
            Subagent { _sid: 2, name: "Bash watcher: cargo nextest", status: "running", summary: "41/120 tests" },
            Subagent { _sid: 3, name: "pi-subagents: write regression test", status: "running", summary: "editing tests/worktree.rs" },
            Tool { name: "Edit", detail: "crates/steady/src/worktree.rs (+22 −6)", ok: true, mark: None },
            Tool { name: "Bash", detail: "gh pr create", ok: true, mark: None },
            PrCard,
            IssueLink,
            Assistant("Pushed. Clippy fails on one lint; fixing it now.", None),
        ],
        2 => vec![
            SessionStart { label: "session 1 · pi-sonnet · current" },
            User("How should we build libghostty-vt in CI?", None),
            Tool { name: "WebFetch", detail: "ghostty.org/docs/libghostty", ok: true, mark: None },
            Assistant("Two workable routes. Vendoring Zig is reproducible; prebuilt archives are faster.", None),
            Question { q: "Which build strategy should CI use?", options: &["Vendor Zig 0.15 and build", "Prebuilt archive per target", "Both, prebuilt with Zig fallback"] },
        ],
        3 => vec![
            SessionStart { label: "migrated · agy history 12 Nov (read-only origin)" },
            User("Map T3's settings keys onto steady.toml.", None),
            Assistant("Mapped 34 keys; 12 dropped as power knobs.", None),
            SessionStart { label: "session 2 · agy-default · ACP v2 · current" },
            User("Write the schema module.", None),
            Tool { name: "Edit", detail: "crates/steady/src/settings/schema.rs (+180)", ok: true, mark: None },
            UsageLimit,
        ],
        _ => vec![
            SessionStart { label: "session 1 · current" },
            User("(fake thread body)", None),
            Assistant("Nothing interesting here; open “Worktree cleanup races holder exit” for the full tour.", None),
        ],
    }
}

pub struct SubagentMeta {
    pub sid: usize,
    pub name: &'static str,
    pub harness: Harness,
    pub live: bool,
    pub can_stop: bool,
    pub can_background: bool,
    pub can_steer: bool,
}

pub fn subagents() -> Vec<SubagentMeta> {
    vec![
        SubagentMeta { sid: 1, name: "Explore: who calls remove_worktree", harness: Harness::Claude, live: false, can_stop: false, can_background: false, can_steer: false },
        SubagentMeta { sid: 2, name: "Bash watcher: cargo nextest", harness: Harness::Claude, live: true, can_stop: true, can_background: true, can_steer: false },
        SubagentMeta { sid: 3, name: "pi-subagents: write regression test", harness: Harness::Pi, live: true, can_stop: true, can_background: false, can_steer: true },
    ]
}

pub struct Terminal {
    pub id: usize,
    pub title: &'static str,
    pub thread: Option<usize>,
    pub failed: bool,
    pub lines: &'static [&'static str],
}

pub fn terminals() -> Vec<Terminal> {
    vec![
        Terminal { id: 1, title: "cargo watch -x check", thread: None, failed: false, lines: &["[Running 'cargo check']", "    Checking steady v0.0.0", "    Finished dev in 3.2s", "[Finished running. Exit status: 0]"] },
        Terminal { id: 2, title: "worktree setup · wt/settings-schema", thread: Some(3), failed: true, lines: &["$ mise install && bun install", "mise rust@1.100.1 ✓", "error: lockfile out of date", "setup exited 1"] },
        Terminal { id: 3, title: "bacon clippy", thread: Some(1), failed: false, lines: &["clippy: 1 warning", "  needless_borrow at worktree.rs:88"] },
    ]
}

pub struct Run {
    pub name: &'static str,
    pub state: &'static str,
    pub color: Color,
    pub step: &'static str,
}

pub fn runs() -> Vec<Run> {
    vec![
        Run { name: "implement #44", state: "running", color: Color::Yellow, step: "step 3/5 await-checks" },
        Run { name: "sweep", state: "parked", color: Color::Magenta, step: "ask: close 3 stale issues?" },
        Run { name: "retro (daily)", state: "failed", color: Color::Red, step: "step 2 thread_read: timeout" },
        Run { name: "triage #49", state: "done", color: Color::Green, step: "labelled ready-for-agent" },
    ]
}

pub struct Pr {
    pub num: u32,
    pub title: &'static str,
    pub state: &'static str,
    pub checks: &'static str,
}

pub fn prs() -> Vec<Pr> {
    vec![
        Pr { num: 57, title: "fix(steady): wait for holder exit before worktree removal", state: "open", checks: "✗ clippy · ✓ test · approved" },
        Pr { num: 55, title: "feat(holder): durable spool", state: "merged", checks: "✓" },
    ]
}

pub fn issues() -> Vec<(u32, &'static str, &'static str)> {
    vec![(44, "tmux adapter: focus the right pane", "open"), (49, "crash on resize below 20 cols", "open"), (41, "worktree survives archive", "open")]
}

#[derive(Clone)]
pub struct NeedsYou {
    pub id: usize,
    pub kind: &'static str,
    pub source: &'static str,
    pub text: &'static str,
    pub options: &'static [&'static str],
    pub thread: Option<usize>,
    pub env: &'static str,
}

pub fn needs_you() -> Vec<NeedsYou> {
    vec![
        NeedsYou { id: 1, kind: "Approval", source: "Worktree cleanup races holder exit", text: "git push --force-with-lease origin wt/cleanup-race   (level: ask for git writes)", options: &["y allow once", "a allow for thread", "n deny"], thread: Some(1), env: "devbox" },
        NeedsYou { id: 2, kind: "Question", source: "Pick a libghostty-vt build strategy", text: "Which build strategy should CI use?", options: &["1 vendor Zig", "2 prebuilt", "3 both", "type to answer"], thread: Some(2), env: "devbox" },
        NeedsYou { id: 3, kind: "Run ask", source: "workflow sweep", text: "Close 3 stale issues (#12, #19, #23)?", options: &["y yes", "n no"], thread: None, env: "docker-host" },
    ]
}

pub fn files() -> Vec<&'static str> {
    vec!["crates/steady/src/worktree.rs:88", "crates/steady/src/holder.rs", "crates/steady/src/settings/schema.rs", "crates/stead/src/main.rs", "tests/worktree.rs", "GLOSSARY.md", "docs/adr/0007-one-holder-process-per-terminal-and-harness-process.md"]
}

pub fn envs() -> Vec<(&'static str, &'static str)> {
    vec![("devbox", "local · unix socket"), ("docker-host", "tailnet · wss://steady.docker-host · paired"), ("mac-mini", "ssh steady bridge · offline")]
}

pub fn projects(env: &str) -> Vec<&'static str> {
    match env {
        "docker-host" => vec!["stead", "dotfiles", "homelab"],
        _ => vec!["stead", "dotfiles"],
    }
}

pub fn profiles() -> Vec<(&'static str, &'static str)> {
    vec![("claude-opus", "claude · opus · approvals: ask git writes"), ("claude-sonnet", "claude · sonnet · approvals: auto edits"), ("pi-sonnet", "pi · sonnet · RPC"), ("agy-default", "agy · ACP v2 (v1 fallback)")]
}

/// Settings rows: (key, effective value, source, description)
pub fn env_settings() -> Vec<(&'static str, &'static str, &'static str)> {
    vec![
        ("threads.auto_archive_after", "2h", "environment"),
        ("threads.default_profile", "claude-opus", "default"),
        ("approvals.level", "ask git writes", "environment"),
        ("worktrees.setup_command", "mise install && bun install", "project: stead"),
        ("worktrees.cleanup", "on archive", "default"),
        ("notifications.enabled", "true", "default"),
        ("notifications.webhook", "{secret:ntfy}", "environment"),
        ("titles.profile", "claude-haiku", "environment"),
        ("forge.github", "ambient gh login", "default"),
    ]
}

/// Per-Device settings (client.toml), as decided on the views ticket.
pub fn device_prefs() -> Vec<(&'static str, &'static str, &'static str)> {
    vec![
        ("confirm_destructive", "true  · ask before delete and closing a terminal", ""),
        ("diff.layout", "unified  · or split", ""),
        ("diff.ignore_whitespace", "false", ""),
        ("diff.collapse", "[\"*.lock\", \"Cargo.lock\"]", ""),
        ("sidebar.groups", "[\"pinned\", \"working\", \"active\", \"archived\"]", ""),
        ("sidebar.hide_tagged", "[\"workflow\"]", ""),
        ("keys", "keys.toml  · preset + remaps", ""),
        ("ui", "ui.toml  · statusline, details, mode indicator, harness looks", ""),
    ]
}

/// Models as each harness reports them (display names come from the harness, not stead).
pub fn models(h: Harness) -> &'static [&'static str] {
    match h {
        Harness::Claude => &["Opus 5.5", "Sonnet 5.5", "Haiku 5.5", "Fable 5.2", "Opus 5.5 (Copilot)", "Sonnet 5.5 (Copilot)"],
        Harness::Pi => &["Sonnet 5.5 (Copilot)", "Opus 5.5 (Copilot)", "GPT-5.5 (ChatGPT)", "Gemini 3 Pro"],
        Harness::Agy => &["Gemini 3 Pro", "Gemini 3 Flash", "Claude Opus 5.5"],
    }
}

pub fn efforts(h: Harness) -> &'static [&'static str] {
    match h {
        Harness::Claude => &["low", "medium", "high", "xhigh", "max"],
        Harness::Pi => &["off", "minimal", "low", "medium", "high", "xhigh"],
        Harness::Agy => &["default"],
    }
}

pub const MODES: [&str; 4] = ["Supervised", "Accept edits", "Plan", "Full access"];
/// What Shift-Tab cycles through (Full access is only reachable from the options popup).
pub const MODE_CYCLE: [usize; 3] = [0, 1, 2];

/// Usage of whoever bills the current model, from steady's quota sources.
pub fn usage_for(model: &str, h: Harness) -> (&'static str, &'static str, Option<&'static str>) {
    if model.contains("(Copilot)") {
        ("\u{F09B}", "73%", None)
    } else if model.contains("ChatGPT") {
        ("\u{EC81}", "41%", Some("18%"))
    } else if h == Harness::Agy || model.starts_with("Gemini") {
        ("\u{F1A0}", "100%", Some("64%"))
    } else {
        ("\u{EC82}", "27%", Some("12%"))
    }
}

pub fn history() -> Vec<&'static str> {
    vec!["Plan the fix.", "also check the systemd scope path", "The worktree for an archived thread sometimes survives. Find out why."]
}
