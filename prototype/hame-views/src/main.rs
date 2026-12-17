//! PROTOTYPE — throwaway. Answers "how should hame look and move?" (soodoh/hame#37).
//!
//! Round 2: variant A (one object per View) vs variant T (a TUI take on T3's layout), with a
//! remappable keymap (vim default, emacs preset), a `?` overlay, and narrow/phone layouts.
//! Nothing talks to a stead; every action is a stub that shows a toast.

mod data;
mod keymap;
mod ui;

use crossterm::event::{self, KeyCode, KeyEvent, KeyModifiers};
use data::*;
use keymap::{Ctx, Keymap, Lookup, Preset, Seq};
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

pub const VARIANTS: [&str; 2] = ["A one object per View", "T T3-style"];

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
    pub insert: bool,
    pub help: bool,
    pub help_scroll: u16,
    // variant T
    pub side_focus: bool,
    pub side_sel: usize,
}

impl View {
    pub fn new(obj: Obj) -> Self {
        View { obj, back: vec![], sel: 0, scroll: 0, composer: String::new(), tab: 0, picker: None, qsel: None, insert: false, help: false, help_scroll: 0, side_focus: false, side_sel: 0 }
    }
}

#[derive(Clone)]
pub enum Target {
    Obj(Obj),
    Toast(String),
    Picker(PickerKind),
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
    pub keys: Keymap,
    pub keys_file: Option<(String, String)>,
    pub pending: Seq,
    pub phone: bool,
    /// Set by the renderer: the focused View was laid out narrow last frame.
    pub narrow_hint: bool,
    // variant T chrome
    pub t_sidebar: bool,
    pub t_diff: bool,
    pub t_drawer: bool,
    pub t_plan_mode: bool,
    pub t_details: bool,
}

impl App {
    fn new(preset: Option<Preset>, keys_file: Option<(String, String)>) -> Self {
        let mut queues = HashMap::new();
        queues.insert(1, vec!["after clippy, run the full nextest suite".to_string(), "then update the PR description".to_string()]);
        let preset = preset.or_else(|| keys_file.as_ref().and_then(|(_, t)| Keymap::preset_from(t))).unwrap_or(Preset::Vim);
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
            toast: Some("Press ? for keys. F2 layout · F3 multiplexer · F5 vim/emacs · F6 phone width".into()),
            quit: false,
            next_id: 100,
            keys: Keymap::new(preset, keys_file.clone()),
            keys_file,
            pending: vec![],
            phone: false,
            narrow_hint: false,
            t_sidebar: true,
            t_diff: false,
            t_drawer: false,
            t_plan_mode: false,
            t_details: false,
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
    pub fn is_t(&self) -> bool {
        self.variant == 1
    }

    pub fn obj_title(&self, o: &Obj) -> String {
        match o {
            Obj::Home => if self.is_t() { "New thread".into() } else { "hame · home".into() },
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

    /// Open an object. A: a new pane through the adapter when multiplexed, else retarget.
    /// T: the sidebar is the navigator, so Threads, Needs you and Settings always retarget the
    /// main column; the diff is a side panel; only Terminals and external programs get panes.
    pub fn open(&mut self, obj: Obj, force_in_place: bool) {
        if self.is_t() {
            match &obj {
                Obj::Diff(_) => {
                    self.t_diff = true;
                    return;
                }
                Obj::Terminal(_) if self.mux == Mux::None => {
                    self.t_drawer = true;
                    self.toast = Some("Terminal opened in the bottom drawer".into());
                    return;
                }
                Obj::Terminal(_) | Obj::External(..) => {}
                _ => {
                    self.retarget(obj);
                    self.vm().side_focus = false;
                    return;
                }
            }
        }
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
        v.insert = false;
        v.composer.clear();
    }

    fn back(&mut self) {
        if self.is_t() && self.v().back.is_empty() && !matches!(self.v().obj, Obj::Home) {
            self.vm().obj = Obj::Home;
            return;
        }
        let v = self.vm();
        if let Some(o) = v.back.pop() {
            v.obj = o;
            v.sel = 0;
            v.scroll = 0;
            v.qsel = None;
            v.insert = false;
        }
    }

    // ---------- list models ----------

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
                e.push(Entry { section: "Active", kind: "hidden", glyph: ("⋯".into(), Color::DarkGray), title: format!("{} workflow threads hidden", HIDDEN_WORKFLOW_THREADS + 2), meta: self.keys.keys_for(Ctx::Home, "toggle_workflow"), target: Target::None });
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

    /// Variant T's sidebar, in T3's order: actions, then Pinned / Active / Working / Settled
    /// (Threads not grouped by Project), then the bottom links.
    pub fn sidebar_entries(&self) -> Vec<Entry> {
        use ratatui::style::Color;
        let mut e = vec![
            Entry { section: "top", kind: "nav", glyph: ("⌕".into(), Color::Gray), title: "Search threads".into(), meta: self.keys.keys_for(Ctx::Global, "goto"), target: Target::Picker(PickerKind::GoTo) },
            Entry { section: "top", kind: "nav", glyph: ("+".into(), Color::Cyan), title: "New thread".into(), meta: self.keys.keys_for(Ctx::Global, "new_thread"), target: Target::Picker(PickerKind::NewEnv) },
            Entry { section: "top", kind: "needs", glyph: ("◆".into(), Color::Magenta), title: format!("Needs you  {}", self.inbox.len()), meta: self.keys.keys_for(Ctx::Global, "needs_you"), target: Target::Obj(Obj::Inbox) },
        ];
        let visible = |t: &&ThreadMeta| !t.workflow || self.show_workflow;
        let shelves: [(&'static str, Box<dyn Fn(&ThreadMeta) -> bool>); 4] = [
            ("Pinned", Box::new(|t| t.section == Section::Pinned)),
            ("Active", Box::new(|t| t.section == Section::Active && t.status != Status::Working)),
            ("Working", Box::new(|t| t.section == Section::Active && t.status == Status::Working)),
            ("Settled", Box::new(|t| t.section == Section::Settled)),
        ];
        for (name, f) in shelves.iter() {
            for t in self.threads.iter().filter(visible).filter(|t| f(t)) {
                let (g, c) = t.status.glyph();
                e.push(Entry { section: name, kind: "thread", glyph: (g.into(), c), title: t.title.into(), meta: t.age.into(), target: Target::Obj(Obj::Thread(t.id)) });
            }
        }
        if !self.show_workflow {
            e.push(Entry { section: "Settled", kind: "more", glyph: ("⋯".into(), Color::DarkGray), title: format!("{} workflow threads hidden", HIDDEN_WORKFLOW_THREADS + 2), meta: String::new(), target: Target::Toast("z w (vim) shows workflow-tagged Threads on home".into()) });
        }
        for (g, t, target) in [("⚙", "Settings", Target::Obj(Obj::Settings)), ("⇅", "Pull requests", Target::Toast("Pull requests page not prototyped".into())), ("◎", "Issues", Target::Toast("Issues page not prototyped".into())), ("▤", "Usage", Target::Toast("Usage page not prototyped".into()))] {
            e.push(Entry { section: "bottom", kind: "nav", glyph: (g.into(), Color::Gray), title: t.into(), meta: String::new(), target });
        }
        e
    }

    pub fn list_len(&self, v: &View) -> usize {
        if v.side_focus {
            return self.sidebar_entries().len();
        }
        match v.obj {
            Obj::Home if !self.is_t() => self.home_entries().len(),
            Obj::Home => 0,
            Obj::Inbox => self.inbox.len(),
            Obj::Settings => match v.tab {
                0 | 1 => env_settings().len(),
                2 => profiles().len(),
                _ => device_prefs().len(),
            },
            Obj::Diff(_) => 4,
            _ => 0,
        }
        .max(1)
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
                    for (c, d) in [("/pin", "hame · Pin"), ("/settle", "hame · Settle"), ("/archive", "hame · Archive"), ("/fork", "hame · Fork into a new Thread"), ("/rewind", "hame · Rewind files + log to a turn"), ("/fresh", "hame · Fresh session (replaces /clear)"), ("/takeover", "hame · open the native TUI"), ("/diff", "hame · diff"), ("/profile", "hame · switch Harness profile (Handoff if needed)"), ("/compact", "claude · passed through"), ("/model", "claude · mapped to profile model"), ("/cost", "claude · Takeover only"), ("/review", "claude · custom command, passed through")] {
                        v.push((c.into(), d.into(), PAct::Slash(c)));
                    }
                }
                for (s, d) in [("$grilling", "skill · user"), ("$tdd", "skill · user"), ("$diagnosing-bugs", "skill · user"), ("$research", "skill · project")] {
                    v.push((s.into(), d.into(), PAct::Slash(s)));
                }
                v
            }
        };
        let q = p.query.trim_start_matches(['/', '$', ':']).to_lowercase();
        if !q.is_empty() {
            items.retain(|(a, b, _)| a.to_lowercase().contains(&q) || b.to_lowercase().contains(&q));
        }
        items
    }

    // ---------- key dispatch ----------

    /// The context chain the focused View is in right now, most specific first.
    pub fn chain(&self) -> Vec<Ctx> {
        let v = self.v();
        let emacs = self.keys.preset == Preset::Emacs;
        if v.picker.is_some() {
            return vec![Ctx::Picker, Ctx::Global];
        }
        if v.side_focus {
            return vec![Ctx::List, Ctx::Global];
        }
        match &v.obj {
            Obj::Home if self.is_t() => vec![Ctx::Compose, Ctx::Global],
            Obj::Home => vec![Ctx::Home, Ctx::List, Ctx::Global],
            Obj::Inbox => vec![Ctx::Inbox, Ctx::List, Ctx::Global],
            Obj::Settings => vec![Ctx::Settings, Ctx::List, Ctx::Global],
            Obj::Diff(_) => vec![Ctx::Diff, Ctx::List, Ctx::Global],
            Obj::Thread(_) if v.qsel.is_some() => vec![Ctx::Queue, Ctx::Global],
            Obj::Thread(_) if emacs || v.insert => vec![Ctx::Compose, Ctx::Global],
            Obj::Thread(_) => vec![Ctx::Thread, Ctx::Global],
            Obj::Subagent(..) if emacs || v.insert => vec![Ctx::Compose, Ctx::Subagent, Ctx::Global],
            Obj::Subagent(..) => vec![Ctx::Subagent, Ctx::Global],
            Obj::Terminal(_) => vec![Ctx::Terminal, Ctx::Global],
            Obj::External(..) => vec![Ctx::Global],
        }
    }

    pub fn mode_label(&self) -> Option<&'static str> {
        if self.keys.preset != Preset::Vim {
            return None;
        }
        match self.chain()[0] {
            Ctx::Compose => Some("INSERT"),
            Ctx::Thread | Ctx::Subagent => Some("NORMAL"),
            _ => None,
        }
    }

    fn key(&mut self, raw: KeyEvent) {
        let k = keymap::norm(raw);
        // prototype-only switches
        match k.code {
            KeyCode::F(2) => {
                self.variant = (self.variant + 1) % VARIANTS.len();
                for p in &mut self.panes {
                    p.side_focus = false;
                }
                self.toast = Some(format!("Layout {}", VARIANTS[self.variant]));
                return;
            }
            KeyCode::F(3) => return self.cycle_mux(),
            KeyCode::F(5) => {
                let p = if self.keys.preset == Preset::Vim { Preset::Emacs } else { Preset::Vim };
                self.keys = Keymap::new(p, self.keys_file.clone());
                self.toast = Some(format!("Keymap preset: {p:?}. Press ? to see it"));
                return;
            }
            KeyCode::F(6) => {
                self.phone = !self.phone;
                return;
            }
            _ => {}
        }
        self.toast = None;
        if self.v().help {
            let v = self.vm();
            match k.code {
                KeyCode::Char('j') | KeyCode::Down => v.help_scroll += 1,
                KeyCode::Char('k') | KeyCode::Up => v.help_scroll = v.help_scroll.saturating_sub(1),
                _ => {
                    v.help = false;
                    v.help_scroll = 0;
                }
            }
            return;
        }
        if let Obj::External(_, kind) = self.v().obj.clone() {
            if k.code == KeyCode::Esc || k.code == KeyCode::Char('q') || (k.modifiers == KeyModifiers::CONTROL && k.code == KeyCode::Char(']')) {
                if kind == "takeover" {
                    self.toast = Some("Takeover ended · caught up 2 log items written in the native TUI".into());
                }
                self.back();
            }
            return;
        }
        let chain = self.chain();
        let mut seq = std::mem::take(&mut self.pending);
        seq.push(k);
        match self.keys.lookup(&chain, &seq) {
            Lookup::Action(ctx, id) => self.act(ctx, id, k),
            Lookup::Prefix => self.pending = seq,
            Lookup::None if seq.len() > 1 => {}
            Lookup::None => {
                if chain[0].is_text() {
                    self.typed(k);
                }
            }
        }
    }

    fn cycle_mux(&mut self) {
        self.mux = match self.mux {
            Mux::None => Mux::Herdr,
            Mux::Herdr => Mux::Tmux,
            Mux::Tmux => Mux::None,
        };
        if self.mux == Mux::None {
            let keep = self.panes.swap_remove(self.focus);
            self.panes = vec![keep];
            self.focus = 0;
        }
        self.toast = Some(match self.mux {
            Mux::None => "No multiplexer: hame retargets this View in place".into(),
            Mux::Herdr => "Inside herdr: opening an object asks the adapter for a pane".into(),
            Mux::Tmux => "Inside tmux: opening an object splits a pane".into(),
        });
    }

    /// Unbound plain keys in a text context.
    fn typed(&mut self, k: KeyEvent) {
        let plain = !k.modifiers.intersects(KeyModifiers::CONTROL | KeyModifiers::ALT);
        let qopen = matches!(self.v().obj, Obj::Thread(2)) && !self.answered.contains(&2);
        if let Some(p) = self.vm().picker.as_mut() {
            match k.code {
                KeyCode::Char(c) if plain => {
                    p.query.push(c);
                    p.sel = 0;
                }
                KeyCode::Backspace => {
                    p.query.pop();
                    p.sel = 0;
                    if p.query.is_empty() && matches!(p.kind, PickerKind::Slash { .. }) {
                        self.vm().picker = None;
                    }
                }
                _ => {}
            }
            return;
        }
        let empty = self.v().composer.is_empty();
        match k.code {
            KeyCode::Char(c @ ('/' | '$')) if empty && !qopen && matches!(self.v().obj, Obj::Thread(_) | Obj::Home) => self.vm().picker = Some(Picker { kind: PickerKind::Slash { skills_only: c == '$' }, query: c.to_string(), sel: 0 }),
            KeyCode::Char(c @ '1'..='3') if empty && qopen => self.answer(["vendor Zig", "prebuilt", "both"][c as usize - '1' as usize]),
            KeyCode::Char(c) if plain => self.vm().composer.push(c),
            KeyCode::Backspace => {
                self.vm().composer.pop();
            }
            _ => {}
        }
    }

    fn act(&mut self, ctx: Ctx, id: &'static str, k: KeyEvent) {
        let digit = if let KeyCode::Char(c @ '1'..='9') = k.code { c as usize - '1' as usize } else { 0 };
        match (ctx, id) {
            (Ctx::Global, "help") => self.vm().help = true,
            (Ctx::Global, "goto") => self.vm().picker = Some(Picker { kind: PickerKind::GoTo, query: String::new(), sel: 0 }),
            (Ctx::Global, "new_thread") => self.new_thread(),
            (Ctx::Global, "needs_you") => self.open(Obj::Inbox, false),
            (Ctx::Global, "settings") => self.open(Obj::Settings, false),
            (Ctx::Global, "home") => self.open(Obj::Home, true),
            (Ctx::Global, "next_pane") => {
                if self.is_t() && self.panes.len() == 1 {
                    let v = self.vm();
                    v.side_focus = !v.side_focus;
                    if v.side_focus {
                        self.t_sidebar = true;
                    }
                } else {
                    self.focus = (self.focus + 1) % self.panes.len();
                }
            }
            (Ctx::Global, "close_view") => {
                if self.panes.len() > 1 {
                    let o = self.panes.remove(self.focus);
                    self.focus = self.focus.min(self.panes.len() - 1);
                    self.toast = Some(format!("Closed the View of “{}”; the object keeps running", self.obj_title(&o.obj)));
                }
            }
            (Ctx::Global, "quit") => self.quit = true,
            (Ctx::Global, "toggle_sidebar") => {
                // Wide: show/hide the column. Narrow: the sidebar is a sheet, so this opens it focused.
                if self.v().side_focus {
                    self.vm().side_focus = false;
                } else if self.narrow_hint {
                    self.t_sidebar = true;
                    self.vm().side_focus = true;
                } else {
                    self.t_sidebar = !self.t_sidebar;
                }
            }
            (Ctx::Global, "toggle_terminal") => self.t_drawer = !self.t_drawer,
            (Ctx::Global, "toggle_details") => self.t_details = !self.t_details,
            (Ctx::Global, "prev_thread") | (Ctx::Global, "next_thread") => {
                let order: Vec<usize> = self.sidebar_entries().iter().filter_map(|e| if let Target::Obj(Obj::Thread(i)) = e.target { Some(i) } else { None }).collect();
                let cur = self.tid().and_then(|i| order.iter().position(|x| *x == i));
                let n = order.len();
                let next = match (cur, id) {
                    (Some(c), "next_thread") => (c + 1) % n,
                    (Some(c), _) => (c + n - 1) % n,
                    (None, _) => 0,
                };
                self.open(Obj::Thread(order[next]), true);
            }
            (Ctx::List, "search") => self.vm().picker = Some(Picker { kind: PickerKind::GoTo, query: String::new(), sel: 0 }),
            (Ctx::Thread | Ctx::Compose, a @ ("allow" | "allow_thread" | "deny")) => {
                if self.tid() == Some(1) && self.inbox.iter().any(|n| n.id == 1) {
                    self.inbox.retain(|n| n.id != 1);
                    self.toast = Some(format!("git push {} · withdrawn from Needs you on every device", match a { "allow" => "allowed once", "allow_thread" => "allowed for this Thread", _ => "denied" }));
                } else {
                    self.toast = Some("No approval pending in this Thread".into());
                }
            }

            (Ctx::List, _) => self.list_act(id),

            (Ctx::Home, "open_here") => {
                let e = self.home_entries().get(self.v().sel).cloned();
                if let Some(Entry { target: Target::Obj(o), .. }) = e {
                    self.open(o, true)
                }
            }
            (Ctx::Home, "files") | (Ctx::Thread, "files") | (Ctx::Compose, "files") => self.vm().picker = Some(Picker { kind: PickerKind::Files, query: String::new(), sel: 0 }),
            (Ctx::Home, "toggle_workflow") => {
                self.show_workflow = !self.show_workflow;
                self.toast = Some(if self.show_workflow { "Showing workflow-tagged Threads".into() } else { "Hiding workflow-tagged Threads".into() });
            }
            (Ctx::Home, "retry") | (Ctx::Terminal, "retry") => self.toast = Some("Retrying the setup command in the same Terminal…".into()),
            (Ctx::Home, "continue") | (Ctx::Terminal, "continue") => self.toast = Some("Continuing without setup; the Thread starts in the worktree as is".into()),
            (Ctx::Terminal, "back") => self.back(),

            (Ctx::Thread, "insert") | (Ctx::Subagent, "insert") => self.vm().insert = true,
            (Ctx::Compose, "normal") => {
                if self.v().obj == Obj::Home {
                    self.back()
                } else {
                    self.vm().insert = false
                }
            }
            (Ctx::Thread, "back") | (Ctx::Compose, "back") | (Ctx::Subagent, "back") => self.back(),
            (Ctx::Thread | Ctx::Compose, "scroll_down") => self.scroll(-1),
            (Ctx::Thread | Ctx::Compose, "scroll_up") => self.scroll(1),
            (Ctx::Thread, "half_down") => self.scroll(-10),
            (Ctx::Thread, "half_up") => self.scroll(10),
            (Ctx::Thread, "top") => self.vm().scroll = 999,
            (Ctx::Thread, "bottom") => self.vm().scroll = 0,
            (Ctx::Thread, "answer") => {
                if matches!(self.v().obj, Obj::Thread(2)) && !self.answered.contains(&2) {
                    self.answer(["vendor Zig", "prebuilt", "both"][digit.min(2)])
                }
            }
            (Ctx::Thread, "menu") => self.vm().picker = Some(Picker { kind: PickerKind::Slash { skills_only: false }, query: "/".into(), sel: 0 }),
            (Ctx::Thread, "skills") => self.vm().picker = Some(Picker { kind: PickerKind::Slash { skills_only: true }, query: "$".into(), sel: 0 }),
            (Ctx::Thread, "queue") | (Ctx::Compose, "edit_queue") => {
                let id = self.tid();
                let n = id.and_then(|i| self.queues.get(&i)).map_or(0, |q| q.len());
                if n > 0 && self.v().composer.is_empty() {
                    self.vm().qsel = Some(n - 1);
                } else if ctx == Ctx::Compose {
                    self.scroll(1);
                }
            }
            (Ctx::Thread | Ctx::Compose, cmd @ ("diff" | "takeover" | "subagents" | "activity" | "implement" | "open_pr" | "resume_now" | "resume_reset")) => self.thread_cmd(cmd),

            (Ctx::Compose, "send") => self.send(false),
            (Ctx::Compose, "interrupt") => self.send(true),
            (Ctx::Compose, "queue_msg") => {
                let qopen = matches!(self.v().obj, Obj::Thread(2)) && !self.answered.contains(&2);
                if let (Some(id), false) = (self.tid(), qopen) {
                    let m = std::mem::take(&mut self.vm().composer);
                    if !m.is_empty() {
                        self.queues.entry(id).or_default().push(m);
                        self.toast = Some("Queued: sends when the turn ends".into());
                    }
                } else if self.is_t() && self.v().obj == Obj::Home {
                    self.t_plan_mode = !self.t_plan_mode;
                }
            }

            (Ctx::Queue, _) => self.queue_act(id),

            (Ctx::Picker, _) => self.picker_act(id),

            (Ctx::Inbox, _) => self.inbox_act(id, digit),

            (Ctx::Settings, _) => self.settings_act(id),

            (Ctx::Diff, "range") => self.vm().tab = digit.min(3),
            (Ctx::Diff, "next_range") => self.vm().tab = (self.v().tab + 1) % 4,
            (Ctx::Diff, "prev_range") => self.vm().tab = (self.v().tab + 3) % 4,
            (Ctx::Diff, "editor") => self.open(Obj::External("nvim +88 crates/stead/src/worktree.rs".into(), "editor".into()), false),
            (Ctx::Diff, "pager") => self.open(Obj::External(format!("git diff {} | delta", ["@{turn}", "@{thread}", "HEAD", "main...HEAD"][self.v().tab]), "pager".into()), false),

            (Ctx::Subagent, "stop") => self.toast = Some("Stopped the subagent".into()),
            (Ctx::Subagent, "background") => self.toast = Some("Sent to background (Claude)".into()),
            _ => self.toast = Some(format!("{}.{id} isn't wired in the prototype", ctx.name())),
        }
    }

    fn tid(&self) -> Option<usize> {
        if let Obj::Thread(id) = self.v().obj { Some(id) } else { None }
    }

    fn scroll(&mut self, d: i32) {
        let v = self.vm();
        v.scroll = (v.scroll as i32 + d).clamp(0, 999) as u16;
    }

    fn list_act(&mut self, id: &str) {
        let n = self.list_len(self.v());
        let side = self.v().side_focus;
        let cur = if side { self.v().side_sel } else { self.v().sel };
        let new = match id {
            "down" => (cur + 1).min(n - 1),
            "up" => cur.saturating_sub(1),
            "top" => 0,
            "bottom" => n - 1,
            "half_down" => (cur + 10).min(n - 1),
            "half_up" => cur.saturating_sub(10),
            "back" => {
                if side {
                    self.vm().side_focus = false;
                } else {
                    self.back();
                }
                return;
            }
            "open" => return self.list_open(side, cur),
            _ => cur,
        };
        if side {
            self.vm().side_sel = new;
        } else {
            self.vm().sel = new;
        }
    }

    fn list_open(&mut self, side: bool, cur: usize) {
        let target = if side {
            self.sidebar_entries().get(cur).map(|e| e.target.clone())
        } else {
            match self.v().obj {
                Obj::Home => self.home_entries().get(cur).map(|e| e.target.clone()),
                Obj::Inbox => self.inbox.get(cur).map(|n| match n.thread {
                    Some(t) => Target::Obj(Obj::Thread(t)),
                    None => Target::Toast("Run view not prototyped".into()),
                }),
                Obj::Settings => return self.settings_act("edit"),
                Obj::Diff(_) => return self.act(Ctx::Diff, "editor", KeyEvent::from(KeyCode::Enter)),
                _ => None,
            }
        };
        match target {
            Some(Target::Obj(o)) => self.open(o, false),
            Some(Target::Toast(s)) => self.toast = Some(s),
            Some(Target::Picker(PickerKind::NewEnv)) => self.new_thread(),
            Some(Target::Picker(k)) => self.vm().picker = Some(Picker { kind: k, query: String::new(), sel: 0 }),
            _ => {}
        }
    }

    fn new_thread(&mut self) {
        if self.is_t() {
            // T3 style: a blank composer, environment and project chosen from its toolbar.
            self.open(Obj::Home, true);
            self.vm().insert = true;
            return;
        }
        self.vm().picker = Some(Picker { kind: PickerKind::NewEnv, query: String::new(), sel: 0 });
    }

    fn queue_act(&mut self, id: &str) {
        let Some(tid) = self.tid() else { return };
        let q = self.v().qsel.unwrap_or(0);
        let queue = self.queues.entry(tid).or_default();
        match id {
            "up" => self.vm().qsel = Some(q.saturating_sub(1)),
            "down" => self.vm().qsel = if q + 1 < queue.len() { Some(q + 1) } else { None },
            "move_up" if q > 0 => {
                queue.swap(q, q - 1);
                self.vm().qsel = Some(q - 1);
            }
            "move_down" if q + 1 < queue.len() => {
                queue.swap(q, q + 1);
                self.vm().qsel = Some(q + 1);
            }
            "edit" => {
                let m = queue.remove(q);
                let v = self.vm();
                v.composer = m;
                v.qsel = None;
                v.insert = true;
                self.toast = Some("Editing the queued message; Tab queues it again".into());
            }
            "cancel" => {
                queue.remove(q);
                let n = queue.len();
                self.vm().qsel = if n == 0 { None } else { Some(q.min(n - 1)) };
                self.toast = Some("Cancelled the queued message".into());
            }
            "leave" => self.vm().qsel = None,
            _ => {}
        }
    }

    fn picker_act(&mut self, id: &str) {
        let p = self.v().picker.clone().unwrap();
        let n = self.picker_items(&p).len();
        let v = self.vm();
        let pk = v.picker.as_mut().unwrap();
        match id {
            "down" => pk.sel = (pk.sel + 1).min(n.saturating_sub(1)),
            "up" => pk.sel = pk.sel.saturating_sub(1),
            "cancel" => v.picker = None,
            "accept" => {
                let Some((_, _, act)) = self.picker_items(&p).get(p.sel).cloned() else { return };
                self.vm().picker = None;
                self.pact(act);
            }
            _ => {}
        }
    }

    fn inbox_act(&mut self, id: &str, digit: usize) {
        let sel = self.v().sel.min(self.inbox.len().saturating_sub(1));
        let Some(item) = self.inbox.get(sel).cloned() else { return };
        let how = match (item.kind, id) {
            ("Approval", "allow_once") => "allowed once",
            ("Approval", "allow_thread") => "allowed for this Thread",
            ("Approval", "deny") => "denied",
            ("Question", "answer") => item.options.get(digit).copied().unwrap_or("?"),
            ("Question", "answer_in_thread") => return self.open(Obj::Thread(2), false),
            ("Run ask", "allow_once") => "yes",
            ("Run ask", "deny") => "no",
            _ => return self.toast = Some(format!("{} doesn't take that answer", item.kind)),
        };
        self.inbox.retain(|n| n.id != item.id);
        if let Some(t) = item.thread {
            self.answered.insert(t);
            if let Some(tm) = self.thread_mut(t) {
                tm.status = Status::Working;
            }
        }
        self.toast = Some(format!("{} → {how} (answered from this device; withdrawn everywhere)", item.kind));
    }

    fn settings_act(&mut self, id: &str) {
        let sel = self.v().sel;
        let tab = self.v().tab;
        match id {
            "next_tab" | "prev_tab" => {
                let v = self.vm();
                v.tab = if id == "next_tab" { (tab + 1) % 4 } else { (tab + 3) % 4 };
                v.sel = 0;
            }
            "override" if tab == 1 => {
                let key = env_settings()[sel].0;
                self.overrides.insert(key);
                self.toast = Some(format!("Added a Project override for {key} (CAS write to stead.toml)"));
            }
            "clear" if tab == 1 => {
                let key = env_settings()[sel].0;
                self.overrides.remove(key);
                self.toast = Some(format!("Cleared the Project override; {key} inherits again"));
            }
            "toggle" if tab == 3 => {
                let e = self.device_keep.entry(sel).or_insert(false);
                *e = !*e;
            }
            "edit" => self.toast = Some("Edit inline; saved through stead with compare-and-swap, hot-reloaded all-or-nothing".into()),
            _ => self.toast = Some("Not on this tab".into()),
        }
    }

    fn thread_cmd(&mut self, cmd: &str) {
        let Some(id) = self.tid() else { return };
        match cmd {
            "diff" => {
                if self.is_t() {
                    self.t_diff = !self.t_diff
                } else {
                    self.open(Obj::Diff(id), false)
                }
            }
            "takeover" => self.takeover(id),
            "subagents" => self.vm().picker = Some(Picker { kind: PickerKind::GoTo, query: "◇".into(), sel: 0 }),
            "activity" => {
                self.activity = (self.activity + 1) % 3;
                self.toast = Some(["Activity: show all", "Activity: hide successful tool calls", "Activity: Zen (messages only)"][self.activity as usize].into());
            }
            "implement" => self.toast = Some("Implement: leaves plan mode and starts the turn with the plan".into()),
            "open_pr" => self.toast = Some("gh pr view 57 --web".into()),
            "resume_now" => {
                if let Some(tm) = self.thread_mut(id) {
                    tm.status = Status::Working;
                }
                self.toast = Some("Resume now: retrying the turn (may hit the limit again)".into());
            }
            "resume_reset" => {
                self.limit_armed = !self.limit_armed;
                self.toast = Some(if self.limit_armed { "Resume at reset: armed for 14:00".into() } else { "Resume at reset: off".into() });
            }
            _ => {}
        }
    }

    fn send(&mut self, interrupt: bool) {
        if let Obj::Subagent(_, sid) = self.v().obj {
            let s = subagents().into_iter().find(|s| s.sid == sid).unwrap();
            self.vm().composer.clear();
            self.toast = Some(if s.can_steer && s.live { "Steered the subagent directly (pi-subagents)".into() } else { "Sent via parent: the parent Thread relays it".into() });
            return;
        }
        if self.v().obj == Obj::Home {
            if self.v().composer.is_empty() {
                return;
            }
            let title = Box::leak(std::mem::take(&mut self.vm().composer).into_boxed_str());
            let id = self.next_id;
            self.next_id += 1;
            self.threads.insert(0, ThreadMeta { id, title, harness: Harness::Claude, profile: "claude-opus", status: Status::Working, section: Section::Active, env: "devbox", branch: "wt/new (setting up…)", age: "now", workflow: false, origin: None });
            self.open(Obj::Thread(id), true);
            self.vm().insert = true;
            self.toast = Some("Created on devbox/hame; worktree setup runs in the terminal drawer".into());
            return;
        }
        let Some(id) = self.tid() else { return };
        let t = self.thread(id).clone();
        let m = std::mem::take(&mut self.vm().composer);
        let qopen = id == 2 && !self.answered.contains(&2);
        if qopen {
            if !m.is_empty() {
                self.answer(&m);
            }
            return;
        }
        if m.is_empty() {
            return;
        }
        if t.status == Status::Working {
            if interrupt {
                self.toast = Some("Interrupted the turn and sent your message".into());
            } else if t.harness.can_steer() {
                self.toast = Some("Steered into the running turn".into());
            } else {
                self.queues.entry(id).or_default().push(m);
                self.toast = Some(format!("{} can't steer: queued. {} interrupts and sends", t.harness.tag().0, self.keys.keys_for(Ctx::Compose, "interrupt")));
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
            self.toast = Some("Takeover: hame hands the terminal to the native TUI; exiting it returns here".into());
        }
        self.open(o, false);
    }

    fn pact(&mut self, a: PAct) {
        let tid = self.tid();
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
                self.vm().insert = true;
                if self.toast.is_none() {
                    self.toast = Some(format!("Created on {env}; worktree setup runs as an Open item Terminal"));
                }
            }
            PAct::Slash(c) => {
                if c.starts_with('$') {
                    let v = self.vm();
                    v.composer = format!("{c} ");
                    v.insert = true;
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
                    "/takeover" | "/cost" => self.takeover(id),
                    "/diff" => self.thread_cmd("diff"),
                    "/profile" => self.vm().picker = Some(Picker { kind: PickerKind::NewProfile("devbox", "hame"), query: String::new(), sel: 0 }),
                    other => self.toast = Some(format!("{other} passed through to the harness")),
                }
            }
        }
    }
}

struct Args {
    preset: Option<Preset>,
    keys: Option<(String, String)>,
    snap: Option<String>,
    size: (u16, u16),
}

fn args() -> Args {
    let mut a = Args { preset: None, keys: None, snap: None, size: (150, 42) };
    let argv: Vec<String> = std::env::args().skip(1).collect();
    let mut i = 0;
    while i < argv.len() {
        match argv[i].as_str() {
            "--emacs" => a.preset = Some(Preset::Emacs),
            "--vim" => a.preset = Some(Preset::Vim),
            "--keys" => {
                i += 1;
                let p = argv[i].clone();
                let t = std::fs::read_to_string(&p).unwrap_or_default();
                a.keys = Some((p, t));
            }
            "--size" => {
                i += 1;
                let (w, h) = argv[i].split_once('x').unwrap();
                a.size = (w.parse().unwrap(), h.parse().unwrap());
            }
            "--snap" => {
                i += 1;
                a.snap = Some(argv[i].clone());
            }
            _ => {}
        }
        i += 1;
    }
    if a.keys.is_none() {
        let p = std::env::var("XDG_CONFIG_HOME").map(|x| format!("{x}/hame/keys.toml")).unwrap_or_else(|_| format!("{}/.config/hame/keys.toml", std::env::var("HOME").unwrap_or_default()));
        if let Ok(t) = std::fs::read_to_string(&p) {
            a.keys = Some((p, t));
        }
    }
    a
}

/// `--snap "keys #label …"`: replay keys (keymap syntax, `SP` for space) on a test backend and
/// print each `#label`ed frame.
fn snap(app: &mut App, script: &str, size: (u16, u16)) {
    let mut term = ratatui::Terminal::new(ratatui::backend::TestBackend::new(size.0, size.1)).unwrap();
    let mut dump = |app: &App, label: &str| {
        term.draw(|f| ui::draw(f, app)).unwrap();
        println!("===== {label}");
        let b = term.backend().buffer().clone();
        for y in 0..b.area.height {
            let line: String = (0..b.area.width).map(|x| b[(x, y)].symbol().to_string()).collect();
            println!("{}", line.trim_end());
        }
    };
    for tok in script.split_whitespace() {
        if let Some(label) = tok.strip_prefix('#') {
            dump(app, label);
            continue;
        }
        let tok = if tok == "SP" { "Space" } else { tok };
        app.narrow_hint = ui::focused_width(app, size.0) < ui::NARROW;
        match keymap::parse_key(tok) {
            Some(k) => app.key(k),
            None => eprintln!("bad key {tok}"),
        }
    }
}

fn main() -> std::io::Result<()> {
    let a = args();
    let mut app = App::new(a.preset, a.keys);
    if let Some(s) = a.snap {
        snap(&mut app, &s, a.size);
        return Ok(());
    }
    ratatui::run(|terminal| {
        while !app.quit {
            let w = terminal.size()?.width;
            app.narrow_hint = ui::focused_width(&app, w) < ui::NARROW;
            terminal.draw(|f| ui::draw(f, &app))?;
            if let Some(k) = event::read()?.as_key_press_event() {
                app.key(k);
            }
        }
        Ok(())
    })
}
