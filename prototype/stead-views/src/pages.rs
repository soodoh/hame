//! PROTOTYPE — throwaway. Answers "what do stead's pages contain, and how do you work in them?"
//! (soodoh/stead#52): Workflows, Pull requests, Issues, Usage and Settings, on the #37 shell.
//!
//! Every page is built into one model (tabs → grouped rows → a detail and keyed actions), and
//! **F3** switches how that model is laid out, so the three layouts can be compared on real
//! content:
//!   A Split   — list left, live detail right (lazygit / k9s)
//!   B Drill   — full-width table; Enter opens the detail as a page; Esc returns (gh-dash / T3)
//!   C Outline — foldable groups like the sidebar; Enter expands the detail inline
//! Fake data; nothing talks to a steady or to GitHub.

use crate::data::*;
use crate::{App, Hit, Obj};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style, Stylize};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Borders, Clear, Paragraph};
use ratatui::Frame;
use std::collections::{HashMap, HashSet};

const DIM: Color = Color::DarkGray;
const ACCENT: Color = Color::Cyan;
const SEL: Color = Color::Rgb(50, 50, 80);
const BAND: Color = Color::Rgb(36, 36, 48);
/// Hit/scroll ids at or above this are group headers (GROUP + first item index).
pub const GROUP: usize = 1_000_000;
const RULE: Color = Color::Rgb(45, 45, 55);
pub const VARIANTS: [&str; 3] = ["A Split", "B Drill", "C Outline"];

// ---------------- model ----------------

#[derive(Clone)]
pub enum Mut {
    StartRun,
    RunState(usize, &'static str),
    Rerun(usize),
    Answer(usize, &'static str),
    Set(&'static str),
    Toggle(&'static str),
    Override(&'static str),
    Clear(&'static str),
    DelStore(&'static str),
    Draft(String),
    Refresh(&'static str),
    Link(u32),
    Device(&'static str),
    PrView,
    CloseThread(usize),
    DeleteThread(usize),
    Comment(u32),
    CloseToggle(u32),
    Viewed(&'static str),
}

#[derive(Clone)]
pub enum Act {
    Toast(String),
    Open(Obj),
    Form(Form),
    Mut(Mut),
}

#[derive(Clone)]
pub struct Field {
    pub label: String,
    pub value: String,
    pub hint: String,
    pub choices: Vec<&'static str>,
    pub secret: bool,
}

fn field(label: &str, value: &str, hint: &str) -> Field {
    Field { label: label.into(), value: value.into(), hint: hint.into(), choices: vec![], secret: false }
}

impl Form {
    pub fn choice(label: &str, value: &str, hint: &str) -> Field {
        field(label, value, hint)
    }
}

#[derive(Clone)]
pub struct Form {
    pub title: String,
    pub note: Vec<String>,
    pub fields: Vec<Field>,
    pub sel: usize,
    pub submit: Mut,
    pub ok: &'static str,
    pub error: Option<String>,
}

pub struct Item {
    pub group: String,
    pub cols: Vec<Span<'static>>,
    pub detail: Vec<Line<'static>>,
    pub acts: Vec<(char, &'static str, Act)>,
}

pub struct Tab {
    pub name: String,
    pub note: String,
    pub items: Vec<Item>,
    pub acts: Vec<(char, &'static str, Act)>,
}

#[derive(Clone)]
pub struct RunD {
    pub id: usize,
    pub wf: &'static str,
    pub subject: String,
    pub state: &'static str,
    pub step: usize,
    pub age: &'static str,
    pub trigger: String,
    pub version: &'static str,
    pub env: &'static str,
}

pub struct PState {
    /// Outline: the group header under the cursor, if the cursor is on one.
    pub group_sel: Option<String>,
    pub variant: usize,
    pub drill: bool,
    pub expanded: Option<usize>,
    pub folded: HashSet<String>,
    pub runs: Vec<RunD>,
    /// Environment-scope edits made in the prototype.
    pub set: HashMap<&'static str, String>,
    /// Project overrides (Project: stead) added (Some) or cleared (None) in the prototype.
    pub proj: HashMap<&'static str, Option<String>>,
    pub store_del: HashSet<&'static str>,
    pub form: Option<Form>,
    pub used: bool,
    pub env: usize,
    pub cas_tripped: bool,
    pub refreshed: HashSet<&'static str>,
    pub linked: HashSet<u32>,
    pub next_run: usize,
    /// PR detail view: Summary, Timeline, Code.
    pub pr_view: usize,
    /// Comments added in the prototype, per PR or issue number.
    pub comments: HashMap<u32, Vec<String>>,
    pub closed: HashSet<u32>,
    pub viewed: HashSet<&'static str>,
}

impl PState {
    pub fn new() -> Self {
        PState { group_sel: None, variant: 2, drill: false, expanded: None, folded: HashSet::new(), runs: runs0(), set: HashMap::new(), proj: HashMap::new(), store_del: HashSet::new(), form: None, used: false, env: 0, cas_tripped: false, refreshed: HashSet::new(), linked: HashSet::new(), next_run: 820, pr_view: 0, comments: HashMap::new(), closed: HashSet::new(), viewed: HashSet::new() }
    }
}

pub fn is_page(o: &Obj) -> bool {
    matches!(o, Obj::Workflows | Obj::Prs | Obj::Issues | Obj::Usage | Obj::Settings)
}

// ---------------- helpers ----------------

fn c(s: impl Into<String>, w: usize, col: Color) -> Span<'static> {
    let s: String = s.into();
    let n = s.chars().count();
    // one trailing space separates columns
    let t = if n > w { format!("{}… ", s.chars().take(w.saturating_sub(1)).collect::<String>()) } else { format!("{s}{} ", " ".repeat(w - n)) };
    Span::raw(t).fg(col)
}
fn h(s: &str) -> Line<'static> {
    Line::from(s.to_uppercase()).fg(Color::Gray).bold()
}
fn kv(k: &str, v: impl Into<String>) -> Line<'static> {
    Line::from(vec![format!("{k:<13}").fg(DIM), Span::raw(v.into())])
}
fn kvc(k: &str, v: Vec<Span<'static>>) -> Line<'static> {
    let mut s = vec![format!("{k:<13}").fg(DIM)];
    s.extend(v);
    Line::from(s)
}
fn blank() -> Line<'static> {
    Line::from("")
}
fn look(app: &App, hn: Harness) -> Span<'static> {
    let l = &app.ui.looks[hn.tag().0];
    format!("{} ", l.icon).fg(l.color)
}
fn thread_line(app: &App, id: usize) -> Line<'static> {
    let t = app.thread(id);
    let (g, gc) = t.status.glyph();
    Line::from(vec!["  ↳ ".fg(DIM), look(app, t.harness), t.title.to_string().fg(Color::White), format!("  {g}").fg(gc), format!(" {} · {}", t.env, t.age).fg(DIM)])
}
fn confirm(title: &str, note: &str, m: Mut) -> Act {
    Act::Form(Form { title: title.into(), note: vec![note.into()], fields: vec![], sel: 0, submit: m, ok: "Confirm", error: None })
}
fn bar(pct_used: u16, w: usize, used_view: bool) -> Vec<Span<'static>> {
    let shown = if used_view { pct_used } else { 100 - pct_used };
    let fill = (shown as usize * w + 50) / 100;
    let col = if pct_used >= 100 { Color::Red } else if pct_used >= 80 { Color::Yellow } else { Color::Green };
    vec![Span::raw("█".repeat(fill)).fg(col), Span::raw("░".repeat(w - fill)).fg(RULE)]
}

// ---------------- workflows ----------------

fn runs0() -> Vec<RunD> {
    let r = |id, wf, subject: &str, state, step, age, trigger: &str, version, env| RunD { id, wf, subject: subject.into(), state, step, age, trigger: trigger.into(), version, env };
    vec![
        r(812, "implement", "#44 steady.toml schema validation", "running", 2, "12m", "started by triage run 809", "a1f3c9", "docker-host"),
        r(806, "pr-lifecycle", "PR #57 wait for holder exit", "waiting", 3, "1h", "started by implement run 790", "77b0e2", "docker-host"),
        r(811, "sweep", "daily 03:00", "ask", 1, "9h", "daily 03:00 (local)", "9f3e1a", "docker-host"),
        r(810, "retro", "daily 09:00", "paused", 0, "3h", "daily 09:00 (local)", "c41d07", "docker-host"),
        r(804, "implement", "#38 holder protocol version", "held", 2, "8h", "started by triage run 800", "a1f3c9", "docker-host"),
        r(801, "pr-lifecycle", "PR #53 terminal tabs", "stopped", 3, "1d", "started by implement run 797", "77b0e2", "docker-host"),
        r(813, "implement", "#41 worktree survives archive", "pool", 0, "4m", "started by triage run 808", "a1f3c9", "docker-host"),
        r(807, "arch-review", "every 7d", "sleep", 1, "5h", "every 7d", "e0aa51", "docker-host"),
        r(809, "triage", "#49 crash on resize below 20 cols", "done", 3, "14m", "every 5m", "3c2d1e", "docker-host"),
        r(795, "to-tickets", "#38 terminal tabs map", "cancelled", 1, "2d", "stead workflow start", "51be90", "docker-host"),
    ]
}

/// (step name, kind) per workflow; kinds: step, agent, ask, wait, sleep, start
fn steps(wf: &str) -> Vec<(&'static str, &'static str)> {
    match wf {
        "implement" => vec![("provision-worktree", "step"), ("plan", "agent"), ("implement", "agent"), ("open-pr", "step"), ("lifecycle", "start")],
        "pr-lifecycle" => vec![("await-checks", "wait"), ("review-1", "agent"), ("fix-1", "agent"), ("await-checks-2", "wait"), ("merge-ask", "ask"), ("merge", "step")],
        "sweep" => vec![("list-stale", "step"), ("confirm-close", "ask"), ("close", "step")],
        "retro" => vec![("collect", "step"), ("summarize", "agent"), ("post", "step")],
        "triage" => vec![("read-issue", "step"), ("classify", "agent"), ("label", "step"), ("start-implement", "start")],
        "arch-review" => vec![("scan", "agent"), ("resume-after-reset", "sleep"), ("report", "agent")],
        _ => vec![("draft-map", "agent"), ("file-tickets", "step")],
    }
}

fn run_group(s: &str) -> &'static str {
    match s {
        "ask" | "held" => "Needs you",
        "running" => "Running",
        "waiting" | "pool" | "sleep" | "paused" => "Waiting",
        _ => "Finished",
    }
}

fn run_state(r: &RunD) -> (String, Color) {
    match r.state {
        "running" => ("● running".into(), Color::Yellow),
        "ask" => ("◆ ask".into(), Color::Magenta),
        "paused" => ("↻ retrying".into(), Color::LightRed),
        "held" => ("■ held".into(), Color::Red),
        "stopped" => ("◼ stopped".into(), Color::Yellow),
        "waiting" => ("◌ checks".into(), Color::LightBlue),
        "pool" => ("◌ pool".into(), Color::LightBlue),
        "sleep" => ("◌ sleeping".into(), Color::LightBlue),
        "done" => ("✓ done".into(), Color::Green),
        _ => ("⊘ cancelled".into(), DIM),
    }
}

fn run_now(r: &RunD) -> String {
    let st = steps(r.wf);
    let name = st.get(r.step).map(|s| s.0).unwrap_or("");
    match r.state {
        "running" => format!("{name} · step {}/{}", r.step + 1, st.len()),
        "ask" => "Close 3 stale issues (#12, #19, #23)?".into(),
        "paused" => "retry 2/10 at 12:40 · TypeError at retro.ts:88".into(),
        "held" => "retries spent · no model quota for 7h".into(),
        "stopped" => "handed off: CI fix budget spent (2/2)".into(),
        "waiting" => "PR #57 checks · 2/5 pending".into(),
        "pool" => "queued for pool agents (3/3 held)".into(),
        "sleep" => "resumeAfter usage reset · 14:00".into(),
        "done" => "labelled ready-for-agent · started implement".into(),
        _ => "cancelled by you".into(),
    }
}

fn run_item(app: &App, i: usize, r: &RunD) -> Item {
    let (sw, sc) = run_state(r);
    let st = steps(r.wf);
    let mut d = vec![
        Line::from(vec![format!("{} ", r.wf).bold(), r.subject.clone().fg(Color::White), "   ".into(), sw.clone().fg(sc).bold()]),
        Line::from(format!("run {} · v {} · {} · {} ago", r.id, r.version, r.env, r.age)).fg(DIM),
        Line::from(format!("trigger: {}", r.trigger)).fg(DIM),
        blank(),
        h("Steps"),
    ];
    let thread_for = |name: &str| -> Option<usize> {
        match (r.wf, name) {
            ("implement", "plan" | "implement") if r.id == 812 => Some(6),
            ("pr-lifecycle", "review-1" | "fix-1") => Some(1),
            ("triage", "classify") => Some(9),
            _ => None,
        }
    };
    for (n, (name, kind)) in st.iter().enumerate() {
        let finished = r.state == "done" || n < r.step;
        let here = n == r.step && !matches!(r.state, "done" | "cancelled" | "stopped");
        let (g, gc) = if finished {
            ("✓", Color::Green)
        } else if here {
            match r.state {
                "paused" | "held" => ("✗", Color::Red),
                "stopped" => ("◼", Color::Yellow),
                "ask" => ("◆", Color::Magenta),
                "running" => ("●", Color::Yellow),
                _ => ("◌", Color::LightBlue),
            }
        } else if r.state == "cancelled" && n == r.step {
            ("⊘", DIM)
        } else if r.state == "stopped" && n == r.step {
            ("◼", Color::Yellow)
        } else {
            ("○", DIM)
        };
        let dur = if finished { ["4s", "2m10s", "41s", "6m02s", "1s", "12s"][n % 6].to_string() } else if here && r.state == "running" { "9m…".into() } else { String::new() };
        let kindc = match *kind {
            "agent" => Color::LightMagenta,
            "ask" => Color::Magenta,
            "wait" | "sleep" => Color::LightBlue,
            _ => DIM,
        };
        let link = if *kind == "agent" && (finished || here) && thread_for(name).is_some() { "↳ thread".fg(ACCENT) } else { "".into() };
        let line = Line::from(vec![format!(" {g} ").fg(gc), c(*name, 20, if here { Color::White } else { Color::Gray }), c(*kind, 7, kindc), c(dur, 8, DIM), link]);
        d.push(if here { line.bg(Color::Rgb(30, 30, 40)) } else { line });
        if here {
            if let Some(t) = thread_for(name) {
                d.push(thread_line(app, t));
            }
        }
    }
    d.push(blank());
    match r.state {
        "ask" => {
            d.push(h("Ask"));
            d.push(Line::from(" ◆ Close 3 stale issues (#12, #19, #23)? ".fg(Color::Black).bg(Color::Magenta)));
            d.push(Line::from("   #12 zellij layout (41d idle) · #19 OpenTUI spike (38d) · #23 vt100 bug (33d)").fg(DIM));
            d.push(Line::from(vec!["   ".into(), "[y]".fg(Color::Yellow), " yes  ".into(), "[n]".fg(Color::Yellow), " no   · also in Needs you".fg(DIM)]));
            d.push(blank());
        }
        "paused" => {
            d.push(h("Error · pause 2 of 10"));
            d.push(Line::from(" TypeError: Cannot read properties of undefined (reading 'nodes')").fg(Color::Red));
            d.push(Line::from("   at collect (retro.ts:88:31)        ← source-mapped").fg(DIM));
            d.push(Line::from("   at run (retro.ts:41:9)").fg(DIM));
            d.push(Line::from(" Paused, nothing lost. The step runs again at 12:40 (resumeAfter: 5m 20m 80m …, 7h in all).").fg(Color::Yellow));
            d.push(Line::from(" When the schedule runs out the Run is held and lands in Needs you.").fg(DIM));
            d.push(blank());
        }
        "held" => {
            d.push(h("Error · held after 10 pauses"));
            d.push(Line::from(" Error: Timed out waiting for available model quota").fg(Color::Red));
            d.push(Line::from("   at waitForAvailableRoute (_lib/stages/shared.ts:301:11)").fg(DIM));
            d.push(Line::from(" Retries are spent, so the Run waits for you: R resumes (the step runs again),").fg(Color::Yellow));
            d.push(Line::from(" U resumes on the newest source, c cancels (onEnd runs).").fg(Color::Yellow));
            d.push(blank());
        }
        "stopped" => {
            d.push(h("Stopped by the workflow"));
            d.push(Line::from(" stop(\"CI fix budget spent (2/2): handed off to human\")").fg(Color::Yellow));
            d.push(Line::from(" A handled ending, not a failure: onEnd labelled #53 ready-for-human and wrote a run note.").fg(DIM));
            d.push(blank());
        }
        "pool" => {
            d.push(h("Pools"));
            d.push(Line::from(" agents  3/3 held · this run is 1st in the queue").fg(Color::LightBlue));
            d.push(blank());
        }
        "waiting" => {
            d.push(h("Waiting on"));
            d.push(Line::from(" PR #57 checks: ✓ test ✓ fmt ✓ deny · ● clippy ● nextest").fg(Color::LightBlue));
            d.push(blank());
        }
        "sleep" => {
            d.push(h("Sleeping"));
            d.push(Line::from(" until 14:00, when Google's 5h window resets (resumeAfter)").fg(Color::LightBlue));
            d.push(blank());
        }
        "running" => {
            d.push(h("Pools"));
            d.push(Line::from(" agents  holds 1 of 3").fg(DIM));
            d.push(blank());
        }
        _ => {}
    }
    d.push(h("Log"));
    for l in match r.state {
        "paused" => vec!["09:00:02 collect    fetching merged PRs since 2026-12-15", "09:00:04 collect    ✗ TypeError (see Error) · paused, retry at 09:05", "09:05:01 collect    ✗ TypeError · paused, retry at 09:25"],
        "done" => vec!["12:01:10 classify   bug, small, has repro", "12:01:44 label      +ready-for-agent", "12:01:45 start      implement run 812"],
        _ if r.wf == "implement" && r.step > 0 => vec!["11:58:20 plan       4 tasks".to_string(), "12:03:41 implement  cargo nextest: 118/120".into(), "12:09:12 implement  fixing 2 failures".into()].leak().iter().map(|s| s.as_str()).collect(),
        _ => st.iter().take(r.step.max(1)).enumerate().map(|(n, (name, _))| &*format!("1{n}:0{n}:12 {name:<12} {}", if n < r.step { "ok" } else { "started" }).leak()).collect(),
    } {
        d.push(Line::from(format!(" {l}")).fg(DIM));
    }
    let mut acts: Vec<(char, &'static str, Act)> = vec![];
    let cur_thread = st.get(r.step).and_then(|(n, _)| thread_for(n)).or(if r.wf == "pr-lifecycle" { Some(1) } else if r.wf == "triage" { Some(9) } else { None });
    if let Some(t) = cur_thread {
        acts.push(('t', "thread", Act::Open(Obj::Thread(t))));
    }
    match r.state {
        "ask" => {
            acts.push(('y', "yes", Act::Mut(Mut::Answer(i, "yes"))));
            acts.push(('n', "no", Act::Mut(Mut::Answer(i, "no"))));
        }
        "paused" | "held" => {
            acts.push(('R', if r.state == "paused" { "retry now" } else { "resume" }, Act::Mut(Mut::RunState(i, "resume"))));
            acts.push(('U', "resume on newest", Act::Mut(Mut::RunState(i, "latest"))));
            acts.push(('e', if r.wf == "retro" { "edit retro.ts" } else { "edit implement.ts" }, Act::Open(Obj::External("nvim +88 ~/.config/stead/workflows/retro.ts".into(), "editor".into()))));
        }
        "done" | "cancelled" | "stopped" => acts.push(('r', "rerun", Act::Mut(Mut::Rerun(i)))),
        _ => {}
    }
    if !matches!(r.state, "done" | "cancelled" | "stopped") {
        acts.push(('c', "cancel", confirm(&format!("Cancel {} {}?", r.wf, r.subject), "Runs its onEnd handlers. Threads it launched keep their history and stop.", Mut::RunState(i, "cancel"))));
    }
    acts.push(('l', "logs", Act::Open(Obj::External(format!("stead workflow logs {} | $PAGER", r.id), "pager".into()))));
    Item { group: run_group(r.state).into(), cols: vec![c(sw, 11, sc), c(r.wf, 13, Color::White), c(r.subject.clone(), 34, Color::Gray), c(run_now(r), 40, DIM), c(r.age, 4, DIM)], detail: d, acts }
}

fn start_form(wf: &'static str, subject: &str) -> Form {
    let mut wff = field("workflow", wf, "←/→ choose");
    wff.choices = vec!["implement", "to-tickets", "arch-review", "triage", "pr-lifecycle"];
    Form {
        title: "Start a Run".into(),
        note: vec!["The fields come from the workflow's input schema (s.object …), and steady checks the input before the Run starts.".into()],
        fields: vec![wff, field("issue", subject, "s.number() · required"), field("repo", "soodoh/stead", "s.string() · defaults to the Project"), field("environment", "docker-host", "where the Run and its agent steps run")],
        sel: 1,
        submit: Mut::StartRun,
        ok: "Start",
        error: None,
    }
}

fn workflows(app: &App) -> Vec<Tab> {
    let pg = &app.pg;
    let mut runs: Vec<(usize, &RunD)> = pg.runs.iter().enumerate().collect();
    let order = ["Needs you", "Running", "Waiting", "Finished"];
    runs.sort_by_key(|(_, r)| order.iter().position(|g| *g == run_group(r.state)));
    let run_items: Vec<Item> = runs.iter().map(|(i, r)| run_item(app, *i, r)).collect();

    let wfs: [(&'static str, &str, &str, &str, &str, &str); 7] = [
        ("sweep", "daily 03:00", "tomorrow 03:00", "9f3e1a", "tsc", "✓✓✓◆"),
        ("triage", "every 5m", "12:15", "3c2d1e", "ok", "✓✓✓✓✓"),
        ("implement", "started by triage", "—", "a1f3c9", "ok", "✓✓●◌"),
        ("pr-lifecycle", "started by implement", "—", "77b0e2", "ok", "✓✓✓◌"),
        ("retro", "daily 09:00", "tomorrow 09:00", "c41d07", "ok", "✓✓✓■"),
        ("arch-review", "every 7d", "Mon 09:00", "e0aa51", "ok", "✓◌"),
        ("to-tickets", "on demand", "—", "51be90", "ok", "✓⊘"),
    ];
    let wf_items = wfs
        .iter()
        .map(|(n, trig, next, v, tc, hist)| {
            let bad = *tc == "tsc";
            let scheduled = trig.starts_with("every") || trig.starts_with("daily");
            let mut d = vec![
                Line::from(vec![format!("{n}.ts").bold(), if bad { "   ✗ type-check failed".fg(Color::Red) } else { "   ✓ type-checked".fg(Color::Green) }]),
                Line::from(format!("~/.config/stead/workflows/{n}.ts · imports _lib/forge.ts, _lib/agents.ts")).fg(DIM),
                blank(),
                kv("trigger", *trig),
                kv("next", *next),
                kv("version", format!("{v} (active){}", if *n == "implement" { " · 1 run pinned to b7e44d" } else { "" })),
                kvc("recent", vec![Span::raw(hist.to_string()).fg(Color::Green)]),
                kv("input", match *n {
                    "implement" => "s.object({ issue: s.number(), repo: s.string() })",
                    "pr-lifecycle" => "s.object({ pr: s.number(), repo: s.string() })",
                    "to-tickets" => "s.object({ map: s.number() })",
                    _ => "none (scheduled)",
                }),
                kv("tests", "stead workflow test: 6 passed · 4m ago"),
            ];
            if bad {
                d.push(blank());
                d.push(h("Type-check"));
                d.push(Line::from(" sweep.ts:31:18  TS2339 Property 'staleDays' does not exist on type 'SweepConfig'.").fg(Color::Red));
                d.push(Line::from(" sweep.ts:57:5   TS2554 Expected 2 arguments, but got 1.").fg(Color::Red));
                d.push(Line::from(" The last good version (9f3e1a) keeps running and triggering. Also in Needs you.").fg(Color::Yellow));
            }
            let start = if scheduled {
                Act::Form(Form { title: format!("Run {n} now?"), note: vec!["A manual start doesn't move the schedule.".into()], fields: vec![], sel: 0, submit: Mut::StartRun, ok: "Start", error: None })
            } else {
                Act::Form(start_form(n, if *n == "implement" { "44" } else { "" }))
            };
            Item {
                group: if bad { "Failing type-check".into() } else if scheduled { "Scheduled".into() } else { "Started by runs or by hand".into() },
                cols: vec![c(if bad { "✗" } else { "✓" }, 1, if bad { Color::Red } else { Color::Green }), c(*n, 13, Color::White), c(*trig, 21, Color::Gray), c(format!("next {next}"), 20, DIM), c(*hist, 6, Color::Green), c(*v, 7, DIM)],
                detail: d,
                acts: vec![('s', if scheduled { "run now" } else { "start" }, start), ('e', "edit", Act::Open(Obj::External(format!("nvim ~/.config/stead/workflows/{n}.ts"), "editor".into()))), ('T', "test", Act::Toast(format!("stead workflow test {n}: 6 passed (in-memory steady, scripted agents and clock)")))],
            }
        })
        .collect();

    let pools = [("agents", 3, 3, vec!["implement 812 · implement", "arch-review 807 · scan", "pr-lifecycle 806 · review-1"], vec!["implement 813"]), ("reviews", 1, 2, vec!["pr-lifecycle 806 · review-1"], vec![])];
    let pool_items = pools
        .into_iter()
        .map(|(n, held, cap, holders, queue)| {
            let full = held == cap;
            let mut d = vec![Line::from(vec![format!("pool {n}").bold(), format!("   {held}/{cap} held").fg(if full { Color::Yellow } else { Color::Green })]), Line::from(format!("within(\"{n}\", {{ concurrency: {cap} }}) · durable across restarts")).fg(DIM), blank(), h("Held by")];
            d.extend(holders.iter().map(|x| Line::from(format!("  ● {x}"))));
            d.push(blank());
            d.push(h("Queue"));
            if queue.is_empty() {
                d.push(Line::from("  empty").fg(DIM));
            }
            d.extend(queue.iter().map(|x| Line::from(format!("  ◌ {x}")).fg(Color::LightBlue)));
            Item { group: "Pools".into(), cols: vec![c(n, 10, Color::White), c(format!("{held}/{cap}"), 5, if full { Color::Yellow } else { Color::Green }), c(format!("{} queued", queue.len()), 10, DIM)], detail: d, acts: vec![] }
        })
        .collect();

    let store: [(&'static str, &str, &str, &str); 5] = [
        ("triage/last-seen", "\"2026-12-16T12:10:00Z\"", "triage run 809 · step read-issue", "12m"),
        ("triage/skipped", "[12, 19, 23]", "triage run 801 · step classify", "2h"),
        ("retro/streak", "4", "retro run 802 · step post", "1d"),
        ("sweep/stale-days", "30", "you · stead workflow store set", "6d"),
        ("implement/attempts/41", "{ \"count\": 2, \"last\": \"pool timeout\" }", "implement run 799 · step provision-worktree", "1d"),
    ];
    let store_items = store
        .iter()
        .filter(|(k, ..)| !pg.store_del.contains(k))
        .map(|(k, v, by, age)| Item {
            group: k.split('/').next().unwrap_or("").to_string(),
            cols: vec![c(*k, 24, Color::White), c(*v, 30, Color::Gray), c(*age, 4, DIM)],
            detail: vec![Line::from(k.to_string()).bold(), blank(), kv("value", *v), kv("written by", *by), kv("when", format!("{age} ago")), kv("schema", "checked on write against the key's s.* schema")],
            acts: vec![('E', "edit", Act::Toast("Opens the value in $EDITOR; steady checks it against the schema on save".into())), ('d', "delete", confirm(&format!("Delete {k}?"), "Runs that read it get undefined next time.", Mut::DelStore(k)))],
        })
        .collect();

    let need = pg.runs.iter().filter(|r| matches!(r.state, "ask" | "held")).count();
    vec![
        Tab { name: format!("Runs {}", pg.runs.len()), note: format!("{need} need you · Runs on every Environment you're connected to"), items: run_items, acts: vec![('s', "start a run", Act::Form(start_form("implement", "")))] },
        Tab { name: "Workflows 7".into(), note: "Top-level files in $XDG_CONFIG_HOME/stead/workflows on docker-host. Hot-reloaded; a file that fails tsc never activates.".into(), items: wf_items, acts: vec![('r', "reload", Act::Toast("stead workflow reload: 7 loaded, 1 kept on its last good version".into()))] },
        Tab { name: "Pools 2".into(), note: "Durable concurrency limits shared across runs".into(), items: pool_items, acts: vec![] },
        Tab { name: "Store".into(), note: "The global key-value Store that workflows read and write".into(), items: store_items, acts: vec![] },
    ]
}

// ---------------- forge ----------------

struct PrD {
    n: u32,
    title: &'static str,
    state: &'static str,
    author: &'static str,
    branch: &'static str,
    checks: (u8, u8, u8, &'static str),
    review: &'static str,
    merge: &'static str,
    threads: Vec<usize>,
    issues: Vec<u32>,
    run: Option<&'static str>,
    age: &'static str,
}

fn prs_d() -> Vec<PrD> {
    vec![
        PrD { n: 57, title: "fix(steady): wait for holder exit before worktree removal", state: "open", author: "soodoh", branch: "wt/cleanup-race", checks: (4, 1, 0, "clippy"), review: "approved", merge: "blocked: 1 failing check", threads: vec![1], issues: vec![41], run: Some("pr-lifecycle 806 · await-checks-2"), age: "2h" },
        PrD { n: 56, title: "docs(adr): one holder process per terminal", state: "open", author: "soodoh", branch: "docs/holder-adr", checks: (5, 0, 0, ""), review: "review required", merge: "clean", threads: vec![], issues: vec![], run: None, age: "1d" },
        PrD { n: 58, title: "feat(settings): validate steady.toml against the schema", state: "draft", author: "stead-bot", branch: "stead/issue-44-3f1a", checks: (2, 0, 3, ""), review: "—", merge: "draft", threads: vec![6], issues: vec![44], run: Some("implement 812 · implement"), age: "6m" },
        PrD { n: 55, title: "feat(holder): durable spool", state: "merged", author: "soodoh", branch: "wt/spool", checks: (5, 0, 0, ""), review: "approved", merge: "merged 1d ago", threads: vec![5], issues: vec![], run: None, age: "1d" },
        PrD { n: 54, title: "ci(docs): check GLOSSARY.md and ADR format", state: "merged", author: "stead-bot", branch: "stead/issue-49-58a5", checks: (5, 0, 0, ""), review: "approved", merge: "merged 2d ago", threads: vec![9], issues: vec![49], run: None, age: "2d" },
    ]
}

fn pr_checks(p: &PrD) -> (String, Color) {
    let (ok, bad, run, _) = p.checks;
    if bad > 0 {
        (format!("✗ {bad} failing"), Color::Red)
    } else if run > 0 {
        (format!("● {run} running"), Color::Yellow)
    } else {
        (format!("✓ {ok}"), Color::Green)
    }
}

fn prs_page(app: &App) -> Vec<Tab> {
    let items: Vec<Item> = prs_d()
        .into_iter()
        .map(|p| {
            let (cw, cc) = pr_checks(&p);
            let mut threads = p.threads.clone();
            if app.pg.linked.contains(&p.n) {
                threads.push(2);
            }
            let state = if app.pg.closed.contains(&p.n) { "closed" } else { p.state };
            let mut d = vec![
                Line::from(vec![format!("#{} ", p.n).fg(Color::Green).bold(), p.title.to_string().bold()]),
                Line::from(format!("{state} · {} → main · by {} · {}", p.branch, p.author, p.age)).fg(DIM),
                link(&format!("https://github.com/soodoh/stead/pull/{}", p.n)),
                blank(),
                view_tabs(app.pg.pr_view),
                blank(),
            ];
            match app.pg.pr_view {
                1 => pr_timeline(&mut d, &p, app),
                2 => pr_code(&mut d, app),
                _ => {
                    d.push(h("Description"));
                    for l in ["Steady removed a worktree while its holder was still exiting, so the holder's", "cwd vanished and it crashed. Wait for every holder in the worktree to exit", "first, with a 10 s cap, then remove it.", "", "Closes #41."] {
                        d.push(Line::from(format!("  {l}")).fg(Color::Gray));
                    }
                    d.push(blank());
                    d.push(h("Checks"));
                    for (name, ok) in [("test", "✓"), ("fmt", "✓"), ("deny", "✓"), ("nextest", "✓"), ("clippy", if p.checks.1 > 0 { "✗" } else { "✓" })].iter().take((p.checks.0 + p.checks.1) as usize) {
                        let bad = *ok == "✗";
                        d.push(Line::from(vec![format!("  {ok} ").fg(if bad { Color::Red } else { Color::Green }), format!("{name:<10}").into(), if bad { "required · f fixes it in the linked thread".fg(Color::Red) } else { "required".fg(DIM) }]));
                    }
                    d.push(blank());
                    d.push(kv("review", p.review));
                    d.push(kv("reviewers", "soodoh (approved) · stead-bot (commented)"));
                    d.push(kv("labels", "bug"));
                    d.push(kv("mergeable", p.merge));
                }
            }
            if !p.issues.is_empty() {
                d.push(kv("closes", p.issues.iter().map(|i| format!("#{i}")).collect::<Vec<_>>().join(", ")));
            }
            if let Some(r) = p.run {
                d.push(kvc("workflow", vec![Span::raw(r).fg(Color::LightMagenta)]));
            }
            if app.pg.pr_view == 0 {
                d.push(blank());
                d.push(h("Threads"));
                if threads.is_empty() {
                    d.push(Line::from("  none yet · c checks it out in a new thread").fg(DIM));
                }
                for t in &threads {
                    d.push(thread_line(app, *t));
                }
                comments(&mut d, p.n, app, &[("soodoh", "2h", "LGTM once clippy is green."), ("stead-bot", "1h", "Review round 1: no findings.")]);
            }
            let mut acts: Vec<(char, &'static str, Act)> = vec![('v', "summary/timeline/code", Act::Mut(Mut::PrView))];
            if app.pg.pr_view == 2 {
                let next = ["crates/steady/src/worktree.rs", "crates/steady/src/holder.rs", "tests/worktree.rs"].into_iter().find(|f| !app.pg.viewed.contains(f)).unwrap_or("tests/worktree.rs");
                acts.push(('V', "viewed", Act::Mut(Mut::Viewed(next))));
                acts.push(('a', "line to thread", Act::Toast("Added worktree.rs:87 to the linked thread's composer as context".into())));
            }
            if let Some(t) = threads.first() {
                acts.push(('t', "thread", Act::Open(Obj::Thread(*t))));
            }
            acts.push(('o', "browser", Act::Toast(format!("Opened https://github.com/soodoh/stead/pull/{} (or click the link)", p.n))));
            if p.state != "merged" {
                acts.push(('C', "comment", comment_form(p.n, "PR")));
                acts.push(('c', "check out in a thread", Act::Mut(Mut::Draft(format!("PR #{}: ", p.n)))));
                acts.push(('L', "link", Act::Mut(Mut::Link(p.n))));
                if p.checks.1 > 0 {
                    acts.push(('f', "fix checks", Act::Toast(format!("Sent “clippy fails on #{}: fix it” to the linked thread", p.n))));
                }
                if p.state == "draft" {
                    acts.push(('r', "ready for review", Act::Toast(format!("#{} is ready for review", p.n))));
                }
                acts.push(('X', if state == "closed" { "reopen" } else { "close" }, confirm(&format!("{} #{}?", if state == "closed" { "Reopen" } else { "Close" }, p.n), "Through the ambient gh login.", Mut::CloseToggle(p.n))));
            }
            let mut cols = vec![c(format!("#{}", p.n), 4, Color::Green), c(p.title, 44, Color::White), c(cw, 12, cc), c(p.review, 16, if p.review == "approved" { Color::Green } else { DIM })];
            cols.extend(threads.iter().map(|t| look(app, app.thread(*t).harness)));
            cols.push(c(format!(" {}", p.age), 4, DIM));
            Item {
                group: match p.state {
                    "merged" | "closed" => "Recently closed".into(),
                    "draft" => "Drafts".into(),
                    _ => "Open".into(),
                },
                cols,
                detail: d,
                acts,
            }
        })
        .collect();
    vec![
        Tab { name: "All 5".into(), note: "soodoh/stead through the ambient gh login on devbox · refreshed 40s ago".into(), items, acts: vec![('R', "refresh", Act::Toast("Fetched 5 PRs (ETag: 4 unchanged)".into()))] },
        Tab { name: "Mine 2".into(), note: "Authored by you".into(), items: vec![], acts: vec![] },
        Tab { name: "Review requested 1".into(), note: "Waiting on your review".into(), items: vec![], acts: vec![] },
    ]
}

fn issues_page(app: &App) -> Vec<Tab> {
    let data: [(u32, &str, &[&str], Vec<usize>, Vec<u32>, Option<&str>, &str); 5] = [
        (44, "steady.toml schema validation", &["ready-for-agent"], vec![6], vec![58], Some("implement 812 · running"), "3d"),
        (41, "worktree survives archive", &["ready-for-agent", "bug"], vec![1], vec![57], Some("implement 813 · waiting for pool"), "5d"),
        (60, "notifications don't raise the terminal on GNOME", &["needs-info"], vec![], vec![], None, "1d"),
        (49, "crash on resize below 20 cols", &["bug"], vec![9], vec![54], Some("triage 809 · done"), "14m"),
        (52, "stead's pages: workflows, PRs, issues, usage, settings", &["wayfinder:prototype"], vec![], vec![], None, "2d"),
    ];
    let items = data
        .into_iter()
        .map(|(n, title, labels, mut threads, prs, run, age)| {
            if app.pg.linked.contains(&n) {
                threads.push(2);
            }
            let lab: Vec<Span> = labels
                .iter()
                .map(|l| {
                    format!(" {l} ").fg(Color::Black).bg(match *l {
                        "ready-for-agent" => Color::Green,
                        "bug" => Color::LightRed,
                        "needs-info" => Color::Yellow,
                        _ => Color::Gray,
                    })
                })
                .collect();
            let state = if app.pg.closed.contains(&n) { "closed" } else { "open" };
            let mut d = vec![Line::from(vec![format!("#{n} ").fg(Color::Green).bold(), title.to_string().bold()]), Line::from(format!("{state} · {age} · opened by soodoh · assigned to stead-bot")).fg(DIM), link(&format!("https://github.com/soodoh/stead/issues/{n}")), blank()];
            let mut lv = vec![];
            for s in lab.clone() {
                lv.push(s);
                lv.push(" ".into());
            }
            d.push(kvc("labels", lv));
            if !prs.is_empty() {
                d.push(kv("PRs", prs.iter().map(|p| format!("#{p}")).collect::<Vec<_>>().join(", ")));
            }
            if let Some(r) = run {
                d.push(kvc("workflow", vec![Span::raw(r).fg(Color::LightMagenta)]));
            }
            d.push(blank());
            d.push(h("Description"));
            for l in ["steady should reject a steady.toml that fails the schema and keep the last", "good config, reporting the error in Needs you and `stead doctor`.", "", "**Acceptance**", "- an invalid value rejects the whole file", "- unknown keys warn but load"] {
                d.push(Line::from(format!("  {l}")).fg(Color::Gray));
            }
            d.push(blank());
            d.push(h("Threads"));
            if threads.is_empty() {
                d.push(Line::from("  none · n starts one with the issue as its first message").fg(DIM));
            }
            for t in &threads {
                d.push(thread_line(app, *t));
            }
            comments(&mut d, n, app, &[("stead-bot", "3d", "Triaged: ready-for-agent. Small, has a clear acceptance list.")]);
            let mut acts: Vec<(char, &'static str, Act)> = vec![];
            if let Some(t) = threads.first() {
                acts.push(('t', "thread", Act::Open(Obj::Thread(*t))));
            }
            acts.push(('C', "comment", comment_form(n, "issue")));
            acts.push(('X', if state == "closed" { "reopen" } else { "close" }, confirm(&format!("{} #{n}?", if state == "closed" { "Reopen" } else { "Close" }), "Through the ambient gh login.", Mut::CloseToggle(n))));
            acts.extend([('o', "browser", Act::Toast(format!("Opened https://github.com/soodoh/stead/issues/{n} (or click the link)"))), ('n', "new thread", Act::Mut(Mut::Draft(format!("Fix #{n}: {title}")))), ('s', "implement", Act::Form(start_form("implement", &n.to_string()))), ('L', "link", Act::Mut(Mut::Link(n)))]);
            let mut cols = vec![c(format!("#{n}"), 4, Color::Green), c(title, 42, Color::White)];
            let lw: usize = labels.iter().map(|l| l.len() + 3).sum();
            for s in lab {
                cols.push(s);
                cols.push(" ".into());
            }
            cols.push(c("", 24usize.saturating_sub(lw), DIM));
            cols.extend(threads.iter().map(|t| look(app, app.thread(*t).harness)));
            if let Some(p) = prs.first() {
                cols.push(c(format!("⇅ #{p}"), 6, DIM));
            }
            let group = if labels.contains(&"ready-for-agent") {
                "Ready for agent"
            } else if labels.contains(&"needs-info") {
                "Needs info"
            } else {
                "Other open"
            };
            Item { group: group.into(), cols, detail: d, acts }
        })
        .collect();
    vec![Tab { name: "Open 5".into(), note: "soodoh/stead through the ambient gh login · grouped by triage label".into(), items, acts: vec![] }]
}

fn link(url: &str) -> Line<'static> {
    Line::from(vec!["↗ ".fg(Color::LightBlue), Span::raw(url.to_string()).fg(Color::LightBlue).underlined()])
}

/// A URL on a line drawn by the pages, for click-to-open.
fn link_hits(app: &App, r: Rect, lines: &[Line], scroll: usize) {
    for (n, l) in lines.iter().enumerate().skip(scroll).take(r.height as usize) {
        if let Some(u) = url_in(l) {
            let mut links = app.links.borrow_mut();
            links.push(u);
            app.hits.borrow_mut().push((Rect { x: r.x, y: r.y + (n - scroll) as u16, width: r.width, height: 1 }, Hit::Link(links.len() - 1)));
        }
    }
}

pub fn url_in(l: &Line) -> Option<String> {
    let s: String = l.spans.iter().map(|s| s.content.as_ref()).collect();
    let i = s.find("https://")?;
    Some(s[i..].split_whitespace().next().unwrap_or("").to_string())
}

fn view_tabs(cur: usize) -> Line<'static> {
    let mut v = vec![];
    for (i, n) in ["Summary", "Timeline", "Code"].iter().enumerate() {
        v.push(if i == cur { format!(" {n} ").fg(Color::Black).bg(ACCENT).bold() } else { format!(" {n} ").fg(Color::Gray).bg(Color::Rgb(40, 40, 48)) });
        v.push(" ".into());
    }
    v.push("  v switches".fg(DIM));
    Line::from(v)
}

fn comment_form(n: u32, what: &str) -> Act {
    Act::Form(Form { title: format!("Comment on {what} #{n}"), note: vec!["Posted through the ambient gh login. $EDITOR for long ones (E in the real thing).".into()], fields: vec![field("comment", "", "Markdown")], sel: 0, submit: Mut::Comment(n), ok: "Comment", error: None })
}

fn comments(d: &mut Vec<Line<'static>>, n: u32, app: &App, fake: &[(&str, &str, &str)]) {
    let added = app.pg.comments.get(&n).cloned().unwrap_or_default();
    d.push(blank());
    d.push(h(&format!("Comments {}", fake.len() + added.len())));
    for (who, when, text) in fake {
        d.push(Line::from(vec![format!("  {who}").bold(), format!(" · {when}").fg(DIM)]));
        d.push(Line::from(format!("    {text}")).fg(Color::Gray));
    }
    for text in added {
        d.push(Line::from(vec!["  soodoh".bold(), " · now".fg(DIM)]));
        d.push(Line::from(format!("    {text}")).fg(Color::Gray));
    }
    d.push(Line::from("  C comments").fg(DIM));
}

fn pr_timeline(d: &mut Vec<Line<'static>>, p: &PrD, app: &App) {
    d.push(h("Timeline"));
    let ev: Vec<(&str, &str, Color, String)> = vec![
        ("●", "2h", Color::Green, format!("{} opened this from {}", p.author, p.branch)),
        ("◇", "2h", Color::Gray, "commit 3f1a2c0  wait for holder exit before removal".into()),
        ("◇", "2h", Color::Gray, "commit 9b0e771  retry removal once on EBUSY".into()),
        ("✗", "1h", Color::Red, "check clippy failed: needless_return in worktree.rs:96".into()),
        ("\u{f0188}", "1h", Color::Gray, "stead-bot commented: Review round 1: no findings.".into()),
        ("◇", "40m", Color::Gray, "commit c41d07e  regression test with a fake holder".into()),
        ("✓", "30m", Color::Green, "soodoh approved".into()),
    ];
    for (g, when, col, text) in ev {
        d.push(Line::from(vec![format!("  {g} ").fg(col), format!("{when:>4}  ").fg(DIM), Span::raw(text)]));
    }
    if let Some(c) = app.pg.comments.get(&p.n) {
        for t in c {
            d.push(Line::from(vec!["  \u{f0188} ".into(), " now  ".fg(DIM), Span::raw(format!("soodoh commented: {t}"))]));
        }
    }
    d.push(blank());
    d.push(Line::from("  A commit opens it in Code. Reviews you write on GitHub show up here.").fg(DIM));
}

fn pr_code(d: &mut Vec<Line<'static>>, app: &App) {
    d.push(Line::from(vec!["  scope ".fg(DIM), " All commits (3) ▾ ".fg(Color::Black).bg(Color::Gray), "   3 files · +58 −6".fg(DIM)]));
    d.push(blank());
    for (f, add, del) in [("crates/steady/src/worktree.rs", 22, 6), ("crates/steady/src/holder.rs", 14, 0), ("tests/worktree.rs", 22, 0)] {
        let seen = app.pg.viewed.contains(f);
        d.push(Line::from(vec![if seen { "  ✓ ".fg(Color::Green) } else { "  ○ ".fg(DIM) }, format!("{f:<34}").fg(if seen { DIM } else { Color::White }), format!("+{add}").fg(Color::Green), format!(" −{del}").fg(Color::Red)]));
    }
    d.push(blank());
    d.push(Line::from(" crates/steady/src/worktree.rs ").fg(Color::Black).bg(Color::Gray));
    for (n, mark, text) in [("86", " ", "    pub async fn remove(&self, wt: &Worktree) -> Result<()> {"), ("87", "-", "        fs::remove_dir_all(&wt.path).await?;"), ("87", "+", "        self.holders.wait_exit(wt.holders(), Duration::from_secs(10)).await?;"), ("88", "+", "        retry_once_on_ebusy(|| fs::remove_dir_all(&wt.path)).await?;"), ("89", " ", "        self.registry.forget(wt.id)")] {
        let col = match mark {
            "+" => Color::Green,
            "-" => Color::Red,
            _ => Color::Gray,
        };
        d.push(Line::from(vec![format!("  {n:>3} ").fg(DIM), format!("{mark} {text}").fg(col)]));
    }
    d.push(blank());
    d.push(Line::from("  V marks a file viewed · a sends a line to a thread's composer · D opens it in delta").fg(DIM));
}

// ---------------- usage ----------------

pub struct Provider {
    pub key: &'static str,
    pub name: &'static str,
    pub icon: &'static str,
    pub plan: &'static str,
    /// (window, % used, reset)
    pub windows: Vec<(&'static str, u16, &'static str)>,
    pub source: &'static str,
    pub fresh: &'static str,
    pub stale: bool,
    pub profiles: &'static str,
    pub limited: Vec<usize>,
}

pub fn providers() -> Vec<Provider> {
    vec![
        Provider { key: "google", name: "Google", icon: "\u{F1A0}", plan: "AI Ultra", windows: vec![("5h", 100, "14:00 (in 1h12m)"), ("week", 64, "Mon 09:00")], source: "agy usage", fresh: "1m ago", stale: false, profiles: "agy-default", limited: vec![3] },
        Provider { key: "anthropic", name: "Anthropic", icon: "\u{EC82}", plan: "Claude Max 20x", windows: vec![("5h", 27, "15:40 (in 2h52m)"), ("week", 12, "Fri 18:00"), ("week · Opus", 31, "Fri 18:00")], source: "claude (reported with each turn)", fresh: "2m ago", stale: false, profiles: "claude-opus, claude-sonnet", limited: vec![] },
        Provider { key: "openai", name: "OpenAI", icon: "\u{EC81}", plan: "ChatGPT Plus", windows: vec![("5h", 41, "13:05 (in 17m)"), ("week", 18, "Thu 08:00")], source: "pi (reported with each turn)", fresh: "25m ago", stale: false, profiles: "pi-sonnet (GPT models)", limited: vec![] },
        Provider { key: "copilot", name: "GitHub Copilot", icon: "\u{F09B}", plan: "Copilot Pro+", windows: vec![("month", 73, "Jan 1")], source: "HTTP · cliproxy adapter (usage.sources.cliproxy)", fresh: "3h ago", stale: true, profiles: "pi-sonnet, claude models (Copilot)", limited: vec![] },
    ]
}

fn usage_page(app: &App) -> Vec<Tab> {
    let used = app.pg.used;
    let items = providers()
        .into_iter()
        .map(|p| {
            let fresh = if app.pg.refreshed.contains(p.key) { "just now" } else { p.fresh };
            let stale = p.stale && !app.pg.refreshed.contains(p.key);
            let tight = p.windows.iter().max_by_key(|w| w.1).unwrap();
            let shown = |u: u16| if used { format!("{u}% used") } else { format!("{}% left", 100 - u) };
            let mut d = vec![Line::from(vec![format!("{} ", p.icon).fg(Color::Gray), p.name.bold(), format!("  {}", p.plan).fg(DIM)]), blank()];
            for (w, u, reset) in &p.windows {
                let mut l = vec![c(*w, 12, Color::Gray)];
                l.extend(bar(*u, 20, used));
                l.push(Span::raw(format!("  {:<10}", shown(*u))).fg(if *u >= 100 { Color::Red } else if *u >= 80 { Color::Yellow } else { Color::White }));
                l.push(format!(" resets {reset}").fg(DIM));
                d.push(Line::from(l));
            }
            d.push(blank());
            d.push(kvc("source", vec![Span::raw(p.source).fg(Color::Gray)]));
            d.push(kvc("updated", vec![Span::raw(fresh).fg(if stale { Color::Yellow } else { Color::Gray }), if stale { "  ⚠ stale: the source hasn't answered since 09:40".fg(Color::Yellow) } else { "".into() }]));
            d.push(kv("billed here", p.profiles));
            let nums: Vec<String> = p.windows.iter().take(2).map(|w| format!("{}%", if used { w.1 } else { 100 - w.1 })).collect();
            d.push(kvc("statusline", vec![format!("{} ", p.icon).fg(Color::Gray), Span::raw(format!("({})", nums.join(" "))).fg(Color::Gray), "  ← the same numbers".fg(DIM)]));
            if !p.limited.is_empty() {
                d.push(blank());
                d.push(h("Waiting for the reset"));
                for t in &p.limited {
                    d.push(thread_line(app, *t));
                    d.push(Line::from("     Resume at reset: armed for 14:00").fg(Color::LightRed));
                }
                d.push(Line::from("  ↳ run arch-review 807 · resumeAfter 14:00").fg(Color::LightMagenta));
            }
            let mut acts: Vec<(char, &'static str, Act)> = vec![('r', "refresh", Act::Mut(Mut::Refresh(p.key)))];
            if let Some(t) = p.limited.first() {
                acts.push(('t', "limited thread", Act::Open(Obj::Thread(*t))));
            }
            let mut cols = vec![format!("{} ", p.icon).fg(Color::Gray), c(p.name, 15, Color::White), c(tight.0, 12, DIM)];
            cols.extend(bar(tight.1, 14, used));
            cols.push(" ".into());
            cols.push(Span::raw(format!("  {:<9}", shown(tight.1))).fg(if tight.1 >= 100 { Color::Red } else { Color::White }));
            cols.push(c(format!("resets {}", tight.2.split(' ').next().unwrap_or("")), 13, DIM));
            cols.push(if stale { "⚠ stale".fg(Color::Yellow) } else { Span::raw(fresh.to_string()).fg(DIM) });
            Item { group: if tight.1 >= 100 { "Limited".into() } else { "Available".into() }, cols, detail: d, acts }
        })
        .collect();
    vec![
        Tab { name: "Quota".into(), note: format!("Plan limits by billing provider, from harness reports, `agy usage` and HTTP sources · showing % {} (% flips it; saved as usage.show)", if used { "used" } else { "left" }), items, acts: vec![('%', "left/used", Act::Toast(String::new()))] },
        Tab { name: "Cost & tokens".into(), note: "From each harness's session files on every connected Environment, priced per model (API estimate)".into(), items: vec![], acts: vec![('p', "period", Act::Toast(String::new())), ('m', "cost/tokens", Act::Toast(String::new())), ('f', "harness", Act::Toast(String::new())), ('e', "environment", Act::Toast(String::new())), ('b', "model/day", Act::Toast(String::new()))] },
    ]
}

// ---------------- settings ----------------

#[derive(Clone, Copy, PartialEq)]
enum Scope {
    Env,
    Overridable,
    ProjectOnly,
}

struct SettingD {
    key: &'static str,
    section: &'static str,
    scope: Scope,
    ty: &'static str,
    choices: &'static [&'static str],
    default: &'static str,
    env: Option<&'static str>,
    project: Option<&'static str>,
    mise: bool,
    desc: &'static str,
}

#[allow(clippy::too_many_arguments)]
fn sd(key: &'static str, section: &'static str, scope: Scope, ty: &'static str, choices: &'static [&'static str], default: &'static str, env: Option<&'static str>, project: Option<&'static str>, mise: bool, desc: &'static str) -> SettingD {
    SettingD { key, section, scope, ty, choices, default, env, project, mise, desc }
}

fn schema() -> Vec<SettingD> {
    use Scope::*;
    vec![
        sd("environment.name", "Identity and process", Env, "text", &[], "hostname", Some("devbox"), None, true, "How this Environment is named in pickers and the global bar."),
        sd("environment.icon", "Identity and process", Env, "text", &[], "", Some("\u{F109}"), None, false, "A glyph shown next to the name."),
        sd("listen", "Identity and process", Env, "text", &[], "off", None, None, false, "TCP address for paired Devices (behind your proxy). Off: Unix socket and SSH only. Changing it rebinds the listener."),
        sd("log.level", "Identity and process", Env, "enum", &["error", "warn", "info", "debug", "trace"], "info", None, None, false, "steady's structured log level."),
        sd("keep_awake", "Identity and process", Env, "bool", &[], "true", None, None, false, "Hold caffeinate / systemd-inhibit while a turn runs."),
        sd("terminal.shell", "Terminals, projects and threads", Env, "text", &[], "$SHELL", Some("/usr/bin/fish"), None, true, "Shell for new Terminals."),
        sd("project.clone_dir", "Terminals, projects and threads", Env, "text", &[], "~/Projects", None, None, false, "Where `stead project clone` puts repositories."),
        sd("git.fetch_interval", "Terminals, projects and threads", Env, "duration", &[], "60s", None, None, false, "How often steady fetches while a View of the Project is open."),
        sd("threads.follow_up", "Terminals, projects and threads", Env, "enum", &["steer", "queue"], "steer", None, None, false, "What a message sent mid-turn does. Harnesses that can't steer always queue."),
        sd("worktree.dir", "Terminals, projects and threads", Env, "text", &[], "$XDG_DATA_HOME/stead/worktrees", None, None, false, "Where steady creates Worktrees."),
        sd("workflows.enabled", "Workflows and usage", Env, "bool", &[], "true", None, None, false, "Run workflows and their triggers on this Environment."),
        sd("workflows.typecheck", "Workflows and usage", Env, "bool", &[], "true", None, None, false, "Run the bundled tsc before activating workflow source."),
        sd("workflows.tsc", "Workflows and usage", Env, "text", &[], "bundled (7.0.2)", None, None, false, "Override the tsc binary."),
        sd("usage.sources.cliproxy", "Workflows and usage", Env, "text", &[], "", Some("{ url = \"http://cliproxy:8317/usage\" }"), None, true, "An HTTP quota source ({version:1, accounts:[…]})."),
        sd("notifications.needs_you", "Notifications", Env, "bool", &[], "true", None, None, false, "Notify when something needs you."),
        sd("notifications.turn_finished", "Notifications", Env, "bool", &[], "true", None, None, false, "Notify when a turn finishes and you aren't watching."),
        sd("notifications.webhook.url", "Notifications", Env, "secret", &[], "", Some("{ secret = \"ntfy-url\" }"), None, false, "Optional outbound webhook. Stored in the secret store; the file holds a reference."),
        sd("notifications.webhook.format", "Notifications", Env, "enum", &["ntfy", "json"], "json", Some("ntfy"), None, false, "Payload preset."),
        sd("threads.default_model", "New threads", Overridable, "model", &[], "claude-opus · Opus 5.5", None, Some("claude-opus · Opus 5.5 · high"), false, "Profile, model and options for new Threads."),
        sd("threads.default_access", "New threads", Overridable, "enum", &["supervised", "accept edits", "plan", "full access"], "supervised", None, None, false, "Mode new Threads start in."),
        sd("threads.default_workspace", "New threads", Overridable, "enum", &["checkout", "new worktree"], "checkout", None, Some("new worktree"), false, "Where new Threads work."),
        sd("threads.continue_after_interruption", "New threads", Overridable, "bool", &[], "true", None, None, false, "Continue turns that a restart interrupted."),
        sd("text_generation", "Generated text", Overridable, "model", &[], "claude-sonnet · Haiku 5.5", None, None, false, "Model for titles and commit, PR and branch text."),
        sd("archive.after_days", "Archiving", Overridable, "int", &[], "7", Some("3"), None, false, "Auto-archive idle Threads after this many days."),
        sd("archive.on_pr_close", "Archiving", Overridable, "bool", &[], "true", None, None, false, "Archive a Thread when its PR merges or closes."),
        sd("worktree.branch_prefix", "Worktrees", Overridable, "text", &[], "stead", None, None, false, "Prefix for branches steady names."),
        sd("worktree.fetch_base", "Worktrees", Overridable, "bool", &[], "true", None, None, false, "Fetch origin before creating a Worktree."),
        sd("worktree.cleanup", "Worktrees", Overridable, "bool", &[], "true", None, None, false, "Remove Worktrees steady made once they're safe to remove."),
        sd("worktree.cleanup_after_days", "Worktrees", Overridable, "int", &[], "7", None, None, false, "Days after archiving before cleanup."),
        sd("worktree.setup_command", "Worktrees", ProjectOnly, "text", &[], "", None, Some("mise install && bun install"), false, "Runs as a Terminal in every Worktree steady creates; the first turn waits for it."),
    ]
}

fn env_value(app: &App, s: &SettingD) -> Option<String> {
    if let Some(v) = app.pg.set.get(s.key) {
        return Some(v.clone());
    }
    match (s.key, app.pg.env) {
        ("environment.name", 1) => Some("docker-host".into()),
        ("listen", 1) => Some("0.0.0.0:7440".into()),
        ("log.level", 1) => Some("debug".into()),
        ("keep_awake", 1) => Some("false".into()),
        _ => s.env.map(String::from),
    }
}

fn project_value(app: &App, s: &SettingD) -> Option<String> {
    match app.pg.proj.get(s.key) {
        Some(v) => v.clone(),
        None => s.project.map(String::from),
    }
}

/// (effective value, source label, colour) at Environment or Project scope.
fn effective(app: &App, s: &SettingD, project: bool) -> (String, String, Color) {
    let envname = envs()[app.pg.env].0;
    if project && s.scope != Scope::Env {
        if let Some(v) = project_value(app, s) {
            return (v, "project".into(), Color::Yellow);
        }
    }
    match env_value(app, s) {
        Some(v) if s.scope != Scope::ProjectOnly => (v, envname.into(), Color::LightBlue),
        _ => (s.default.into(), "default".into(), DIM),
    }
}

fn setting_item(app: &App, s: SettingD, project: bool) -> Item {
    let (val, src, sc) = effective(app, &s, project);
    let envname = envs()[app.pg.env].0;
    let scope = match s.scope {
        Scope::Env => "Environment only",
        Scope::Overridable => "Project-overridable",
        Scope::ProjectOnly => "Project only",
    };
    let mut d = vec![Line::from(vec![s.key.to_string().bold(), format!("   {scope}").fg(DIM)]), Line::from(s.desc).fg(Color::Gray), blank()];
    d.push(kv("type", if s.choices.is_empty() { s.ty.to_string() } else { format!("{} · {}", s.ty, s.choices.join(" | ")) }));
    d.push(blank());
    d.push(h("Where the value comes from"));
    let mark = |on: bool| if on { "▸ ".fg(ACCENT) } else { "  ".into() };
    d.push(Line::from(vec![mark(src == "default"), c("default", 22, DIM), Span::raw(if s.default.is_empty() { "—" } else { s.default }.to_string())]));
    if s.scope != Scope::ProjectOnly {
        d.push(Line::from(vec![mark(src == envname), c(format!("{envname} · steady.toml"), 22, Color::LightBlue), Span::raw(env_value(app, &s).unwrap_or_else(|| "—".into()))]));
    }
    if s.scope != Scope::Env {
        d.push(Line::from(vec![mark(src == "project"), c("project stead", 22, Color::Yellow), Span::raw(project_value(app, &s).unwrap_or_else(|| "—".into()))]));
    }
    if s.mise {
        d.push(blank());
        d.push(Line::from(" mise owns this key (merge = true): a change made here reverts at the next `mise dot apply`.").fg(Color::Yellow));
    }
    if s.ty == "secret" {
        d.push(blank());
        d.push(Line::from(" A value typed here goes to steady's secret store; the file keeps { secret = \"…\" }.").fg(DIM));
    }
    let mut acts: Vec<(char, &'static str, Act)> = vec![];
    let editable = !(project && s.scope == Scope::Env);
    if app.pg.env == 2 {
        acts.push(('\n', "edit", Act::Toast("mac-mini is offline: these are its last known settings, read-only".into())));
    } else if editable {
        let act = match s.ty {
            "bool" => Act::Mut(Mut::Toggle(s.key)),
            _ => {
                let mut f = field(s.key, if s.ty == "secret" { "" } else { &val }, match s.ty {
                    "int" => "a whole number",
                    "duration" => "e.g. 30s, 5m",
                    "secret" => "hidden as you type · or { env = \"VAR\" }",
                    "model" => "profile · model · options",
                    _ => "",
                });
                f.choices = s.choices.to_vec();
                f.secret = s.ty == "secret";
                if s.ty == "enum" {
                    f.hint = "←/→ choose".into();
                }
                let scope_name = if project && s.scope != Scope::Env { "project stead".to_string() } else { envname.to_string() };
                Act::Form(Form { title: format!("{} · {scope_name}", s.key), note: vec![s.desc.into()], fields: vec![f], sel: 0, submit: Mut::Set(s.key), ok: "Save", error: None })
            }
        };
        acts.push(('\n', if s.ty == "bool" { "toggle" } else { "edit" }, act));
    }
    if project && s.scope == Scope::Overridable {
        if project_value(app, &s).is_some() {
            acts.push(('x', "clear override", Act::Mut(Mut::Clear(s.key))));
        } else {
            acts.push(('o', "override for stead", Act::Mut(Mut::Override(s.key))));
        }
    }
    let src_label = if s.mise && src == envname { format!("● {src} · mise") } else { format!("● {src}") };
    let dim_row = project && s.scope == Scope::Env;
    Item {
        group: s.section.into(),
        cols: vec![c(s.key, 30, if dim_row { DIM } else { Color::White }), c(val, 24, if dim_row { DIM } else { Color::Gray }), c(src_label, 18, if dim_row { DIM } else { sc })],
        detail: d,
        acts,
    }
}

fn settings_page(app: &App) -> Vec<Tab> {
    let (envname, how) = envs()[app.pg.env];
    let env_items: Vec<Item> = schema().into_iter().filter(|s| s.scope != Scope::ProjectOnly).map(|s| setting_item(app, s, false)).collect();
    let mut proj: Vec<SettingD> = schema().into_iter().filter(|s| s.scope != Scope::Env).collect();
    proj.extend(schema().into_iter().filter(|s| s.scope == Scope::Env));
    let proj_items: Vec<Item> = proj.into_iter().map(|s| setting_item(app, s, true)).collect();
    let prof_items = [
        ("claude-opus", Harness::Claude, "Opus 5.5 · high", "~/.claude", "", "approvals: ask for git writes"),
        ("claude-sonnet", Harness::Claude, "Sonnet 5.5", "~/.claude", "", ""),
        ("claude-work", Harness::Claude, "Opus 5.5", "~/.claude-work", "env.ANTHROPIC_API_KEY = { secret = \"work-key\" }", "a second account with its own home and login"),
        ("pi-sonnet", Harness::Pi, "Sonnet 5.5 (Copilot)", "~/.pi", "", ""),
        ("agy-default", Harness::Agy, "Gemini 3 Pro", "~/.gemini", "auth_method = personal", "ACP v2, falls back to v1"),
    ]
    .into_iter()
    .map(|(slug, hn, model, home, extra, note)| {
        let l = &app.ui.looks[hn.tag().0];
        let mut d = vec![Line::from(vec![look(app, hn), format!("[profiles.{slug}]").bold()]), Line::from(note.to_string()).fg(DIM), blank()];
        for (k, v) in [("harness", hn.tag().0.to_string()), ("name", slug.to_string()), ("color", format!("{:?}", l.color)), ("enabled", "true".into()), ("binary_path", "on $PATH".into()), ("args", "[]".into()), ("home", home.into()), ("favorite_models", format!("[\"{model}\"]")), ("hidden_models", "[]".into())] {
            d.push(kv(k, v));
        }
        if !extra.is_empty() {
            d.push(kv("", extra));
        }
        d.push(blank());
        d.push(Line::from(" Changing a profile restarts its sessions, except for its name and colour.").fg(DIM));
        Item {
            group: "Profiles".into(),
            cols: vec![look(app, hn), c(slug, 16, Color::White), c(hn.tag().0, 8, DIM), c(model, 24, Color::Gray), c(home, 16, DIM)],
            detail: d,
            acts: vec![('\n', "edit", Act::Toast("Each field edits like an Environment setting".into())), ('D', "disable", Act::Toast(format!("{slug}: enabled = false")))],
        }
    })
    .collect();
    let look_items = ["claude", "pi", "agy"]
        .iter()
        .map(|hn| {
            let l = &app.ui.looks[hn];
            let cp = l.icon.chars().next().map(|c| c as u32).unwrap_or(0);
            Item {
                group: "[harness.*]".into(),
                cols: vec![format!("{}  ", l.icon).fg(l.color), c(format!("[harness.{hn}]"), 18, Color::White), c(format!("icon = \"\\u{{{cp:X}}}\"  label = \"{}\"", l.label), 40, Color::Gray)],
                detail: vec![Line::from(vec![format!("{}  ", l.icon).fg(l.color), format!("[harness.{hn}]").bold()]), blank(), kv("icon", format!("\\u{{{cp:X}}}  (any Nerd Font glyph or text)")), kv("color", format!("{:?}", l.color)), kv("label", if l.label.is_empty() { "\"\" (icon only)".to_string() } else { l.label.clone() }), blank(), Line::from(" Shown in the sidebar, the model chip and Thread details.").fg(DIM)],
                acts: vec![('\n', "edit", Act::Form(Form { title: format!("[harness.{hn}]"), note: vec!["Saved to ui.toml on this Device.".into()], fields: vec![field("icon", &l.icon, "glyph or text"), field("color", &format!("{:?}", l.color), "one of the 16 ANSI colours or #rrggbb"), field("label", &l.label, "optional")], sel: 0, submit: Mut::Set("ui.harness"), ok: "Save", error: None }))],
            }
        })
        .chain(app.ui.lines.iter().enumerate().map(|(i, line)| Item {
            group: "[statusline]".into(),
            cols: vec![c(format!("line {}", i + 1), 8, Color::White), c(line.iter().map(|s| s.kind.clone()).collect::<Vec<_>>().join(" · "), 60, Color::Gray)],
            detail: vec![Line::from(format!("[statusline] lines[{i}]")).bold(), blank(), kv("segments", line.iter().map(|s| s.kind.clone()).collect::<Vec<_>>().join(", ")), blank(), Line::from(" F7 cycles presets in this prototype. Formats and colours are edited in $EDITOR.").fg(DIM)],
            acts: vec![('\n', "edit ui.toml", Act::Open(Obj::External("nvim ~/.config/stead/ui.toml".into(), "editor".into())))],
        }))
        .collect();
    let key_items = [("Global", "A-j / A-k", "next / previous thread", "default"), ("Global", "A-w", "thread picker", "default"), ("Global", "C-Space", "prefix", "default"), ("Pages", "Tab / S-Tab", "next / previous tab", "default"), ("Pages", "F3", "page layout (prototype only)", "prototype"), ("Composer", "C-s", "send", "keys.toml"), ("Thread list", "dd", "archive", "keys.toml")]
        .into_iter()
        .map(|(ctx, k, what, src)| Item {
            group: ctx.into(),
            cols: vec![c(k, 14, Color::Yellow), c(what, 30, Color::Gray), c(format!("● {src}"), 14, if src == "keys.toml" { Color::Yellow } else { DIM })],
            detail: vec![Line::from(format!("{ctx} · {k}")).bold(), blank(), kv("action", what), kv("source", src), blank(), Line::from(" Remaps go in keys.toml, per context. ? anywhere lists the live bindings.").fg(DIM)],
            acts: vec![('\n', "edit keys.toml", Act::Open(Obj::External("nvim ~/.config/stead/keys.toml".into(), "editor".into())))],
        })
        .collect();
    let side_items = [("sidebar.show_new_thread", app.side_new, "New thread at the top of the sidebar"), ("sidebar.show_palette", app.side_palette, "Command Palette at the top of the sidebar")].into_iter().map(|(k, on, what)| Item {
        group: "Sidebar".into(),
        cols: vec![c(k, 26, Color::White), c(on.to_string(), 50, if on { Color::Green } else { DIM })],
        detail: vec![Line::from(k.to_string()).bold(), Line::from(what).fg(Color::Gray), blank(), kv("value", on.to_string()), blank(), Line::from(" Hide it once you use its key instead. On by default.").fg(DIM)],
        acts: vec![('\n', "toggle", Act::Mut(Mut::Device(k)))],
    });
    let dev_items = side_items.chain(std::iter::once(("activity_filter", "show all · hide successful · Zen"))
        .chain(device_prefs().into_iter().map(|(k, v, _)| (k, v)))
        .map(|(k, v)| Item {
            group: "Other".into(),
            cols: vec![c(k, 26, Color::White), c(v, 50, Color::Gray)],
            detail: vec![Line::from(k.to_string()).bold(), blank(), kv("value", v), blank(), Line::from(" Saved on this Device only and never synced. It takes effect at once.").fg(DIM)],
            acts: vec![('\n', "edit", Act::Toast(format!("{k}: cycles in place")))],
        }))
        .collect();
    let env_note = match app.pg.env {
        2 => format!("{envname}: offline · last known values, read-only · @ switches Environment"),
        _ => format!("{envname} · {how} · steady.toml · @ switches Environment · every edit goes through steady"),
    };
    vec![
        Tab { name: format!("Environment: {envname}"), note: env_note, items: env_items, acts: vec![('@', "environment", Act::Toast(String::new())), ('E', "stead config edit", Act::Open(Obj::External(format!("stead config edit --env {envname}"), "editor".into())))] },
        Tab { name: "Project: stead".into(), note: "Effective values in stead · o overrides a key for this Project, x clears it · Environment-only keys are grey".into(), items: proj_items, acts: vec![] },
        Tab { name: "Harness profiles 5".into(), note: format!("[profiles.<slug>] in {envname}'s steady.toml"), items: prof_items, acts: vec![('n', "new profile", Act::Form(Form { title: "New harness profile".into(), note: vec!["Creates [profiles.<slug>] in steady.toml.".into()], fields: vec![field("slug", "", "lowercase, dashes"), { let mut f = field("harness", "claude", "←/→ choose"); f.choices = vec!["claude", "pi", "agy", "acp"]; f }, field("home", "", "empty: the harness default")], sel: 0, submit: Mut::Set("profile"), ok: "Create", error: None }))] },
        Tab { name: "Appearance".into(), note: "ui.toml on this Device".into(), items: look_items, acts: vec![] },
        Tab { name: "Keys".into(), note: format!("keys.toml on this Device · preset {:?}", app.keys.preset), items: key_items, acts: vec![] },
        Tab { name: "This Device".into(), note: "client.toml on this Device".into(), items: dev_items, acts: vec![] },
    ]
}

pub fn tabs(app: &App, o: &Obj) -> Vec<Tab> {
    match o {
        Obj::Workflows => workflows(app),
        Obj::Prs => prs_page(app),
        Obj::Issues => issues_page(app),
        Obj::Usage => usage_page(app),
        _ => settings_page(app),
    }
}

// ---------------- keys ----------------

pub enum ORow {
    /// A group header: its name and the index of its first item.
    G(String, usize),
    I(usize),
}

fn outline_rows(app: &App, t: &Tab) -> Vec<ORow> {
    let mut rows = vec![];
    let mut last = String::new();
    for (i, it) in t.items.iter().enumerate() {
        if it.group != last {
            last = it.group.clone();
            rows.push(ORow::G(last.clone(), i));
        }
        if !app.pg.folded.contains(&it.group) {
            rows.push(ORow::I(i));
        }
    }
    rows
}

fn outline_cursor(app: &App, rows: &[ORow], sel: usize) -> usize {
    rows.iter()
        .position(|r| match (r, &app.pg.group_sel) {
            (ORow::G(g, _), Some(s)) => g == s,
            (ORow::I(i), None) => *i == sel,
            _ => false,
        })
        // the selected row sits in a folded group: fall back to its header
        .or_else(|| rows.iter().rposition(|r| matches!(r, ORow::G(_, first) if *first <= sel)))
        .unwrap_or(0)
}

fn drill_mode(app: &App) -> bool {
    app.pg.variant == 1 || (app.pg.variant == 0 && app.narrow_hint)
}

/// Keys on a page. Returns false to fall through to the keymap (globals, `?`, the sidebar).
pub fn key(app: &mut App, k: KeyEvent) -> bool {
    if app.pg.form.is_some() {
        form_key(app, k);
        return true;
    }
    if k.modifiers.intersects(KeyModifiers::CONTROL | KeyModifiers::ALT) {
        return false;
    }
    let obj = app.v().obj.clone();
    let ts = tabs(app, &obj);
    let tab = app.v().tab.min(ts.len() - 1);
    let n = ts[tab].items.len();
    let sel = app.v().sel.min(n.saturating_sub(1));
    let drill = app.pg.drill;
    let mv = |app: &mut App, s: usize| {
        app.vm().sel = s;
        if app.pg.expanded.is_some() {
            app.pg.expanded = Some(s);
        }
    };
    let set_tab = |app: &mut App, t: usize| {
        let v = app.vm();
        v.tab = t;
        v.sel = 0;
        app.pg.drill = false;
        app.pg.expanded = None;
        app.pg.group_sel = None;
    };
    // Outline: the cursor walks group headers and the rows of open groups only.
    if app.pg.variant == 2 && !drill && n > 0 {
        let rows = outline_rows(app, &ts[tab]);
        let cur = outline_cursor(app, &rows, sel);
        let land = |app: &mut App, r: &ORow| match r {
            ORow::G(g, _) => app.pg.group_sel = Some(g.clone()),
            ORow::I(i) => {
                app.pg.group_sel = None;
                app.vm().sel = *i;
                if app.pg.expanded.is_some() {
                    app.pg.expanded = Some(*i);
                }
            }
        };
        let toggle = |app: &mut App, g: &str| {
            if !app.pg.folded.remove(g) {
                app.pg.folded.insert(g.to_string());
            }
            // a folded group keeps the cursor on its header, so Enter or z opens it again
            app.pg.group_sel = Some(g.to_string());
        };
        match k.code {
            KeyCode::Char('j') | KeyCode::Down => {
                land(app, &rows[(cur + 1).min(rows.len() - 1)]);
                return true;
            }
            KeyCode::Char('k') | KeyCode::Up => {
                land(app, &rows[cur.saturating_sub(1)]);
                return true;
            }
            KeyCode::Char('g') => {
                land(app, &rows[0]);
                return true;
            }
            KeyCode::Char('G') => {
                land(app, &rows[rows.len() - 1]);
                return true;
            }
            KeyCode::Char('z') => {
                let g = match &rows[cur] {
                    ORow::G(g, _) => g.clone(),
                    ORow::I(i) => ts[tab].items[*i].group.clone(),
                };
                toggle(app, &g);
                return true;
            }
            KeyCode::Enter | KeyCode::Char('l') => {
                if let ORow::G(g, _) = &rows[cur] {
                    toggle(app, &g.clone());
                    return true;
                }
            }
            KeyCode::Char(c) if app.pg.group_sel.is_some() && ts[tab].acts.iter().all(|a| a.0 != c) && !matches!(c, 'h' | 'q' | 'H' | 'L' | '[' | ']' | '1'..='6' | '@' | '%') => return true,
            _ => {}
        }
    }
    match k.code {
        KeyCode::Char('j') | KeyCode::Down if !drill => mv(app, (sel + 1).min(n.saturating_sub(1))),
        KeyCode::Char('k') | KeyCode::Up if !drill => mv(app, sel.saturating_sub(1)),
        KeyCode::Char('g') if !drill => mv(app, 0),
        KeyCode::Char('G') if !drill => mv(app, n.saturating_sub(1)),
        KeyCode::Char('J') if drill => mv(app, (sel + 1).min(n.saturating_sub(1))),
        KeyCode::Char('K') if drill => mv(app, sel.saturating_sub(1)),
        KeyCode::Tab | KeyCode::Char('L') | KeyCode::Char(']') => set_tab(app, (tab + 1) % ts.len()),
        KeyCode::BackTab | KeyCode::Char('H') | KeyCode::Char('[') => set_tab(app, (tab + ts.len() - 1) % ts.len()),
        KeyCode::Char(d @ '1'..='6') if (d as usize - '1' as usize) < ts.len() => set_tab(app, d as usize - '1' as usize),
        KeyCode::Char('z') if app.pg.variant == 2 => {
            if let Some(g) = ts[tab].items.get(sel).map(|i| i.group.clone()) {
                if !app.pg.folded.remove(&g) {
                    app.pg.folded.insert(g);
                }
            }
        }
        KeyCode::Esc | KeyCode::Char('h') | KeyCode::Char('q') => {
            if app.pg.drill {
                app.pg.drill = false;
            } else if app.pg.expanded.is_some() {
                app.pg.expanded = None;
            } else if k.code == KeyCode::Char('q') {
                return false;
            } else {
                app.vm().focus = crate::Focus::Sidebar;
                app.sidebar_shown = true;
            }
        }
        KeyCode::Enter | KeyCode::Char('l') if n > 0 => {
            // Enter: if the detail is already showing, do the row's primary action; else show it.
            let primary = ts[tab].items[sel].acts.iter().find(|a| a.0 == '\n').map(|a| a.2.clone());
            let showing = match app.pg.variant {
                0 => !drill_mode(app),
                1 => app.pg.drill,
                _ => app.pg.expanded == Some(sel),
            } || app.pg.drill;
            match (showing, primary) {
                (true, Some(a)) => run_act(app, a),
                (true, None) => {}
                (false, _) if drill_mode(app) => app.pg.drill = true,
                (false, _) => app.pg.expanded = Some(sel),
            }
        }
        KeyCode::Char('@') if obj == Obj::Settings => {
            app.pg.env = (app.pg.env + 1) % 3;
            app.pg.set.clear();
            let (e, how) = envs()[app.pg.env];
            app.toast = Some(format!("Settings of {e} ({how})"));
        }
        KeyCode::Char('%') if obj == Obj::Usage => {
            app.pg.used = !app.pg.used;
            app.save_state();
            app.toast = Some(format!("Usage shows % {} here and in the statusline (client.toml usage.show)", if app.pg.used { "used" } else { "left" }));
        }
        KeyCode::Char(ch @ ('p' | 'm' | 'f' | 'e' | 'b')) if obj == Obj::Usage && tab == 1 => {
            let c = &mut app.cs;
            match ch {
                'p' => c.period = (c.period + 1) % crate::costs::PERIODS.len(),
                'm' => c.tokens = !c.tokens,
                'f' => c.provider = (c.provider + 1) % crate::costs::PROVIDER_FILTERS.len(),
                'e' => c.env = (c.env + 1) % crate::costs::ENV_FILTERS.len(),
                _ => c.by_day = !c.by_day,
            }
        }
        KeyCode::Char(ch) => {
            let item_act = ts[tab].items.get(sel).filter(|_| app.pg.group_sel.is_none()).and_then(|i| i.acts.iter().find(|a| a.0 == ch)).map(|a| a.2.clone());
            let tab_act = ts[tab].acts.iter().find(|a| a.0 == ch).map(|a| a.2.clone());
            match item_act.or(tab_act) {
                Some(a) => run_act(app, a),
                None => return false,
            }
        }
        _ => return false,
    }
    true
}

fn run_act(app: &mut App, a: Act) {
    match a {
        Act::Toast(s) => app.toast = Some(s),
        Act::Open(o) => {
            app.pg.drill = false;
            app.open(o)
        }
        Act::Form(f) => app.pg.form = Some(f),
        Act::Mut(m) => apply(app, m, vec![]),
    }
}

fn apply(app: &mut App, m: Mut, vals: Vec<String>) {
    let v0 = vals.first().cloned().unwrap_or_default();
    match m {
        Mut::StartRun => {
            let wf: &'static str = match vals.first().map(String::as_str) {
                Some("to-tickets") => "to-tickets",
                Some("arch-review") => "arch-review",
                Some("triage") => "triage",
                Some("pr-lifecycle") => "pr-lifecycle",
                _ => "implement",
            };
            let id = app.pg.next_run;
            app.pg.next_run += 1;
            let subj = vals.get(1).filter(|s| !s.is_empty()).map(|s| format!("#{s}")).unwrap_or_else(|| "manual".into());
            app.pg.runs.insert(0, RunD { id, wf, subject: subj.clone(), state: "running", step: 0, age: "now", trigger: "you, from stead".into(), version: "a1f3c9", env: "docker-host" });
            if app.v().obj != Obj::Workflows {
                app.open(Obj::Workflows);
            }
            let need = app.pg.runs.iter().filter(|r| matches!(r.state, "ask" | "held")).count();
            app.vm().tab = 0;
            app.vm().sel = need;
            app.toast = Some(format!("Started {wf} {subj} (run {id}); `stead workflow start {wf}` does the same"));
        }
        Mut::RunState(i, what) => {
            let r = &mut app.pg.runs[i];
            let (st, msg) = match what {
                "cancel" => ("cancelled", format!("Cancelled {} {}", r.wf, r.subject)),
                "latest" => ("running", format!("Resumed run {} on the newest source; steps whose names still exist were reused", r.id)),
                _ => ("running", format!("Resumed run {} on its pinned version", r.id)),
            };
            r.state = st;
            app.toast = Some(msg);
        }
        Mut::Rerun(i) => {
            let r = app.pg.runs[i].clone();
            let id = app.pg.next_run;
            app.pg.next_run += 1;
            app.pg.runs.insert(0, RunD { id, state: "running", step: 0, age: "now", trigger: format!("rerun of {}", r.id), ..r });
            app.toast = Some(format!("Rerun as {id}, with the same input"));
        }
        Mut::Answer(i, a) => {
            let r = &mut app.pg.runs[i];
            r.state = "running";
            r.step = 2;
            app.inbox.retain(|n| n.id != 3);
            app.toast = Some(format!("Answered “{a}”; sweep continues (and it's gone from Needs you)"));
        }
        Mut::Toggle(k) => {
            let project = app.v().tab == 1;
            let s = schema().into_iter().find(|s| s.key == k).unwrap();
            if cas_check(app, k) {
                return;
            }
            let (cur, ..) = effective(app, &s, project);
            let nv = if cur == "true" { "false" } else { "true" }.to_string();
            if project && s.scope != Scope::Env {
                app.pg.proj.insert(k, Some(nv.clone()));
            } else {
                app.pg.set.insert(k, nv.clone());
            }
            app.toast = Some(format!("{k} = {nv} · saved, live now"));
        }
        Mut::Set(k) => {
            if k == "ui.harness" || k == "profile" {
                app.toast = Some("Saved".into());
                return;
            }
            let project = app.v().tab == 1;
            let s = schema().into_iter().find(|s| s.key == k).unwrap();
            if project && s.scope != Scope::Env {
                app.pg.proj.insert(k, Some(v0.clone()));
            } else {
                app.pg.set.insert(k, if s.ty == "secret" { format!("{{ secret = \"{}\" }}", k.replace('.', "-")) } else { v0.clone() });
            }
            app.toast = Some(if s.ty == "secret" {
                format!("{k}: the value went to the secret store; steady.toml holds a reference")
            } else if s.mise {
                format!("{k} = {v0} · saved · mise owns this key, so the next mise dot apply reverts it")
            } else {
                format!("{k} = {v0} · saved, live now")
            });
        }
        Mut::Override(k) => {
            let s = schema().into_iter().find(|s| s.key == k).unwrap();
            let (cur, ..) = effective(app, &s, false);
            app.pg.proj.insert(k, Some(cur.clone()));
            app.toast = Some(format!("{k}: stead overrides it now, starting from {cur}. Enter edits it"));
        }
        Mut::Clear(k) => {
            app.pg.proj.insert(k, None);
            app.toast = Some(format!("{k}: override cleared, so stead uses the Environment value"));
        }
        Mut::DelStore(k) => {
            app.pg.store_del.insert(k);
            app.toast = Some(format!("Deleted {k}"));
        }
        Mut::Draft(t) => {
            app.pg.drill = false;
            app.new_thread_in("stead", "devbox", "~/Projects/stead", Some(t));
        }
        Mut::Refresh(p) => {
            app.pg.refreshed.insert(p);
            app.toast = Some(format!("{p}: refreshed"));
        }
        Mut::Device(k) => {
            if k == "sidebar.show_new_thread" {
                app.side_new = !app.side_new;
            } else {
                app.side_palette = !app.side_palette;
            }
            app.save_state();
            app.toast = Some(format!("{k} toggled · saved to client.toml"));
        }
        Mut::CloseThread(id) => {
            if v0 == "Delete" {
                app.pg.form = Some(Form { title: "Delete for good?".into(), note: vec![format!("“{}” and its history are deleted permanently. This can't be undone.", app.thread(id).title), "Its Terminals close and their processes are killed.".into()], fields: vec![], sel: 0, submit: Mut::DeleteThread(id), ok: "Delete permanently", error: None });
            } else {
                app.archive_thread(id);
            }
        }
        Mut::DeleteThread(id) => app.delete_thread(id),
        Mut::PrView => {
            app.pg.pr_view = (app.pg.pr_view + 1) % 3;
            if app.pg.variant == 2 && app.pg.expanded.is_none() {
                app.pg.expanded = Some(app.v().sel);
            }
        }
        Mut::Comment(n) => {
            if !v0.trim().is_empty() {
                app.pg.comments.entry(n).or_default().push(v0.clone());
                app.toast = Some(format!("Commented on #{n} as soodoh (gh)"));
            }
        }
        Mut::CloseToggle(n) => {
            if !app.pg.closed.remove(&n) {
                app.pg.closed.insert(n);
            }
            app.toast = Some(format!("#{n} {}", if app.pg.closed.contains(&n) { "closed" } else { "reopened" }));
        }
        Mut::Viewed(f) => {
            if !app.pg.viewed.remove(f) {
                app.pg.viewed.insert(f);
            }
        }
        Mut::Link(n) => {
            app.pg.linked.insert(n);
            app.toast = Some(format!("#{n} linked to “{}” (the real thing asks which Thread)", app.thread(2).title));
        }
    }
}

/// The first Environment edit on docker-host hits a compare-and-swap conflict, to show it.
fn cas_check(app: &mut App, k: &'static str) -> bool {
    if app.pg.env == 1 && !app.pg.cas_tripped {
        app.pg.cas_tripped = true;
        app.pg.form = Some(Form { title: "steady.toml changed on docker-host".into(), note: vec!["The file changed after this page loaded (mise dot apply, 12:03), so nothing was written.".into(), format!("The page has reloaded and {k} still has the value you saw. Save applies your change on top.")], fields: vec![], sel: 0, submit: Mut::Toggle(k), ok: "Save anyway", error: None });
        return true;
    }
    false
}

fn form_key(app: &mut App, k: KeyEvent) {
    let f = app.pg.form.as_mut().unwrap();
    let n = f.fields.len();
    match k.code {
        KeyCode::Esc => app.pg.form = None,
        KeyCode::Down | KeyCode::Tab if n > 0 => f.sel = (f.sel + 1) % n,
        KeyCode::Up | KeyCode::BackTab if n > 0 => f.sel = (f.sel + n - 1) % n,
        KeyCode::Left | KeyCode::Right if n > 0 && !f.fields[f.sel].choices.is_empty() => {
            let fl = &mut f.fields[f.sel];
            let i = fl.choices.iter().position(|c| *c == fl.value).unwrap_or(0);
            let m = fl.choices.len();
            fl.value = fl.choices[if k.code == KeyCode::Right { (i + 1) % m } else { (i + m - 1) % m }].to_string();
        }
        KeyCode::Backspace if n > 0 => {
            f.fields[f.sel].value.pop();
        }
        KeyCode::Char(ch) if n > 0 && f.fields[f.sel].choices.is_empty() => f.fields[f.sel].value.push(ch),
        KeyCode::Enter => {
            let f = app.pg.form.clone().unwrap();
            // steady validates; the form shows its answer in place
            if matches!(f.submit, Mut::StartRun) && f.fields.len() > 1 && f.fields[1].label == "issue" && f.fields[0].value != "arch-review" && f.fields[1].value.parse::<u32>().is_err() {
                let v = &f.fields[1].value;
                app.pg.form.as_mut().unwrap().error = Some(format!("issue: expected a number (s.number()), got “{v}”. Nothing started."));
                return;
            }
            if let Mut::Set(key) = &f.submit {
                let s = schema().into_iter().find(|s| s.key == *key);
                let v = f.fields.first().map(|x| x.value.clone()).unwrap_or_default();
                let num = |x: &str| x.parse::<u32>().is_ok();
                let err = match s.as_ref().map(|s| s.ty) {
                    Some("int") if !num(&v) => Some(format!("{key}: expected a whole number, got “{v}”")),
                    Some("duration") if !(v.len() > 1 && v.ends_with(['s', 'm', 'h']) && num(&v[..v.len() - 1])) => Some(format!("{key}: expected a duration like 30s or 5m, got “{v}”")),
                    _ => None,
                };
                if let Some(e) = err {
                    app.pg.form.as_mut().unwrap().error = Some(e);
                    return;
                }
                if s.is_some() && app.pg.env == 1 && !app.pg.cas_tripped {
                    app.pg.cas_tripped = true;
                    app.pg.form.as_mut().unwrap().error = Some("steady.toml on docker-host changed after this page loaded (mise dot apply, 12:03), so nothing was written. The page has reloaded; Enter saves on top.".into());
                    return;
                }
            }
            app.pg.form = None;
            let vals = f.fields.iter().map(|x| x.value.clone()).collect();
            apply(app, f.submit, vals);
        }
        _ => {}
    }
}

// ---------------- drawing ----------------

pub fn draw(f: &mut Frame, area: Rect, app: &App, v: &crate::View) {
    let ts = tabs(app, &v.obj);
    let tab = v.tab.min(ts.len() - 1);
    let t = &ts[tab];
    let [tabs_r, note_r, body, keys_r] = Layout::vertical([Constraint::Length(1), Constraint::Length(2), Constraint::Fill(1), Constraint::Length(1)]).areas(area);
    let mut spans = vec![];
    let mut x = tabs_r.x;
    for (i, tb) in ts.iter().enumerate() {
        let label = format!(" {} ", tb.name);
        let w = label.chars().count() as u16;
        app.hits.borrow_mut().push((Rect { x, y: tabs_r.y, width: w, height: 1 }, Hit::PageTab(i)));
        x += w + 1;
        spans.push(if i == tab { label.fg(Color::Black).bg(ACCENT).bold() } else { label.fg(Color::Gray).bg(Color::Rgb(40, 40, 48)) });
        spans.push(" ".into());
    }
    let vlabel = format!(" F3 {} ", VARIANTS[app.pg.variant]);
    let used: usize = spans.iter().map(|s| s.width()).sum();
    if used + vlabel.len() < tabs_r.width as usize {
        spans.push(" ".repeat(tabs_r.width as usize - used - vlabel.chars().count()).into());
        spans.push(vlabel.fg(Color::Black).bg(Color::LightGreen));
    }
    f.render_widget(Line::from(spans), tabs_r);
    f.render_widget(Line::from(format!(" {}", t.note)).fg(DIM), note_r);

    let sel = v.sel.min(t.items.len().saturating_sub(1));
    let mut hints: Vec<(String, &str)> = vec![];
    if v.obj == Obj::Usage && tab == 1 {
        crate::costs::draw(f, Rect { x: body.x + 1, width: body.width.saturating_sub(2), ..body }, app);
    } else if t.items.is_empty() {
        f.render_widget(Paragraph::new(vec![blank(), Line::from("   The same list, filtered (a saved filter in the real thing).").fg(DIM)]), body);
    } else if app.pg.drill {
        let it = &t.items[sel];
        let mut d = vec![Line::from(vec!["‹ ".fg(ACCENT), t.name.clone().fg(DIM), format!("   {} of {} · J/K next/previous", sel + 1, t.items.len()).fg(DIM)]), blank()];
        d.extend(it.detail.clone());
        let dr = Rect { x: body.x + 1, width: body.width.saturating_sub(2), ..body };
        link_hits(app, dr, &d, 0);
        f.render_widget(Paragraph::new(d), dr);
        hints.push(("Esc".into(), "back"));
    } else if app.pg.variant == 0 && !drill_mode(app) {
        let [l, r] = Layout::horizontal([Constraint::Percentage(55), Constraint::Fill(1)]).areas(body);
        list(f, l, app, t, sel, false, None);
        let b = Block::new().borders(Borders::LEFT).border_style(Style::new().fg(RULE));
        let inner = b.inner(r);
        f.render_widget(b, r);
        let dr = Rect { x: inner.x + 1, width: inner.width.saturating_sub(1), ..inner };
        link_hits(app, dr, &t.items[sel].detail, 0);
        f.render_widget(Paragraph::new(t.items[sel].detail.clone()), dr);
    } else if app.pg.variant == 2 {
        list(f, body, app, t, sel, true, app.pg.expanded);
        hints.push(("Enter".into(), if app.pg.expanded == Some(sel) { "collapse" } else { "expand" }));
        hints.push(("z".into(), "fold group"));
    } else {
        list(f, body, app, t, sel, false, None);
        hints.push(("Enter".into(), "open"));
    }
    if app.pg.group_sel.is_some() && app.pg.variant == 2 {
        hints.retain(|h| h.0 != "Enter");
        hints.push(("Enter/z".into(), "open or fold group"));
    } else if let Some(it) = t.items.get(sel) {
        for (k, l, _) in &it.acts {
            hints.push((if *k == '\n' { "Enter".into() } else { k.to_string() }, l));
        }
    }
    for (k, l, _) in &t.acts {
        hints.push((k.to_string(), l));
    }
    hints.push(("Tab".into(), "next tab"));
    let mut ks = vec![];
    for (k, l) in hints {
        ks.push(format!(" {k} ").fg(Color::Black).bg(Color::Gray));
        ks.push(format!(" {l}  ").fg(Color::Gray));
    }
    f.render_widget(Line::from(ks), keys_r);
}

fn list(f: &mut Frame, area: Rect, app: &App, t: &Tab, sel: usize, outline: bool, expanded: Option<usize>) {
    let mut lines: Vec<(Line, Option<usize>)> = vec![];
    let mut last = String::new();
    let w = area.width as usize;
    for (i, it) in t.items.iter().enumerate() {
        if it.group != last {
            last = it.group.clone();
            let count = t.items.iter().filter(|x| x.group == it.group).count();
            let folded = outline && app.pg.folded.contains(&it.group);
            if !lines.is_empty() {
                lines.push((blank(), None));
            }
            let chev = if outline { if folded { "▸ " } else { "▾ " } } else { "" };
            let label = format!(" {chev}{}", it.group.to_uppercase());
            let pad = w.saturating_sub(label.chars().count() + count.to_string().len() + 1);
            let gsel = outline && app.pg.group_sel.as_deref() == Some(it.group.as_str());
            let head = Line::from(vec![if gsel { "▌".fg(Color::LightMagenta) } else { " ".into() }, label.bold().fg(Color::White), " ".repeat(pad.saturating_sub(1)).into(), format!("{count} ").fg(Color::Gray)]).bg(if gsel { SEL } else { BAND });
            lines.push((head, if outline { Some(GROUP + i) } else { None }));
        }
        if outline && app.pg.folded.contains(&it.group) {
            continue;
        }
        let on = i == sel && !(outline && app.pg.group_sel.is_some());
        let mut spans = vec![if on { "▌".fg(Color::LightMagenta) } else { " ".into() }];
        // narrow widths keep only the leading columns; the detail has the rest
        spans.extend(it.cols.iter().take(if w < 60 { 3 } else { usize::MAX }).cloned());
        let l = Line::from(spans);
        lines.push((if on { l.bg(SEL) } else { l }, Some(i)));
        if outline && expanded == Some(i) {
            for d in &it.detail {
                let mut s = vec!["   │ ".fg(ACCENT)];
                s.extend(d.spans.iter().cloned().map(|x| x.patch_style(d.style)));
                lines.push((Line::from(s), Some(i)));
            }
            lines.push((Line::from("   └".fg(ACCENT)), Some(i)));
        }
    }
    let target = match (&app.pg.group_sel, outline) {
        (Some(g), true) => t.items.iter().position(|it| &it.group == g).map(|f| GROUP + f).unwrap_or(sel),
        _ => sel,
    };
    let sel_line = lines.iter().position(|(_, i)| *i == Some(target)).unwrap_or(0);
    let hgt = area.height as usize;
    let mut scroll = sel_line.saturating_sub(hgt.saturating_sub(6));
    if outline && expanded == Some(sel) {
        let end = lines.iter().rposition(|(_, i)| *i == Some(sel)).unwrap_or(sel_line);
        if end >= scroll + hgt {
            scroll = (end + 1).saturating_sub(hgt).min(sel_line.saturating_sub(1));
        }
    }
    for (n, (_, i)) in lines.iter().enumerate().skip(scroll).take(hgt) {
        if let Some(i) = i {
            app.hits.borrow_mut().push((Rect { x: area.x, y: area.y + (n - scroll) as u16, width: area.width, height: 1 }, Hit::PageRow(*i)));
        }
    }
    {
        let ls: Vec<Line> = lines.iter().map(|(l, _)| l.clone()).collect();
        link_hits(app, area, &ls, scroll);
    }
    f.render_widget(Paragraph::new(lines.into_iter().map(|(l, _)| l).collect::<Vec<_>>()).scroll((scroll as u16, 0)), area);
}

pub fn draw_form(f: &mut Frame, area: Rect, app: &App) {
    let Some(fm) = &app.pg.form else { return };
    let w = 80.min(area.width.saturating_sub(2));
    let inner_w = (w as usize).saturating_sub(4).max(10);
    let note_rows: usize = fm.note.iter().map(|n| n.chars().count().div_ceil(inner_w).max(1)).sum();
    let err_rows = fm.error.as_ref().map_or(0, |e| 1 + e.chars().count().div_ceil(inner_w));
    let hgt = (5 + note_rows + 1 + fm.fields.len() * 2 + err_rows + 1) as u16;
    let r = Rect { x: area.x + (area.width - w) / 2, y: area.y + area.height.saturating_sub(hgt) / 3, width: w, height: hgt.min(area.height) };
    *app.modal.borrow_mut() = Some(r);
    f.render_widget(Clear, r);
    let b = Block::bordered().border_type(BorderType::Rounded).border_style(Style::new().fg(ACCENT)).title(format!(" {} ", fm.title).bold());
    let inner = b.inner(r);
    f.render_widget(b, r);
    let mut l = vec![];
    for n in &fm.note {
        l.push(Line::from(format!(" {n}")).fg(Color::Gray));
    }
    l.push(blank());
    for (i, fl) in fm.fields.iter().enumerate() {
        let on = i == fm.sel;
        let val = if fl.secret { "•".repeat(fl.value.chars().count()) } else { fl.value.clone() };
        let shown = if fl.choices.is_empty() { format!("{val}{}", if on { "▏" } else { "" }) } else { format!("‹ {val} ›") };
        l.push(Line::from(vec![if on { "▌".fg(Color::LightMagenta) } else { " ".into() }, c(&fl.label, 22, if on { Color::White } else { Color::Gray }), Span::styled(format!(" {shown:<38}"), Style::new().bg(Color::Rgb(30, 30, 38)).fg(Color::White))]));
        l.push(Line::from(format!("{:23}{}", "", fl.hint)).fg(DIM));
    }
    if let Some(e) = &fm.error {
        l.push(blank());
        l.push(Line::from(format!(" ✗ {e}")).fg(Color::Red).add_modifier(Modifier::BOLD));
    }
    l.push(blank());
    l.push(Line::from(vec![" Enter ".fg(Color::Black).bg(ACCENT), format!(" {}   ", fm.ok).into(), " Esc ".fg(Color::Black).bg(Color::Gray), " cancel".into()]));
    f.render_widget(Paragraph::new(l).wrap(ratatui::widgets::Wrap { trim: false }), inner);
}

pub fn click_row(app: &mut App, i: usize) {
    if i >= GROUP {
        // a click on a group header folds or opens it, and selects it
        let obj = app.v().obj.clone();
        let ts = tabs(app, &obj);
        let tab = app.v().tab.min(ts.len() - 1);
        if let Some(g) = ts[tab].items.get(i - GROUP).map(|it| it.group.clone()) {
            if !app.pg.folded.remove(&g) {
                app.pg.folded.insert(g.clone());
            }
            app.pg.group_sel = Some(g);
            app.vm().focus = crate::Focus::Page;
        }
        return;
    }
    app.pg.group_sel = None;
    let same = app.v().sel == i;
    app.vm().sel = i;
    app.vm().focus = crate::Focus::Page;
    match app.pg.variant {
        2 => app.pg.expanded = if app.pg.expanded == Some(i) { None } else { Some(i) },
        _ if same && drill_mode(app) => app.pg.drill = true,
        _ => {}
    }
}
