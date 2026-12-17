//! PROTOTYPE keymap: one table of actions, two presets (vim default, emacs), user overrides
//! from TOML, and multi-key sequences. The `?` overlay is generated from this table, so it
//! always shows what is actually bound.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use std::collections::HashMap;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Ctx {
    Global,
    List,
    Home,
    Thread,
    Compose,
    Queue,
    Picker,
    Inbox,
    Settings,
    Diff,
    Subagent,
    Terminal,
}

impl Ctx {
    pub fn name(self) -> &'static str {
        match self {
            Ctx::Global => "global",
            Ctx::List => "list",
            Ctx::Home => "home",
            Ctx::Thread => "thread",
            Ctx::Compose => "compose",
            Ctx::Queue => "queue",
            Ctx::Picker => "picker",
            Ctx::Inbox => "needs_you",
            Ctx::Settings => "settings",
            Ctx::Diff => "diff",
            Ctx::Subagent => "subagent",
            Ctx::Terminal => "terminal",
        }
    }
    pub fn all() -> [Ctx; 12] {
        use Ctx::*;
        [Global, List, Home, Thread, Compose, Queue, Picker, Inbox, Settings, Diff, Subagent, Terminal]
    }
    /// In text contexts, plain characters are typed, never bindings.
    pub fn is_text(self) -> bool {
        matches!(self, Ctx::Compose | Ctx::Picker)
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Preset {
    Vim,
    Emacs,
}

pub struct Def {
    pub ctx: Ctx,
    pub id: &'static str,
    pub desc: &'static str,
    pub vim: &'static [&'static str],
    pub emacs: &'static [&'static str],
}

macro_rules! d {
    ($ctx:ident, $id:literal, $desc:literal, [$($v:literal),*], [$($e:literal),*]) => {
        Def { ctx: Ctx::$ctx, id: $id, desc: $desc, vim: &[$($v),*], emacs: &[$($e),*] }
    };
}

pub const DEFS: &[Def] = &[
    // global
    d!(Global, "help", "Show keybindings", ["?", "F1"], ["C-h", "F1"]),
    d!(Global, "goto", "Go to anything", ["C-p", "Space Space"], ["A-x", "C-x b"]),
    d!(Global, "new_thread", "New thread", ["C-n", "Space n"], ["C-c n"]),
    d!(Global, "needs_you", "Needs you", ["Space i"], ["C-c i"]),
    d!(Global, "settings", "Settings", ["Space ,"], ["C-c ,"]),
    d!(Global, "home", "Project home", ["Space h"], ["C-c h"]),
    d!(Global, "next_pane", "Next pane (T: sidebar ⇄ main)", ["C-w w", "C-w l", "C-w h"], ["C-x o"]),
    d!(Global, "prev_thread", "Previous thread", ["[ t"], ["A-["]),
    d!(Global, "next_thread", "Next thread", ["] t"], ["A-]"]),
    d!(Global, "toggle_sidebar", "Sidebar (T layout)", ["C-b", "Space b"], ["C-x C-b"]),
    d!(Global, "toggle_terminal", "Terminal drawer (T layout)", ["Space j"], ["C-c j"]),
    d!(Global, "toggle_details", "Thread details (T layout)", ["Space D"], ["C-c D"]),
    d!(Global, "close_view", "Close this View (object keeps running)", ["C-w q"], ["C-x 0"]),
    d!(Global, "quit", "Quit hame", ["C-q"], ["C-x C-c"]),
    // any list
    d!(List, "down", "Down", ["j", "Down"], ["C-n", "n", "Down"]),
    d!(List, "up", "Up", ["k", "Up"], ["C-p", "p", "Up"]),
    d!(List, "top", "Top", ["g g", "Home"], ["A-<", "Home"]),
    d!(List, "bottom", "Bottom", ["G", "End"], ["A->", "End"]),
    d!(List, "half_down", "Half page down", ["C-d"], ["C-v"]),
    d!(List, "half_up", "Half page up", ["C-u"], ["A-v"]),
    d!(List, "open", "Open (pane if multiplexed)", ["Enter", "l"], ["Enter"]),
    d!(List, "search", "Search / filter", ["/"], ["C-s"]),
    d!(List, "back", "Back", ["Esc", "h", "q"], ["Esc", "C-g", "q"]),
    // home
    d!(Home, "open_here", "Open here, never a new pane", ["O"], ["C-u Enter"]),
    d!(Home, "files", "Files", ["f", "Space f"], ["C-c f"]),
    d!(Home, "toggle_workflow", "Show/hide workflow threads", ["z w"], ["C-c w"]),
    d!(Home, "retry", "Retry failed setup", ["r"], ["r"]),
    d!(Home, "continue", "Continue without setup", ["c"], ["c"]),
    // thread (vim normal mode)
    d!(Thread, "insert", "Write a message", ["i", "a", "Enter"], []),
    d!(Thread, "scroll_down", "Scroll down", ["j", "Down"], []),
    d!(Thread, "scroll_up", "Scroll up", ["k", "Up"], []),
    d!(Thread, "half_down", "Half page down", ["C-d"], []),
    d!(Thread, "half_up", "Half page up", ["C-u"], []),
    d!(Thread, "top", "Oldest", ["g g"], []),
    d!(Thread, "bottom", "Newest", ["G"], []),
    d!(Thread, "back", "Back", ["Esc", "q"], []),
    d!(Thread, "answer", "Answer option 1-3", ["1", "2", "3"], []),
    d!(Thread, "allow", "Approval: allow once", ["y"], []),
    d!(Thread, "allow_thread", "Approval: allow for thread", ["Y"], []),
    d!(Thread, "deny", "Approval: deny", ["n"], []),
    d!(Thread, "menu", "Command menu", [":", "/"], []),
    d!(Thread, "skills", "Skills", ["$"], []),
    d!(Thread, "queue", "Edit queued messages", ["Q"], []),
    d!(Thread, "diff", "Diff", ["Space d", "g d"], []),
    d!(Thread, "files", "Files", ["Space f"], []),
    d!(Thread, "takeover", "Takeover (native TUI)", ["Space t"], []),
    d!(Thread, "subagents", "Subagents", ["Space s"], []),
    d!(Thread, "activity", "Activity: all / hide ok / Zen", ["Space a"], []),
    d!(Thread, "implement", "Implement the plan", ["Space y"], []),
    d!(Thread, "open_pr", "Open PR in browser", ["g p"], []),
    d!(Thread, "resume_now", "Resume now (usage limit)", ["Space r"], []),
    d!(Thread, "resume_reset", "Resume at reset", ["Space R"], []),
    // composer
    d!(Compose, "send", "Send / steer", ["Enter"], ["Enter"]),
    d!(Compose, "queue_msg", "Queue for after this turn", ["Tab"], ["Tab"]),
    d!(Compose, "interrupt", "Interrupt and send", ["A-Enter"], ["A-Enter"]),
    d!(Compose, "edit_queue", "Edit queued (empty composer)", ["Up"], ["Up", "A-p"]),
    d!(Compose, "normal", "Leave the composer", ["Esc", "C-["], []),
    d!(Compose, "back", "Back", [], ["Esc", "C-g"]),
    d!(Compose, "scroll_up", "Scroll log up", ["PageUp"], ["A-v", "PageUp"]),
    d!(Compose, "scroll_down", "Scroll log down", ["PageDown"], ["C-v", "PageDown"]),
    d!(Compose, "allow", "Approval: allow once", [], ["C-c C-c"]),
    d!(Compose, "allow_thread", "Approval: allow for thread", [], ["C-c C-a"]),
    d!(Compose, "deny", "Approval: deny", [], ["C-c C-k"]),
    d!(Compose, "diff", "Diff", [], ["C-c d"]),
    d!(Compose, "files", "Files", [], ["C-c f"]),
    d!(Compose, "takeover", "Takeover (native TUI)", [], ["C-c t"]),
    d!(Compose, "subagents", "Subagents", [], ["C-c s"]),
    d!(Compose, "activity", "Activity: all / hide ok / Zen", [], ["C-c a"]),
    d!(Compose, "implement", "Implement the plan", [], ["C-c y"]),
    d!(Compose, "open_pr", "Open PR in browser", [], ["C-c p"]),
    d!(Compose, "resume_now", "Resume now (usage limit)", [], ["C-c r"]),
    d!(Compose, "resume_reset", "Resume at reset", [], ["C-c R"]),
    // queue
    d!(Queue, "up", "Previous", ["k", "Up"], ["C-p", "Up"]),
    d!(Queue, "down", "Next", ["j", "Down"], ["C-n", "Down"]),
    d!(Queue, "move_up", "Move up", ["K", "S-Up"], ["A-p", "S-Up"]),
    d!(Queue, "move_down", "Move down", ["J", "S-Down"], ["A-n", "S-Down"]),
    d!(Queue, "edit", "Edit", ["e", "Enter"], ["Enter"]),
    d!(Queue, "cancel", "Cancel message", ["d d", "x"], ["C-d"]),
    d!(Queue, "leave", "Leave queue", ["Esc"], ["Esc", "C-g"]),
    // picker
    d!(Picker, "down", "Next", ["Down", "C-n", "C-j"], ["Down", "C-n"]),
    d!(Picker, "up", "Previous", ["Up", "C-p", "C-k"], ["Up", "C-p"]),
    d!(Picker, "accept", "Choose", ["Enter"], ["Enter"]),
    d!(Picker, "cancel", "Cancel", ["Esc"], ["Esc", "C-g"]),
    // needs you
    d!(Inbox, "allow_once", "Approval: allow once", ["y"], ["y"]),
    d!(Inbox, "allow_thread", "Approval: allow for thread", ["a"], ["a"]),
    d!(Inbox, "deny", "Approval / ask: deny", ["n"], ["C-c C-k"]),
    d!(Inbox, "answer", "Question: pick option 1-3", ["1", "2", "3"], ["1", "2", "3"]),
    d!(Inbox, "answer_in_thread", "Answer in the Thread", ["t"], ["t"]),
    // settings
    d!(Settings, "next_tab", "Next tab", ["Tab", "L", "Right"], ["Tab", "Right"]),
    d!(Settings, "prev_tab", "Previous tab", ["S-Tab", "H", "Left"], ["S-Tab", "Left"]),
    d!(Settings, "override", "Add Project override", ["o"], ["o"]),
    d!(Settings, "clear", "Clear Project override", ["x"], ["C-d"]),
    d!(Settings, "toggle", "Toggle / mark keep-drop", ["Space"], ["Space"]),
    d!(Settings, "edit", "Edit value", ["Enter", "c w"], ["Enter"]),
    // diff
    d!(Diff, "range", "Range 1-4", ["1", "2", "3", "4"], ["1", "2", "3", "4"]),
    d!(Diff, "next_range", "Next range", ["Tab", "L"], ["Tab"]),
    d!(Diff, "prev_range", "Previous range", ["S-Tab", "H"], ["S-Tab"]),
    d!(Diff, "editor", "$EDITOR +line", ["e"], ["C-c e"]),
    d!(Diff, "pager", "Open range in $PAGER / delta", ["p"], ["C-c p"]),
    // subagent
    d!(Subagent, "insert", "Write a message", ["i", "a"], ["i"]),
    d!(Subagent, "stop", "Stop", ["Space x"], ["C-c x"]),
    d!(Subagent, "background", "Background (Claude)", ["Space b"], ["C-c b"]),
    d!(Subagent, "back", "Back", ["Esc", "q"], ["Esc", "C-g"]),
    // terminal
    d!(Terminal, "retry", "Retry setup", ["r"], ["r"]),
    d!(Terminal, "continue", "Continue anyway", ["c"], ["c"]),
    d!(Terminal, "back", "Leave the Terminal (keys go to the PTY otherwise)", ["C-\\ C-n"], ["C-\\ C-n"]),
];

pub type Seq = Vec<KeyEvent>;

pub fn parse_key(tok: &str) -> Option<KeyEvent> {
    let mut mods = KeyModifiers::NONE;
    let mut rest = tok;
    loop {
        if rest.len() > 2 && (rest.starts_with("C-") || rest.starts_with("A-") || rest.starts_with("S-")) {
            mods |= match &rest[..1] {
                "C" => KeyModifiers::CONTROL,
                "A" => KeyModifiers::ALT,
                _ => KeyModifiers::SHIFT,
            };
            rest = &rest[2..];
        } else {
            break;
        }
    }
    let code = match rest {
        "Enter" => KeyCode::Enter,
        "Esc" => KeyCode::Esc,
        "Tab" if mods.contains(KeyModifiers::SHIFT) => {
            mods.remove(KeyModifiers::SHIFT);
            KeyCode::BackTab
        }
        "Tab" => KeyCode::Tab,
        "Space" => KeyCode::Char(' '),
        "Up" => KeyCode::Up,
        "Down" => KeyCode::Down,
        "Left" => KeyCode::Left,
        "Right" => KeyCode::Right,
        "Home" => KeyCode::Home,
        "End" => KeyCode::End,
        "PageUp" => KeyCode::PageUp,
        "PageDown" => KeyCode::PageDown,
        "BS" => KeyCode::Backspace,
        "[" if mods.contains(KeyModifiers::CONTROL) => {
            mods = KeyModifiers::NONE;
            KeyCode::Esc
        }
        f if f.len() > 1 && f.starts_with('F') => KeyCode::F(f[1..].parse().ok()?),
        c if c.chars().count() == 1 => KeyCode::Char(c.chars().next()?),
        _ => return None,
    };
    Some(norm(KeyEvent::new(code, mods)))
}

/// Normalise so lookups match what terminals send: shift is implied by the char itself.
pub fn norm(k: KeyEvent) -> KeyEvent {
    let mut m = k.modifiers & (KeyModifiers::CONTROL | KeyModifiers::ALT | KeyModifiers::SHIFT);
    let code = match k.code {
        KeyCode::Char(c) => {
            m.remove(KeyModifiers::SHIFT);
            KeyCode::Char(if m.contains(KeyModifiers::CONTROL) { c.to_ascii_lowercase() } else { c })
        }
        KeyCode::BackTab => {
            m.remove(KeyModifiers::SHIFT);
            KeyCode::BackTab
        }
        c => c,
    };
    KeyEvent::new(code, m)
}

pub fn show_key(k: &KeyEvent) -> String {
    let mut s = String::new();
    if k.modifiers.contains(KeyModifiers::CONTROL) {
        s.push_str("C-");
    }
    if k.modifiers.contains(KeyModifiers::ALT) {
        s.push_str("A-");
    }
    if k.modifiers.contains(KeyModifiers::SHIFT) {
        s.push_str("S-");
    }
    s.push_str(&match k.code {
        KeyCode::Char(' ') => "Space".into(),
        KeyCode::Char(c) => c.to_string(),
        KeyCode::BackTab => "S-Tab".into(),
        KeyCode::F(n) => format!("F{n}"),
        KeyCode::Enter => "Enter".into(),
        KeyCode::Esc => "Esc".into(),
        KeyCode::Tab => "Tab".into(),
        KeyCode::PageUp => "PgUp".into(),
        KeyCode::PageDown => "PgDn".into(),
        c => format!("{c:?}"),
    });
    s
}

pub fn show_seq(s: &Seq) -> String {
    s.iter().map(show_key).collect::<Vec<_>>().join(" ")
}

pub struct Keymap {
    pub preset: Preset,
    pub source: String,
    /// (ctx, action) -> sequences
    pub binds: HashMap<(Ctx, &'static str), Vec<Seq>>,
    pub overridden: Vec<String>,
}

impl Keymap {
    pub fn new(preset: Preset, overrides: Option<(String, String)>) -> Self {
        let mut binds = HashMap::new();
        for d in DEFS {
            let keys = match preset {
                Preset::Vim => d.vim,
                Preset::Emacs => d.emacs,
            };
            let seqs: Vec<Seq> = keys.iter().filter_map(|s| s.split(' ').map(parse_key).collect::<Option<Seq>>()).collect();
            binds.insert((d.ctx, d.id), seqs);
        }
        let mut km = Keymap { preset, source: "built-in".into(), binds, overridden: vec![] };
        if let Some((path, text)) = overrides {
            km.apply(&path, &text);
        }
        km
    }

    /// keys.toml: `preset = "vim"` plus `[context] action = "key"` or `["k1", "k2"]`; `[]` unbinds.
    pub fn preset_from(text: &str) -> Option<Preset> {
        let t: toml::Table = text.parse().ok()?;
        match t.get("preset")?.as_str()? {
            "emacs" => Some(Preset::Emacs),
            _ => Some(Preset::Vim),
        }
    }

    fn apply(&mut self, path: &str, text: &str) {
        let Ok(t) = text.parse::<toml::Table>() else {
            self.source = format!("{path} (parse error, ignored)");
            return;
        };
        self.source = path.into();
        for ctx in Ctx::all() {
            let Some(tbl) = t.get(ctx.name()).and_then(|v| v.as_table()) else { continue };
            for (action, v) in tbl {
                let Some(def) = DEFS.iter().find(|d| d.ctx == ctx && d.id == action) else {
                    self.overridden.push(format!("unknown action {}.{action}", ctx.name()));
                    continue;
                };
                let strs: Vec<&str> = match v {
                    toml::Value::String(s) => vec![s.as_str()],
                    toml::Value::Array(a) => a.iter().filter_map(|x| x.as_str()).collect(),
                    _ => continue,
                };
                let seqs: Vec<Seq> = strs.iter().filter_map(|s| s.split(' ').map(parse_key).collect::<Option<Seq>>()).collect();
                self.overridden.push(format!("{}.{action}", ctx.name()));
                self.binds.insert((ctx, def.id), seqs);
            }
        }
    }

    /// Resolve a key sequence against a context chain. Returns the action, or whether the
    /// sequence is a prefix of some binding (so we should wait for more keys).
    pub fn lookup(&self, chain: &[Ctx], seq: &Seq) -> Lookup {
        let mut prefix = false;
        for ctx in chain {
            for d in DEFS.iter().filter(|d| d.ctx == *ctx) {
                for s in self.binds.get(&(d.ctx, d.id)).into_iter().flatten() {
                    if s == seq {
                        return Lookup::Action(*ctx, d.id);
                    }
                    if s.len() > seq.len() && s[..seq.len()] == seq[..] {
                        prefix = true;
                    }
                }
            }
        }
        if prefix { Lookup::Prefix } else { Lookup::None }
    }

    pub fn keys_for(&self, ctx: Ctx, id: &str) -> String {
        let v: Vec<String> = DEFS.iter().filter(|d| d.ctx == ctx && d.id == id).flat_map(|d| self.binds.get(&(d.ctx, d.id)).into_iter().flatten().map(show_seq)).collect();
        v.join(" / ")
    }
}

pub enum Lookup {
    Action(Ctx, &'static str),
    Prefix,
    None,
}
