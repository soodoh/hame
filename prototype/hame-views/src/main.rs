//! PROTOTYPE — throwaway. Answers "how should hame look and move?" (soodoh/hame#37).
//!
//! Three navigation variants (F2) × three multiplexer modes (F3) over fake data.
//! Nothing talks to a stead; every action is a stub that shows a toast.

mod data;
mod ui;

use crossterm::event::{self, KeyCode, KeyEvent, KeyModifiers};
use data::*;
use std::collections::{HashMap, HashSet};

#[derive(Clone, PartialEq, Debug)]
pub enum Obj {
    Home,
    Thread(usize),
    Subagent(usize, usize),
    Terminal(usize),
    Inbox,
    Settings,
    Diff(usize),
    /// A program hame launches but does not draw: $EDITOR, $PAGER, a Takeover TUI.
    External(String, String),
}

#[derive(Clone, Copy, PartialEq)]
pub enum Mux {
    None,
    Herdr,
    Tmux,
}

pub const VARIANTS: [&str; 3] = ["A one object per View", "B rail + object", "C table + command bar"];

#[derive(Clone)]
pub enum PickerKind {
    GoTo,
    NewEnv,
    NewProject(&'static str),
    NewProfile(&'static str, &'static str),
    Files,
    Slash { skills_only: bool },
}

#[derive(Clone)]
pub struct Picker {
    pub kind: PickerKind,
    pub query: String,
    pub sel: usize,
}

#[derive(Clone)]
pub enum PAct {
    Open(Obj),
    NewEnv(&'static str),
    NewProject(&'static str, &'static str),
    NewProfile(&'static str, &'static str, &'static str),
    Slash(&'static str),
    Toast(String),
}

pub struct View {
    pub obj: Obj,
    pub back: Vec<Obj>,
    pub sel: usize,
    pub scroll: u16,
    pub composer: String,
    pub tab: usize,
    pub picker: Option<Picker>,
    pub qsel: Option<usize>,
    pub rail_focus: bool,
    pub rail_sel: usize,
    pub cmdline: Option<String>,
    pub filter: String,
}

impl View {
    pub fn new(obj: Obj) -> Self {
        View { obj, back: vec![], sel: 0, scroll: 0, composer: String::new(), tab: 0, picker: None, qsel: None, rail_focus: false, rail_sel: 0, cmdline: None, filter: String::new() }
    }
}

#[derive(Clone)]
pub enum Target {
    Obj(Obj),
    Toast(String),
    None,
}

#[derive(Clone)]
pub struct Entry {
    pub section: &'static str,
    pub kind: &'static str,
    pub glyph: (String, ratatui::style::Color),
    pub title: String,
    pub meta: String,
    pub target: Target,
}

pub struct App {
    pub variant: usize,
    pub mux: Mux,
    pub panes: Vec<View>,
    pub focus: usize,
    pub threads: Vec<ThreadMeta>,
    pub inbox: Vec<NeedsYou>,
    pub queues: HashMap<usize, Vec<String>>,
    pub answered: HashSet<usize>,
    pub limit_armed: bool,
    pub activity: u8,
    pub show_workflow: bool,
    pub overrides: HashSet<&'static str>,
    pub device_keep: HashMap<usize, bool>,
    pub toast: Option<String>,
    pub quit: bool,
    pub next_id: usize,
}

impl App {
    fn new() -> Self {
        let mut queues = HashMap::new();
        queues.insert(1, vec!["after clippy, run the full nextest suite".to_string(), "then update the PR description".to_string()]);
        App {
            variant: 0,
            mux: Mux::None,
            panes: vec![View::new(Obj::Home)],
            focus: 0,
            threads: threads(),
            inbox: needs_you(),
            queues,
            answered: HashSet::new(),
            limit_armed: true,
            activity: 0,
            show_workflow: false,
            overrides: ["worktrees.setup_command"].into_iter().collect(),
            device_keep: HashMap::new(),
            toast: Some("Welcome. F2 switches variant, F3 switches multiplexer. Ctrl-P goes anywhere.".into()),
            quit: false,
            next_id: 100,
        }
    }

    pub fn thread(&self, id: usize) -> &ThreadMeta {
        self.threads.iter().find(|t| t.id == id).unwrap_or(&self.threads[0])
    }
    fn thread_mut(&mut self, id: usize) -> Option<&mut ThreadMeta> {
        self.threads.iter_mut().find(|t| t.id == id)
    }
    pub fn v(&self) -> &View {
        &self.panes[self.focus]
    }
    fn vm(&mut self) -> &mut View {
        &mut self.panes[self.focus]
    }

    pub fn obj_title(&self, o: &Obj) -> String {
        match o {
            Obj::Home => "hame · home".into(),
            Obj::Thread(id) => self.thread(*id).title.into(),
            Obj::Subagent(_, sid) => subagents().into_iter().find(|s| s.sid == *sid).map(|s| s.name).unwrap_or("subagent").into(),
            Obj::Terminal(id) => terminals().into_iter().find(|t| t.id == *id).map(|t| t.title).unwrap_or("terminal").into(),
            Obj::Inbox => "Needs you".into(),
            Obj::Settings => "Settings".into(),
            Obj::Diff(id) => format!("Diff · {}", self.thread(*id).title),
            Obj::External(t, _) => t.clone(),
        }
    }

    fn adapter_cmd(&self, o: &Obj) -> String {
        let target = match o {
            Obj::Thread(id) => format!("thread:t{id}"),
            Obj::Subagent(t, s) => format!("subagent:t{t}/s{s}"),
            Obj::Terminal(id) => format!("terminal:x{id}"),
            Obj::External(t, _) => t.clone(),
            other => format!("{other:?}").to_lowercase(),
        };
        match self.mux {
            Mux::Herdr => format!("herdr layout.apply split-right ▸ `hame view {target}` · report_agent"),
            Mux::Tmux => format!("tmux split-window -h 'hame view {target}' ; set -p @hame_object {target}"),
            Mux::None => String::new(),
        }
    }

    /// Open an object: a new pane through the adapter when a multiplexer exists, else retarget in place.
    pub fn open(&mut self, obj: Obj, force_in_place: bool) {
        if self.mux == Mux::None || force_in_place {
            self.retarget(obj);
            return;
        }
        if let Some(i) = self.panes.iter().position(|p| p.obj == obj) {
            self.focus = i;
            self.toast = Some(format!("Already shown in pane {} (one reporting View per object) → focused it", i + 1));
            return;
        }
        self.toast = Some(self.adapter_cmd(&obj));
        if self.panes.len() >= 3 {
            self.panes.pop();
        }
        self.panes.push(View::new(obj));
        self.focus = self.panes.len() - 1;
    }

    fn retarget(&mut self, obj: Obj) {
        let v = self.vm();
        if v.obj == obj {
            return;
        }
        let old = std::mem::replace(&mut v.obj, obj);
        v.back.push(old);
        v.sel = 0;
        v.scroll = 0;
        v.tab = 0;
        v.qsel = None;
        v.composer.clear();
    }

    fn back(&mut self) {
        let v = self.vm();
        if let Some(o) = v.back.pop() {
            v.obj = o;
            v.sel = 0;
            v.scroll = 0;
            v.qsel = None;
        }
    }

    // ---------- list models shared by renderer and key handler ----------

    pub fn home_entries(&self) -> Vec<Entry> {
        use ratatui::style::Color;
        let mut e = vec![];
        for n in &self.inbox {
            e.push(Entry { section: "Needs you", kind: "needs", glyph: ("◆".into(), Color::Magenta), title: format!("{} · {}", n.kind, n.text), meta: n.source.into(), target: Target::Obj(Obj::Inbox) });
        }
        for t in terminals() {
            let (g, c, meta) = if t.failed { ("✗", Color::Red, "exit 1 · r Retry · c Continue anyway".to_string()) } else { ("▣", Color::Cyan, "running".to_string()) };
            let tied = t.thread.map(|id| format!(" · for “{}”", self.thread(id).title)).unwrap_or_default();
            e.push(Entry { section: "Open items", kind: "terminal", glyph: (g.into(), c), title: t.title.into(), meta: format!("{meta}{tied}"), target: Target::Obj(Obj::Terminal(t.id)) });
        }
        for t in self.threads.iter().filter(|t| [1, 3].contains(&t.id)) {
            e.push(self.thread_entry("Open items", t));
        }
        for (sec, name) in [(Section::Pinned, "Pinned"), (Section::Active, "Active"), (Section::Settled, "Settled")] {
            for t in self.threads.iter().filter(|t| t.section == sec && (!t.workflow || self.show_workflow)) {
                e.push(self.thread_entry(name, t));
            }
            if sec == Section::Active && !self.show_workflow {
                e.push(Entry { section: "Active", kind: "hidden", glyph: ("⋯".into(), Color::DarkGray), title: format!("{} workflow threads hidden", HIDDEN_WORKFLOW_THREADS + 2), meta: "w show".into(), target: Target::None });
            }
        }
        for r in runs() {
            e.push(Entry { section: "Workflow runs", kind: "run", glyph: ("▶".into(), r.color), title: r.name.into(), meta: format!("{} · {}", r.state, r.step), target: Target::Toast(format!("Run view for “{}” is not prototyped; Runs open like Threads", r.name)) });
        }
        for p in prs() {
            e.push(Entry { section: "Pull requests", kind: "pr", glyph: ("⇅".into(), if p.state == "open" { Color::Green } else { Color::Magenta }), title: format!("#{} {}", p.num, p.title), meta: format!("{} · {}", p.state, p.checks), target: Target::Toast(format!("gh pr view {} --web", p.num)) });
        }
        for (n, t, s) in issues() {
            e.push(Entry { section: "Issues", kind: "issue", glyph: ("◎".into(), Color::Green), title: format!("#{n} {t}"), meta: s.into(), target: Target::Toast(format!("gh issue view {n} --web")) });
        }
        e
    }

    fn thread_entry(&self, section: &'static str, t: &ThreadMeta) -> Entry {
        let (g, c) = t.status.glyph();
        let wf = if t.workflow { " · workflow" } else { "" };
        Entry { section, kind: "thread", glyph: (g.into(), c), title: t.title.into(), meta: format!("{} · {} · {}{}", t.harness.tag().0, t.env, t.age, wf), target: Target::Obj(Obj::Thread(t.id)) }
    }

    pub fn rail_entries(&self) -> Vec<Entry> {
        let mut e: Vec<Entry> = self.home_entries().into_iter().filter(|e| matches!(e.section, "Needs you" | "Open items" | "Pinned" | "Active" | "Settled")).collect();
        e.insert(0, Entry { section: "Go", kind: "nav", glyph: ("⌂".into(), ratatui::style::Color::Cyan), title: "Project home".into(), meta: String::new(), target: Target::Obj(Obj::Home) });
        e.insert(1, Entry { section: "Go", kind: "nav", glyph: ("⚙".into(), ratatui::style::Color::Cyan), title: "Settings".into(), meta: String::new(), target: Target::Obj(Obj::Settings) });
        e
    }

    pub fn c_resources() -> [&'static str; 7] {
        ["all", "threads", "needs", "items", "runs", "prs", "issues"]
    }

    /// The list the focused part of a View currently selects in.
    pub fn list_for(&self, v: &View) -> Vec<Entry> {
        if self.variant == 1 && v.rail_focus {
            return self.rail_entries();
        }
        match v.obj {
            Obj::Home => {
                let all = self.home_entries();
                match self.variant {
                    1 => all.into_iter().filter(|e| matches!(e.section, "Workflow runs" | "Pull requests" | "Issues")).collect(),
                    2 => {
                        let res = Self::c_resources()[v.tab];
                        all.into_iter()
                            .filter(|e| match res {
                                "all" => true,
                                "threads" => e.kind == "thread" && e.section != "Open items" || e.kind == "hidden",
                                "needs" => e.kind == "needs",
                                "items" => e.section == "Open items",
                                "runs" => e.kind == "run",
                                "prs" => e.kind == "pr",
                                _ => e.kind == "issue",
                            })
                            .filter(|e| v.filter.is_empty() || e.title.to_lowercase().contains(&v.filter.to_lowercase()))
                            .collect()
                    }
                    _ => all,
                }
            }
            Obj::Inbox => self.home_entries().into_iter().filter(|e| e.kind == "needs").collect(),
            _ => vec![],
        }
    }

    pub fn picker_items(&self, p: &Picker) -> Vec<(String, String, PAct)> {
        let mut items: Vec<(String, String, PAct)> = match &p.kind {
            PickerKind::GoTo => {
                let mut v = vec![
                    ("⌂ Project home".to_string(), "hame".to_string(), PAct::Open(Obj::Home)),
                    ("◆ Needs you".into(), format!("{} waiting", self.inbox.len()), PAct::Open(Obj::Inbox)),
                    ("⚙ Settings".into(), "devbox".into(), PAct::Open(Obj::Settings)),
                ];
                for t in self.threads.iter().filter(|t| t.section != Section::Archived || !p.query.is_empty()) {
                    let arch = if t.section == Section::Archived { " · archived" } else { "" };
                    v.push((format!("{} {}", t.status.glyph().0, t.title), format!("{} · {}{}", t.harness.tag().0, t.env, arch), PAct::Open(Obj::Thread(t.id))));
                }
                for t in terminals() {
                    v.push((format!("▣ {}", t.title), "terminal".into(), PAct::Open(Obj::Terminal(t.id))));
                }
                for s in subagents() {
                    v.push((format!("◇ {}", s.name), "subagent of “Worktree cleanup…”".into(), PAct::Open(Obj::Subagent(1, s.sid))));
                }
                v
            }
            PickerKind::NewEnv => envs().into_iter().map(|(e, d)| (e.to_string(), d.to_string(), PAct::NewEnv(e))).collect(),
            PickerKind::NewProject(env) => projects(env).into_iter().map(|p| (p.to_string(), format!("on {env}"), PAct::NewProject(env, p))).collect(),
            PickerKind::NewProfile(env, proj) => profiles().into_iter().map(|(n, d)| (n.to_string(), d.to_string(), PAct::NewProfile(env, proj, n))).collect(),
            PickerKind::Files => files().into_iter().map(|f| (f.to_string(), "$EDITOR in a new pane".into(), PAct::Open(Obj::External(format!("nvim +88 {f}"), "editor".into())))).collect(),
            PickerKind::Slash { skills_only } => {
                let mut v: Vec<(String, String, PAct)> = vec![];
                if !skills_only {
                    for (c, d) in [("/pin", "hame · Pin"), ("/settle", "hame · Settle"), ("/archive", "hame · Archive"), ("/fork", "hame · Fork into a new Thread"), ("/rewind", "hame · Rewind files + log to a turn"), ("/fresh", "hame · Fresh session (replaces /clear)"), ("/takeover", "hame · open the native TUI"), ("/diff", "hame · diff View"), ("/profile", "hame · switch Harness profile (Handoff if needed)"), ("/compact", "claude · passed through"), ("/model", "claude · mapped to profile model"), ("/cost", "claude · Takeover only"), ("/review", "claude · custom command, passed through")] {
                        v.push((c.into(), d.into(), PAct::Slash(c)));
                    }
                }
                for (s, d) in [("$grilling", "skill · user"), ("$tdd", "skill · user"), ("$diagnosing-bugs", "skill · user"), ("$research", "skill · project")] {
                    v.push((s.into(), d.into(), PAct::Slash(s)));
                }
                v
            }
        };
        let q = p.query.trim_start_matches(['/', '$']).to_lowercase();
        if !q.is_empty() {
            items.retain(|(a, b, _)| a.to_lowercase().contains(&q) || b.to_lowercase().contains(&q));
        }
        items
    }

    // ---------- keys ----------

    fn key(&mut self, k: KeyEvent) {
        let ctrl = k.modifiers.contains(KeyModifiers::CONTROL);
        let alt = k.modifiers.contains(KeyModifiers::ALT);
        self.toast = None;
        match k.code {
            KeyCode::Char('q') if ctrl => return self.quit = true,
            KeyCode::Char('c') if ctrl => return self.quit = true,
            KeyCode::F(2) => {
                self.variant = (self.variant + 1) % 3;
                self.toast = Some(format!("Variant {}", VARIANTS[self.variant]));
                return;
            }
            KeyCode::F(3) => {
                self.mux = match self.mux {
                    Mux::None => Mux::Herdr,
                    Mux::Herdr => Mux::Tmux,
                    Mux::Tmux => Mux::None,
                };
                if self.mux == Mux::None {
                    let f = self.focus;
                    let keep = self.panes.swap_remove(f);
                    self.panes = vec![keep];
                    self.focus = 0;
                }
                self.toast = Some(match self.mux {
                    Mux::None => "No multiplexer: hame retargets this View in place; Esc goes back".into(),
                    Mux::Herdr => "Inside herdr: opening an object asks the adapter for a pane".into(),
                    Mux::Tmux => "Inside tmux: opening an object splits a pane".into(),
                });
                return;
            }
            KeyCode::F(4) => {
                self.focus = (self.focus + 1) % self.panes.len();
                return;
            }
            KeyCode::F(8) => {
                if self.panes.len() > 1 {
                    let o = self.panes.remove(self.focus);
                    self.focus = self.focus.min(self.panes.len() - 1);
                    self.toast = Some(format!("Closed the View of “{}”; the object keeps running", self.obj_title(&o.obj)));
                }
                return;
            }
            _ => {}
        }

        if self.v().picker.is_some() {
            return self.picker_key(k);
        }
        if self.v().cmdline.is_some() {
            return self.cmdline_key(k);
        }
        match k.code {
            KeyCode::Char('p') if ctrl => return self.vm().picker = Some(Picker { kind: PickerKind::GoTo, query: String::new(), sel: 0 }),
            KeyCode::Char('n') if ctrl => return self.vm().picker = Some(Picker { kind: PickerKind::NewEnv, query: String::new(), sel: 0 }),
            KeyCode::Char('b') if ctrl && self.variant == 1 => {
                let v = self.vm();
                v.rail_focus = !v.rail_focus;
                return;
            }
            _ => {}
        }

        if self.variant == 1 && self.v().rail_focus {
            return self.list_key(k, true);
        }

        let obj = self.v().obj.clone();
        match obj {
            Obj::Home => self.home_key(k),
            Obj::Inbox => self.inbox_key(k),
            Obj::Thread(id) => self.thread_key(id, k, ctrl, alt),
            Obj::Subagent(tid, sid) => self.subagent_key(tid, sid, k, ctrl),
            Obj::Terminal(id) => match k.code {
                KeyCode::Char('r') if id == 2 => self.toast = Some("Retrying setup command in the same Terminal…".into()),
                KeyCode::Char('c') if id == 2 => self.toast = Some("Continuing without setup; the Thread starts in the worktree as is".into()),
                KeyCode::Esc => self.back(),
                _ => {}
            },
            Obj::Settings => self.settings_key(k),
            Obj::Diff(id) => match k.code {
                KeyCode::Left => self.vm().tab = (self.v().tab + 3) % 4,
                KeyCode::Right => self.vm().tab = (self.v().tab + 1) % 4,
                KeyCode::Char(c @ '1'..='4') => self.vm().tab = c as usize - '1' as usize,
                KeyCode::Up | KeyCode::Char('k') => self.vm().sel = self.v().sel.saturating_sub(1),
                KeyCode::Down | KeyCode::Char('j') => self.vm().sel = (self.v().sel + 1).min(3),
                KeyCode::Char('p') => self.open(Obj::External(format!("git diff {} | delta", ["@{turn}", "@{thread}", "HEAD", "main...HEAD"][self.v().tab]), "pager".into()), false),
                KeyCode::Enter => self.open(Obj::External("nvim +88 crates/stead/src/worktree.rs".into(), "editor".into()), false),
                KeyCode::Esc => self.back(),
                _ => {
                    let _ = id;
                }
            },
            Obj::External(_, kind) => {
                if k.code == KeyCode::Esc || (ctrl && k.code == KeyCode::Char(']')) {
                    if kind == "takeover" {
                        self.toast = Some("Takeover ended · caught up 2 log items written in the native TUI".into());
                    }
                    self.back();
                }
            }
        }
    }

    fn list_key(&mut self, k: KeyEvent, rail: bool) {
        let list = self.list_for(self.v());
        let n = list.len().max(1);
        let cur = if rail { self.v().rail_sel } else { self.v().sel };
        let set = |app: &mut App, i: usize| {
            if rail {
                app.vm().rail_sel = i
            } else {
                app.vm().sel = i
            }
        };
        match k.code {
            KeyCode::Up | KeyCode::Char('k') => set(self, cur.saturating_sub(1)),
            KeyCode::Down | KeyCode::Char('j') => set(self, (cur + 1).min(n - 1)),
            KeyCode::Enter | KeyCode::Char('o') => {
                if let Some(e) = list.get(cur) {
                    match e.target.clone() {
                        Target::Obj(o) => {
                            // B's rail retargets the object beside it; `o` asks for a pane instead.
                            let in_place = self.variant == 1 && rail && k.code == KeyCode::Enter;
                            self.open(o, in_place);
                            if self.variant == 1 {
                                self.vm().rail_focus = false;
                            }
                        }
                        Target::Toast(s) => self.toast = Some(s),
                        Target::None => {}
                    }
                }
            }
            KeyCode::Char('w') => {
                self.show_workflow = !self.show_workflow;
                self.toast = Some(if self.show_workflow { "Showing workflow-tagged Threads".into() } else { "Hiding workflow-tagged Threads (Device preference)".into() });
            }
            KeyCode::Char('r') if list.get(cur).is_some_and(|e| e.glyph.0 == "✗") => self.toast = Some("Retrying worktree setup…".into()),
            KeyCode::Char('c') if list.get(cur).is_some_and(|e| e.glyph.0 == "✗") => self.toast = Some("Continuing without setup".into()),
            KeyCode::Char('i') => self.open(Obj::Inbox, false),
            KeyCode::Char(',') => self.open(Obj::Settings, false),
            KeyCode::Char('f') => self.vm().picker = Some(Picker { kind: PickerKind::Files, query: String::new(), sel: 0 }),
            KeyCode::Esc => self.back(),
            _ => {}
        }
    }

    fn home_key(&mut self, k: KeyEvent) {
        if self.variant == 2 {
            match k.code {
                KeyCode::Char(':') => return self.vm().cmdline = Some(String::new()),
                KeyCode::Char('/') => return self.vm().cmdline = Some("/".into()),
                KeyCode::Tab => {
                    let v = self.vm();
                    v.tab = (v.tab + 1) % App::c_resources().len();
                    v.sel = 0;
                    return;
                }
                _ => {}
            }
        }
        self.list_key(k, false)
    }

    fn cmdline_key(&mut self, k: KeyEvent) {
        let v = self.vm();
        let line = v.cmdline.as_mut().unwrap();
        match k.code {
            KeyCode::Esc => v.cmdline = None,
            KeyCode::Backspace => {
                line.pop();
            }
            KeyCode::Char(c) => line.push(c),
            KeyCode::Enter => {
                let l = v.cmdline.take().unwrap();
                if let Some(f) = l.strip_prefix('/') {
                    v.filter = f.to_string();
                    v.sel = 0;
                } else {
                    let cmd = l.trim();
                    if let Some(i) = App::c_resources().iter().position(|r| *r == cmd || r.starts_with(cmd) && !cmd.is_empty()) {
                        v.tab = i;
                        v.sel = 0;
                        v.filter.clear();
                    } else {
                        match cmd {
                            "settings" | "set" => self.open(Obj::Settings, false),
                            "inbox" | "needs-you" => self.open(Obj::Inbox, false),
                            "new" => self.vm().picker = Some(Picker { kind: PickerKind::NewEnv, query: String::new(), sel: 0 }),
                            "files" => self.vm().picker = Some(Picker { kind: PickerKind::Files, query: String::new(), sel: 0 }),
                            _ => self.toast = Some(format!("unknown :{cmd}  (try :threads :needs :items :runs :prs :issues :settings :new :files)")),
                        }
                    }
                }
            }
            _ => {}
        }
    }

    fn inbox_key(&mut self, k: KeyEvent) {
        let list = self.list_for(self.v());
        let sel = self.v().sel.min(list.len().saturating_sub(1));
        let Some(item) = self.inbox.get(sel).cloned() else {
            if k.code == KeyCode::Esc {
                self.back()
            }
            return;
        };
        let resolve = |app: &mut App, how: &str| {
            app.inbox.retain(|n| n.id != item.id);
            if let Some(t) = item.thread {
                app.answered.insert(t);
                if let Some(tm) = app.thread_mut(t) {
                    tm.status = Status::Working;
                }
            }
            app.toast = Some(format!("{} → {how} (answered from this device; withdrawn everywhere)", item.kind));
        };
        match (item.kind, k.code) {
            (_, KeyCode::Up | KeyCode::Char('k')) => self.vm().sel = sel.saturating_sub(1),
            (_, KeyCode::Down | KeyCode::Char('j')) => self.vm().sel = (sel + 1).min(list.len() - 1),
            (_, KeyCode::Enter) => {
                if let Some(t) = item.thread {
                    self.open(Obj::Thread(t), false)
                } else {
                    self.toast = Some("Run view not prototyped".into())
                }
            }
            ("Approval", KeyCode::Char('y')) => resolve(self, "allowed once"),
            ("Approval", KeyCode::Char('a')) => resolve(self, "allowed for this Thread"),
            ("Approval", KeyCode::Char('n')) => resolve(self, "denied"),
            ("Question", KeyCode::Char(c @ '1'..='3')) => resolve(self, item.options[c as usize - '1' as usize]),
            ("Question", KeyCode::Char('t')) => self.open(Obj::Thread(2), false),
            ("Run ask", KeyCode::Char('y')) => resolve(self, "yes"),
            ("Run ask", KeyCode::Char('n')) => resolve(self, "no"),
            (_, KeyCode::Esc) => self.back(),
            _ => {}
        }
    }

    fn settings_key(&mut self, k: KeyEvent) {
        let rows = match self.v().tab {
            0 | 1 => env_settings().len(),
            2 => profiles().len(),
            _ => device_prefs().len(),
        };
        let sel = self.v().sel;
        match k.code {
            KeyCode::Left => {
                let v = self.vm();
                v.tab = (v.tab + 3) % 4;
                v.sel = 0;
            }
            KeyCode::Right | KeyCode::Tab => {
                let v = self.vm();
                v.tab = (v.tab + 1) % 4;
                v.sel = 0;
            }
            KeyCode::Up | KeyCode::Char('k') => self.vm().sel = sel.saturating_sub(1),
            KeyCode::Down | KeyCode::Char('j') => self.vm().sel = (sel + 1).min(rows - 1),
            KeyCode::Char('o') if self.v().tab == 1 => {
                let key = env_settings()[sel].0;
                self.overrides.insert(key);
                self.toast = Some(format!("Added a Project override for {key} (CAS write to stead.toml)"));
            }
            KeyCode::Char('x') if self.v().tab == 1 => {
                let key = env_settings()[sel].0;
                self.overrides.remove(key);
                self.toast = Some(format!("Cleared the Project override; {key} inherits again"));
            }
            KeyCode::Char(' ') if self.v().tab == 3 => {
                let e = self.device_keep.entry(sel).or_insert(false);
                *e = !*e;
            }
            KeyCode::Char('d') if self.v().tab == 3 => {
                self.device_keep.remove(&sel);
            }
            KeyCode::Enter => self.toast = Some("Edit inline; saved through stead with compare-and-swap, hot-reloaded all-or-nothing".into()),
            KeyCode::Esc => self.back(),
            _ => {}
        }
    }

    fn thread_key(&mut self, id: usize, k: KeyEvent, ctrl: bool, alt: bool) {
        let t = self.thread(id).clone();
        let question_open = id == 2 && !self.answered.contains(&2);
        // queue-select mode
        if let Some(q) = self.v().qsel {
            let queue = self.queues.entry(id).or_default();
            let shift = k.modifiers.contains(KeyModifiers::SHIFT);
            match k.code {
                KeyCode::Up | KeyCode::Char('K') if shift || k.code == KeyCode::Char('K') => {
                    if q > 0 {
                        queue.swap(q, q - 1);
                        self.vm().qsel = Some(q - 1);
                    }
                }
                KeyCode::Down | KeyCode::Char('J') if shift || k.code == KeyCode::Char('J') => {
                    if q + 1 < queue.len() {
                        queue.swap(q, q + 1);
                        self.vm().qsel = Some(q + 1);
                    }
                }
                KeyCode::Up => self.vm().qsel = Some(q.saturating_sub(1)),
                KeyCode::Down => {
                    if q + 1 < queue.len() {
                        self.vm().qsel = Some(q + 1)
                    } else {
                        self.vm().qsel = None
                    }
                }
                KeyCode::Char('e') => {
                    let m = queue.remove(q);
                    let v = self.vm();
                    v.composer = m;
                    v.qsel = None;
                    self.toast = Some("Editing queued message; Tab re-queues it".into());
                }
                KeyCode::Char('x') | KeyCode::Delete => {
                    queue.remove(q);
                    let n = queue.len();
                    self.vm().qsel = if n == 0 { None } else { Some(q.min(n - 1)) };
                    self.toast = Some("Cancelled queued message".into());
                }
                KeyCode::Esc => self.vm().qsel = None,
                _ => {}
            }
            return;
        }
        match k.code {
            KeyCode::Char('f') if ctrl => {
                self.activity = (self.activity + 1) % 3;
                self.toast = Some(["Activity: show all", "Activity: hide successful tool calls", "Activity: Zen (messages only)"][self.activity as usize].into());
            }
            KeyCode::Char('d') if ctrl => self.open(Obj::Diff(id), false),
            KeyCode::Char('e') if ctrl => self.vm().picker = Some(Picker { kind: PickerKind::Files, query: String::new(), sel: 0 }),
            KeyCode::Char('t') if ctrl => self.takeover(id),
            KeyCode::Char('s') if ctrl && id == 1 => self.vm().picker = Some(Picker { kind: PickerKind::GoTo, query: "◇".into(), sel: 0 }),
            KeyCode::Char('y') if ctrl && id == 1 => self.toast = Some("Implement: leaves plan mode and starts the turn with the plan".into()),
            KeyCode::Char('o') if ctrl && id == 1 => self.toast = Some("gh pr view 57 --web".into()),
            KeyCode::Char('r') if ctrl && id == 3 => {
                if let Some(tm) = self.thread_mut(3) {
                    tm.status = Status::Working;
                }
                self.toast = Some("Resume now: retrying the turn (may hit the limit again)".into());
            }
            KeyCode::Char('a') if ctrl && id == 3 => {
                self.limit_armed = !self.limit_armed;
                self.toast = Some(if self.limit_armed { "Resume at reset: armed for 14:00".into() } else { "Resume at reset: off".into() });
            }
            KeyCode::PageUp => self.vm().scroll = self.v().scroll.saturating_add(8),
            KeyCode::PageDown => self.vm().scroll = self.v().scroll.saturating_sub(8),
            KeyCode::Up if self.v().composer.is_empty() => {
                let n = self.queues.get(&id).map_or(0, |q| q.len());
                if n > 0 {
                    self.vm().qsel = Some(n - 1);
                } else {
                    self.vm().scroll = self.v().scroll.saturating_add(1);
                }
            }
            KeyCode::Down if self.v().composer.is_empty() => self.vm().scroll = self.v().scroll.saturating_sub(1),
            KeyCode::Char(c @ '1'..='3') if question_open && self.v().composer.is_empty() => self.answer(["vendor Zig", "prebuilt", "both"][c as usize - '1' as usize]),
            KeyCode::Char(c @ ('/' | '$')) if self.v().composer.is_empty() && !question_open => {
                self.vm().picker = Some(Picker { kind: PickerKind::Slash { skills_only: c == '$' }, query: c.to_string(), sel: 0 })
            }
            KeyCode::Char(c) if !ctrl => self.vm().composer.push(c),
            KeyCode::Backspace => {
                self.vm().composer.pop();
            }
            KeyCode::Tab if !question_open => {
                let m = std::mem::take(&mut self.vm().composer);
                if !m.is_empty() {
                    self.queues.entry(id).or_default().push(m);
                    self.toast = Some("Queued: sends when the turn ends".into());
                }
            }
            KeyCode::Enter => {
                let m = std::mem::take(&mut self.vm().composer);
                if question_open {
                    if !m.is_empty() {
                        self.answer(&m);
                    }
                    return;
                }
                if m.is_empty() {
                    return;
                }
                if t.status == Status::Working {
                    if alt {
                        self.toast = Some("Interrupted the turn and sent your message".into());
                    } else if t.harness.can_steer() {
                        self.toast = Some("Steered into the running turn".into());
                    } else {
                        self.queues.entry(id).or_default().push(m);
                        self.toast = Some(format!("{} can't steer: queued. Alt-Enter interrupts and sends", t.harness.tag().0));
                    }
                } else {
                    if let Some(tm) = self.thread_mut(id) {
                        tm.status = Status::Working;
                        if tm.section == Section::Settled {
                            tm.section = Section::Active;
                        }
                    }
                    self.toast = Some("Sent; turn started (a settled Thread becomes active again)".into());
                }
            }
            KeyCode::Esc => self.back(),
            _ => {}
        }
    }

    fn answer(&mut self, a: &str) {
        self.answered.insert(2);
        self.inbox.retain(|n| n.id != 2);
        if let Some(tm) = self.thread_mut(2) {
            tm.status = Status::Working;
        }
        self.toast = Some(format!("Answered “{a}”; steering is enabled again"));
    }

    fn takeover(&mut self, id: usize) {
        let h = self.thread(id).harness.tag().0;
        let o = Obj::External(format!("{h} --resume <session> (Takeover)"), "takeover".into());
        if self.mux == Mux::None {
            self.toast = Some("Takeover: hame hands the terminal to the native TUI; Ctrl-] or exit returns".into());
        }
        self.open(o, false);
    }

    fn subagent_key(&mut self, _tid: usize, sid: usize, k: KeyEvent, ctrl: bool) {
        let s = subagents().into_iter().find(|s| s.sid == sid).unwrap();
        match k.code {
            KeyCode::Char('x') if ctrl && s.can_stop && s.live => self.toast = Some("Stopped the subagent".into()),
            KeyCode::Char('g') if ctrl && s.can_background && s.live => self.toast = Some("Sent to background (Claude)".into()),
            KeyCode::Char(c) if !ctrl => self.vm().composer.push(c),
            KeyCode::Backspace => {
                self.vm().composer.pop();
            }
            KeyCode::Enter => {
                self.vm().composer.clear();
                self.toast = Some(if s.can_steer && s.live { "Steered the subagent directly (pi-subagents)".into() } else { "Sent via parent: the parent Thread relays it".into() });
            }
            KeyCode::Esc => self.back(),
            _ => {}
        }
    }

    fn picker_key(&mut self, k: KeyEvent) {
        let p = self.v().picker.clone().unwrap();
        let items = self.picker_items(&p);
        let v = self.vm();
        let pk = v.picker.as_mut().unwrap();
        match k.code {
            KeyCode::Esc => v.picker = None,
            KeyCode::Up => pk.sel = pk.sel.saturating_sub(1),
            KeyCode::Down => pk.sel = (pk.sel + 1).min(items.len().saturating_sub(1)),
            KeyCode::Backspace => {
                pk.query.pop();
                pk.sel = 0;
                if pk.query.is_empty() && matches!(pk.kind, PickerKind::Slash { .. }) {
                    v.picker = None;
                }
            }
            KeyCode::Char(c) => {
                pk.query.push(c);
                pk.sel = 0;
            }
            KeyCode::Enter => {
                let Some((_, _, act)) = items.get(pk.sel).cloned() else { return };
                v.picker = None;
                self.pact(act);
            }
            _ => {}
        }
    }

    fn pact(&mut self, a: PAct) {
        let tid = if let Obj::Thread(id) = self.v().obj { Some(id) } else { None };
        match a {
            PAct::Open(o) => self.open(o, false),
            PAct::NewEnv(e) => self.vm().picker = Some(Picker { kind: PickerKind::NewProject(e), query: String::new(), sel: 0 }),
            PAct::NewProject(e, p) => self.vm().picker = Some(Picker { kind: PickerKind::NewProfile(e, p), query: String::new(), sel: 0 }),
            PAct::NewProfile(env, proj, prof) => {
                let id = self.next_id;
                self.next_id += 1;
                let harness = if prof.starts_with("pi") { Harness::Pi } else if prof.starts_with("agy") { Harness::Agy } else { Harness::Claude };
                self.threads.insert(0, ThreadMeta { id, title: Box::leak(format!("New thread on {env}/{proj}").into_boxed_str()), harness, profile: prof, status: Status::Idle, section: Section::Active, env, branch: "wt/new (setting up…)", age: "now", workflow: false, origin: None });
                self.open(Obj::Thread(id), false);
                if self.toast.is_none() {
                    self.toast = Some(format!("Created on {env}; worktree setup runs as an Open item Terminal"));
                }
            }
            PAct::Toast(s) => self.toast = Some(s),
            PAct::Slash(c) => {
                if c.starts_with('$') {
                    self.vm().composer = format!("{c} ");
                    return;
                }
                let Some(id) = tid else { return };
                let set = |app: &mut App, s: Section| {
                    if let Some(t) = app.thread_mut(id) {
                        t.section = s;
                    }
                };
                match c {
                    "/pin" => {
                        set(self, Section::Pinned);
                        self.toast = Some("Pinned: stays on top and never settles on its own".into());
                    }
                    "/settle" => {
                        set(self, Section::Settled);
                        self.toast = Some("Settled: leaves the active list; ends tied Terminals".into());
                    }
                    "/archive" => {
                        set(self, Section::Archived);
                        self.toast = Some("Archived: hidden everywhere, refuses messages until unarchived".into());
                    }
                    "/fork" => self.toast = Some("Fork: new Thread with lineage “forked from … at turn N”".into()),
                    "/rewind" => self.toast = Some("Rewind: pick a turn; later items are marked rewound, files restored from checkpoints".into()),
                    "/fresh" => self.toast = Some("Fresh session: a divider in the log; the harness starts with empty context".into()),
                    "/takeover" => self.takeover(id),
                    "/diff" => self.open(Obj::Diff(id), false),
                    "/profile" => self.vm().picker = Some(Picker { kind: PickerKind::NewProfile("devbox", "hame"), query: String::new(), sel: 0 }),
                    "/cost" => self.takeover(id),
                    other => self.toast = Some(format!("{other} passed through to the harness")),
                }
            }
        }
    }
}

/// `hame-views --snap "keys"`: replay space-separated keys on a 150x42 TestBackend and print each frame.
fn snap(script: &str) {
    use crossterm::event::{KeyEventKind, KeyEventState};
    let mut app = App::new();
    let mut term = ratatui::Terminal::new(ratatui::backend::TestBackend::new(150, 42)).unwrap();
    let dump = |term: &mut ratatui::Terminal<ratatui::backend::TestBackend>, app: &App, label: &str| {
        term.draw(|f| ui::draw(f, app)).unwrap();
        println!("===== {label}");
        let b = term.backend().buffer().clone();
        for y in 0..b.area.height {
            let line: String = (0..b.area.width).map(|x| b[(x, y)].symbol().to_string()).collect();
            println!("{}", line.trim_end());
        }
    };
    dump(&mut term, &app, "start");
    for tok in script.split_whitespace() {
        if let Some(label) = tok.strip_prefix('#') {
            dump(&mut term, &app, label);
            continue;
        }
        let (mods, key) = match tok.split_once('-') {
            Some(("C", k)) => (KeyModifiers::CONTROL, k),
            Some(("A", k)) => (KeyModifiers::ALT, k),
            Some(("S", k)) => (KeyModifiers::SHIFT, k),
            _ => (KeyModifiers::NONE, tok),
        };
        let code = match key {
            "Up" => KeyCode::Up,
            "Down" => KeyCode::Down,
            "Left" => KeyCode::Left,
            "Right" => KeyCode::Right,
            "Enter" => KeyCode::Enter,
            "Esc" => KeyCode::Esc,
            "Tab" => KeyCode::Tab,
            "BS" => KeyCode::Backspace,
            "SP" => KeyCode::Char(' '),
            k if k.starts_with('F') && k.len() > 1 => KeyCode::F(k[1..].parse().unwrap()),
            k => KeyCode::Char(k.chars().next().unwrap()),
        };
        app.key(KeyEvent { code, modifiers: mods, kind: KeyEventKind::Press, state: KeyEventState::NONE });
    }
    dump(&mut term, &app, "end");
}

fn main() -> std::io::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(String::as_str) == Some("--snap") {
        snap(args.get(2).map(String::as_str).unwrap_or(""));
        return Ok(());
    }
    let mut app = App::new();
    ratatui::run(|terminal| {
        while !app.quit {
            terminal.draw(|f| ui::draw(f, &app))?;
            if let Some(k) = event::read()?.as_key_press_event() {
                app.key(k);
            }
        }
        Ok(())
    })
}
