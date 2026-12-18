//! PROTOTYPE: stead's own terminal tabs and panes wired into the views shell (soodoh/stead#53).
//!
//! Round 2 of the prototype, after the owner's notes:
//! - the Conversation tab has a terminal pane you toggle, below (default) or beside it, or
//!   full-tab like a zoom (always on narrow and phone widths);
//! - terminal tabs have tmux-style splits; `A-h/j/k/l` moves between panes, and at the left or
//!   right edge either moves to the next tab (`terminal.edge = "tab"`) or wraps (`"wrap"`, with
//!   `C-Space n/p` for tabs). Up and down only ever move between panes;
//! - Alt chords are always stead's inside a Terminal, as in herdr.

use crate::keymap::{self, Ctx, Lookup};
use crate::tabs::{Dir, Leaf, Node, Tab, ThreadLayout};
use crate::term::{self, CopyOut, Spec, Term};
use crate::data::Section;
use crate::{App, Focus, Obj, PanelMode, PROJECTS};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEventKind};

fn on_path(bin: &str) -> bool {
    std::env::var("PATH").unwrap_or_default().split(':').any(|d| std::path::Path::new(d).join(bin).is_file())
}

fn is_prefix(k: &KeyEvent) -> bool {
    let s = keymap::show_key(k);
    s == "C-Space" || s == "C-z"
}

impl App {
    pub fn layout_of(&self, tid: usize) -> ThreadLayout {
        self.layouts.get(&tid).cloned().unwrap_or_default()
    }

    fn lay(&mut self, tid: usize) -> &mut ThreadLayout {
        self.layouts.entry(tid).or_default()
    }

    /// Full-tab panel: configured, or forced by a narrow or phone width.
    pub fn panel_full(&self) -> bool {
        self.panel == PanelMode::Full || self.narrow_hint || self.phone
    }

    /// Every Terminal of a Thread runs on the Thread's Environment, in its directory.
    pub fn spec_for(&self, tid: usize, takeover: bool) -> Spec {
        let t = self.thread(tid);
        let path = PROJECTS.iter().find(|p| p.0 == t.project).map(|p| p.2).unwrap_or("/");
        let home = std::env::var("HOME").unwrap_or_else(|_| "/".into());
        let local = t.env == "devbox";
        let cwd = if local && std::path::Path::new(path).is_dir() { path.to_string() } else { home };
        let shell = std::env::var("SHELL").unwrap_or_else(|_| "sh".into());
        let shell_name = shell.rsplit('/').next().unwrap_or("sh").to_string();
        if takeover {
            let h = self.harness_of(tid).tag().0;
            let bin = [h, "nvim", "vi"].into_iter().find(|b| on_path(b)).unwrap_or("vi");
            return Spec { title: format!("⧉ Takeover · {bin}"), argv: vec![bin.into()], cwd, env: t.env.into(), takeover: true, ephemeral: true };
        }
        let argv = if local {
            vec![]
        } else {
            let banner = format!("printf '\\033[2m[prototype] real stead starts this Terminal on {} through its steady, in {}. This one is a local shell.\\033[0m\\n'; exec \"${{SHELL:-sh}}\" -l", t.env, path);
            vec!["sh".into(), "-c".into(), banner]
        };
        Spec { title: shell_name, argv, cwd, env: t.env.into(), takeover: false, ephemeral: false }
    }

    pub fn new_term(&mut self, spec: Spec) -> usize {
        self.next_term += 1;
        self.terms.borrow_mut().insert(self.next_term, Term::new(spec));
        self.next_term
    }

    /// The Terminal that keys go to right now, if any.
    pub fn focused_term(&self) -> Option<usize> {
        let v = self.v();
        if v.picker.is_some() || v.options.is_some() || v.help || v.focus == Focus::Sidebar {
            return None;
        }
        let Obj::Thread(tid) = v.obj else { return None };
        let l = self.layouts.get(&tid)?;
        match l.tabs.get(l.active)?.focus {
            Leaf::Term(i) => Some(i),
            Leaf::Conv => None,
        }
    }

    pub fn conv_focused(&self, tid: usize) -> bool {
        let l = self.layout_of(tid);
        l.active == 0 && l.tabs[0].focus == Leaf::Conv
    }

    pub fn term_key(&mut self, raw: KeyEvent, k: KeyEvent, id: usize) {
        let mut seq = std::mem::take(&mut self.pending);
        seq.push(k);
        // Quick-select labels and a search being typed take every plain key.
        let modal = {
            let terms = self.terms.borrow();
            terms.get(&id).is_some_and(|t| t.hints.is_some() || t.copy.as_ref().is_some_and(|c| c.editing.is_some()))
        };
        if !(modal && seq.len() == 1 && !k.modifiers.contains(KeyModifiers::ALT)) {
            match self.keys.lookup(&[Ctx::Terminal, Ctx::Global], &seq) {
                Lookup::Action(ctx, a) => return self.act(ctx, a, k),
                Lookup::Prefix => {
                    self.pending = seq;
                    return;
                }
                Lookup::None => {}
            }
        }
        let mut terms = self.terms.borrow_mut();
        let Some(t) = terms.get_mut(&id) else { return };
        if seq.len() > 1 {
            // prefix twice sends the prefix key itself (C-z suspends, C-Space sets the mark)
            if is_prefix(&seq[0]) {
                if seq.len() == 2 && seq[1] == seq[0] {
                    t.send_key(seq[0]);
                }
            } else {
                for s in &seq {
                    t.send_key(*s);
                }
            }
            return;
        }
        if t.hints.is_some() {
            if let Some((text, paste)) = t.hint_key(raw) {
                if paste {
                    t.paste(&text);
                    self.toast = Some(format!("Pasted {text}"));
                } else {
                    term::osc52(&text);
                    self.toast = Some(format!("Copied {text}"));
                }
            }
            return;
        }
        if let Some(st) = t.exit_status() {
            match k.code {
                KeyCode::Enter => {
                    drop(terms);
                    self.close_term(id);
                    self.toast = Some(format!("Terminal closed ({st})"));
                }
                KeyCode::Char('r') => t.restart(),
                _ => {}
            }
            return;
        }
        if t.copy.is_some() {
            match t.copy_key(raw) {
                CopyOut::Yank(text, what) => {
                    term::osc52(&text);
                    let n = text.lines().count();
                    self.toast = Some(format!("Copied {what}: {} chars, {n} line{} (OSC 52)", text.chars().count(), if n == 1 { "" } else { "s" }));
                }
                CopyOut::PassThrough => t.send_key(raw),
                CopyOut::Toast(s) => self.toast = Some(s),
                CopyOut::Exit | CopyOut::None => {}
            }
            return;
        }
        t.send_key(raw);
    }

    pub fn close_term(&mut self, id: usize) {
        for l in self.layouts.values_mut() {
            l.remove_term(id);
        }
        self.terms.borrow_mut().remove(&id);
        if self.focused_term().is_none() && self.tid().is_some() {
            let v = self.vm();
            if v.focus != Focus::Timeline {
                v.focus = Focus::Composer;
            }
        }
        self.save_state();
    }

    fn open_tab(&mut self, tid: usize, spec: Spec) {
        let t = self.new_term(spec);
        let l = self.lay(tid);
        l.tabs.push(Tab::of(Leaf::Term(t)));
        l.active = l.tabs.len() - 1;
    }

    /// The Conversation tab's terminal pane: show (creating a Terminal if it has none) or hide.
    pub fn toggle_panel(&mut self, right: Option<bool>) {
        let Some(tid) = self.tid() else { return };
        let l = self.layout_of(tid);
        let full = self.panel_full();
        let right = right.unwrap_or(self.panel == PanelMode::Right);
        if l.panel_shown() {
            let in_panel = l.active == 0 && l.tabs[0].focus != Leaf::Conv;
            let l = self.lay(tid);
            l.active = 0;
            if full && !in_panel {
                // full-tab: the pane is out of sight, so the toggle brings it back
                let f = l.panel().map(|p| p.leaves()[0]).unwrap();
                l.tabs[0].focus = f;
            } else {
                l.hide_panel();
                self.vm().focus = Focus::Composer;
            }
        } else {
            let fresh = if l.panel_hidden.is_none() { Some(Leaf::Term(self.new_term(self.spec_for(tid, false)))) } else { None };
            let l = self.lay(tid);
            l.active = 0;
            l.show_panel(right, fresh);
        }
        self.save_state();
    }

    pub fn tab_act(&mut self, id: &str, k: KeyEvent) {
        match id {
            "scroll_mode" | "quick_select" | "edit_scrollback" => return self.term_tool(id),
            _ => {}
        }
        let Some(tid) = self.tid() else {
            self.toast = Some("Tabs and panes belong to a Thread: open one first".into());
            return;
        };
        // an archived Thread keeps no Terminals: opening one brings it back to Active
        if matches!(id, "new_tab" | "split_right" | "split_down" | "toggle_panel") && self.thread(tid).section == Section::Archived {
            self.set_section(tid, Section::Active);
            self.toast = Some("Back in Active: archived threads keep no terminals".into());
        }
        let n = self.layout_of(tid).tabs.len();
        match id {
            "new_tab" => self.open_tab(tid, self.spec_for(tid, false)),
            "toggle_panel" => self.toggle_panel(None),
            "prev_tab" | "next_tab" => self.goto_tab(tid, id == "next_tab", None),
            "pane_left" | "pane_right" | "pane_up" | "pane_down" => {
                let dir = match id {
                    "pane_left" => Dir::Left,
                    "pane_right" => Dir::Right,
                    "pane_up" => Dir::Up,
                    _ => Dir::Down,
                };
                self.move_focus(tid, dir);
            }
            "split_right" | "split_down" => {
                let right = id == "split_right";
                let l = self.layout_of(tid);
                if l.active == 0 && l.tabs[0].focus == Leaf::Conv {
                    // from the Conversation: open its terminal pane on that side
                    if !l.panel_shown() {
                        return self.toggle_panel(Some(right));
                    }
                    let first = l.panel().unwrap().leaves()[0];
                    self.lay(tid).tabs[0].focus = first;
                }
                let t = self.new_term(self.spec_for(tid, false));
                let l = self.lay(tid);
                let a = l.active;
                let tab = &mut l.tabs[a];
                let at = tab.focus;
                tab.root.split(at, Leaf::Term(t), right);
                tab.focus = Leaf::Term(t);
                tab.zoom = false;
            }
            "close_split" => match self.focused_term() {
                Some(i) => {
                    self.close_term(i);
                    self.toast = Some("Terminal ended (its holder would stop the shell)".into());
                }
                // closing the Conversation pane closes the Thread: archive or delete
                None => self.ask_close_thread(tid),
            },
            "zoom" => {
                let l = self.lay(tid);
                let a = l.active;
                let tab = &mut l.tabs[a];
                if tab.root.leaves().len() < 2 {
                    self.toast = Some("Nothing to zoom: this tab has one pane".into());
                    return;
                }
                tab.zoom = !tab.zoom;
                let z = tab.zoom;
                self.toast = Some(if z { "Zoomed: this pane fills the tab · again to restore" } else { "Unzoomed" }.into());
            }
            _ => {}
        }
        let _ = (n, k);
        self.save_state();
    }

    /// Next or previous tab, landing on the pane nearest the side you came from.
    fn goto_tab(&mut self, tid: usize, next: bool, from: Option<Dir>) {
        let n = self.layout_of(tid).tabs.len();
        if n == 1 {
            self.toast = Some(format!("One tab: {} opens a terminal tab, {} a pane here", self.first_key(Ctx::Global, "new_tab"), self.first_key(Ctx::Global, "toggle_panel")));
            return;
        }
        let full = self.panel_full();
        let l = self.lay(tid);
        l.active = if next { (l.active + 1) % n } else { (l.active + n - 1) % n };
        if let Some(d) = from {
            let a = l.active;
            let tab = &mut l.tabs[a];
            if !tab.zoom && !(a == 0 && full) {
                tab.focus = tab.root.entry(d);
            }
        }
        if self.conv_focused(tid) && self.v().focus != Focus::Timeline {
            self.vm().focus = Focus::Composer;
        }
    }

    fn move_focus(&mut self, tid: usize, dir: Dir) {
        let l = self.layout_of(tid);
        let tab = &l.tabs[l.active];
        let horiz = matches!(dir, Dir::Left | Dir::Right);
        // "tab": nothing wraps, and left/right at the edge change tab. "wrap": both axes wrap.
        match tab.root.neighbour(tab.focus, dir, !self.edge_tab) {
            Some(leaf) => {
                // a zoomed (or full-tab) view follows the focus, as in herdr
                let l = self.lay(tid);
                let a = l.active;
                l.tabs[a].focus = leaf;
                let v = self.vm();
                if leaf == Leaf::Conv && v.focus != Focus::Timeline {
                    v.focus = Focus::Composer;
                }
            }
            None if horiz && self.edge_tab => self.goto_tab(tid, dir == Dir::Right, Some(if dir == Dir::Right { Dir::Left } else { Dir::Right })),
            None if tab.root.leaves().len() == 1 && !horiz => {
                self.toast = Some(format!("Up/down move between panes; this tab has one. {} or {} adds one", self.first_key(Ctx::Global, "split_down"), self.first_key(Ctx::Global, "toggle_panel")));
            }
            None => {}
        }
    }

    /// Copy mode, quick select, and the scrollback in $EDITOR, on the focused Terminal.
    fn term_tool(&mut self, id: &str) {
        let Some(i) = self.focused_term() else {
            if id == "scroll_mode" && self.tid().is_some() {
                // the Conversation pane has the same copy mode as a Terminal
                self.vm().focus = Focus::Timeline;
                return crate::convcopy::enter(self, false);
            }
            self.toast = Some("Quick select and the scrollback editor work on terminals".into());
            return;
        };
        match id {
            "scroll_mode" => {
                self.terms.borrow_mut().get_mut(&i).unwrap().enter_copy(false);
            }
            "quick_select" => {
                let n = self.terms.borrow_mut().get_mut(&i).unwrap().start_hints();
                self.toast = Some(if n == 0 { "Nothing to pick: no URLs, paths, hashes or addresses on screen".into() } else { format!("Quick select: type a label to copy it, or the label in capitals to paste it ({n} found)") });
            }
            _ => {
                let text = self.terms.borrow().get(&i).unwrap().scrollback_text();
                let path = std::env::temp_dir().join(format!("stead-scrollback-{i}.txt"));
                let _ = std::fs::write(&path, &text);
                let editor = std::env::var("EDITOR").ok().filter(|e| on_path(e.split_whitespace().next().unwrap_or(""))).unwrap_or_else(|| if on_path("nvim") { "nvim".into() } else { "vi".into() });
                let mut argv: Vec<String> = editor.split_whitespace().map(String::from).collect();
                argv.push("+".into());
                argv.push(path.display().to_string());
                let Some(tid) = self.tid() else { return };
                let cwd = self.spec_for(tid, false).cwd;
                let spec = Spec { title: format!("scrollback · {}", argv[0]), argv, cwd, env: self.thread(tid).env.into(), takeover: false, ephemeral: true };
                self.open_tab(tid, spec);
                self.toast = Some(format!("Scrollback ({} lines) opened in its own tab; it closes when the editor quits", text.lines().count()));
            }
        }
    }

    /// `C-\ C-n`: leave the Terminal for the composer.
    pub fn leave_terminal(&mut self) {
        if let Some(tid) = self.tid() {
            let l = self.lay(tid);
            l.active = 0;
            l.tabs[0].focus = Leaf::Conv;
            self.vm().focus = Focus::Composer;
        }
    }

    /// Takeover: the harness's own TUI in a stead tab, on the Thread's Environment.
    pub fn takeover(&mut self) {
        let Some(tid) = self.tid() else { return };
        let spec = self.spec_for(tid, true);
        let bin = spec.argv[0].clone();
        self.open_tab(tid, spec);
        self.toast = Some(format!("Takeover: {bin} runs in its own tab (real: `{bin} --resume <session>`). The tab closes when it exits"));
        self.save_state();
    }

    /// Ephemeral programs close their pane on exit; OSC 52 copies from programs go to the
    /// outer terminal.
    pub fn reap(&mut self) {
        let mut ended = vec![];
        for (id, t) in self.terms.borrow_mut().iter_mut() {
            for c in t.take_clips() {
                term::osc52_raw(&c);
            }
            if t.spec.ephemeral && t.exit_status().is_some() {
                ended.push((*id, t.spec.takeover));
            }
        }
        for (id, takeover) in ended {
            self.close_term(id);
            if takeover {
                self.toast = Some("Takeover ended · steady catches the Thread up from the harness session".into());
            }
        }
    }

    pub fn cycle_panel_mode(&mut self) {
        self.panel = match self.panel {
            PanelMode::Bottom => PanelMode::Right,
            PanelMode::Right => PanelMode::Full,
            PanelMode::Full => PanelMode::Bottom,
        };
        // re-orient shown panes to the new default
        let right = self.panel == PanelMode::Right;
        for l in self.layouts.values_mut() {
            if let Node::Split { right: r, .. } = &mut l.tabs[0].root {
                *r = right;
            }
            l.panel_right = right;
        }
        self.toast = Some(
            match self.panel {
                PanelMode::Bottom => "terminal.panel = \"bottom\": the Conversation tab's terminal pane opens below (default)",
                PanelMode::Right => "terminal.panel = \"right\": the Conversation tab's terminal pane opens beside it",
                PanelMode::Full => "terminal.panel = \"full\": the pane takes the whole tab, like a zoom (always so on narrow widths)",
            }
            .into(),
        );
        self.save_state();
    }

    pub fn toggle_edge(&mut self) {
        self.edge_tab = !self.edge_tab;
        self.toast = Some(if self.edge_tab {
            "terminal.edge = \"tab\": A-h/A-l at the edge of a tab go to the previous/next tab".to_string()
        } else {
            format!("terminal.edge = \"wrap\": A-h/A-l wrap inside the tab; {} / {} switch tabs", self.first_key(Ctx::Global, "prev_tab"), self.first_key(Ctx::Global, "next_tab"))
        });
        self.save_state();
    }

    // ---------- mouse ----------

    /// Returns true when the event belonged to a Terminal.
    pub fn term_mouse(&mut self, col: u16, row: u16, kind: MouseEventKind, shift: bool) -> bool {
        if let (MouseEventKind::Drag(MouseButton::Left) | MouseEventKind::Up(MouseButton::Left), Some((id, start, r))) = (kind, self.drag) {
            let p = (row.clamp(r.y, r.y + r.height - 1) - r.y, col.clamp(r.x, r.x + r.width - 1) - r.x);
            let mut terms = self.terms.borrow_mut();
            let Some(t) = terms.get_mut(&id) else { return true };
            if matches!(kind, MouseEventKind::Drag(_)) || start != p {
                t.sel = Some((start, p));
            }
            if matches!(kind, MouseEventKind::Up(_)) {
                self.drag = None;
                if start != p {
                    if let Some(text) = t.selection_text() {
                        term::osc52(&text);
                        self.toast = Some(format!("Copied {} chars (OSC 52)", text.chars().count()));
                    }
                }
            }
            return true;
        }
        let hit = self.pane_rects.borrow().iter().find(|(_, _, r)| col >= r.x && col < r.x + r.width && row >= r.y && row < r.y + r.height).cloned();
        let Some((ti, leaf, r)) = hit else { return false };
        let Some(tid) = self.tid() else { return false };
        let (x, y) = (col - r.x, row - r.y);
        match (leaf, kind) {
            (Leaf::Conv, MouseEventKind::Down(_)) => {
                self.focus_leaf(tid, ti, leaf);
                false
            }
            (Leaf::Conv, _) => false,
            (Leaf::Term(id), MouseEventKind::Down(MouseButton::Left)) => {
                self.focus_leaf(tid, ti, leaf);
                // double-click a word, triple-click a line (as in every terminal)
                let now = std::time::Instant::now();
                let count = match self.last_click {
                    Some((t, i, ry, rx, n)) if i == id && ry == y && rx.abs_diff(x) <= 1 && now.duration_since(t).as_millis() < 450 => n % 3 + 1,
                    _ => 1,
                };
                self.last_click = Some((now, id, y, x, count));
                let mut terms = self.terms.borrow_mut();
                let Some(t) = terms.get_mut(&id) else { return true };
                t.sel = None;
                t.hints = None;
                if t.mouse_mode() && !shift {
                    t.send_mouse(0, x, y, false);
                } else if count >= 2 {
                    if let Some(w) = t.select_word(y, x, count == 3) {
                        term::osc52(&w);
                        self.toast = Some(format!("Copied {}", if count == 3 { "the line".to_string() } else { w }));
                    }
                } else {
                    self.drag = Some((id, (y, x), r));
                }
                true
            }
            (Leaf::Term(id), MouseEventKind::Up(MouseButton::Left)) => {
                if let Some(t) = self.terms.borrow().get(&id).filter(|t| t.mouse_mode()) {
                    t.send_mouse(0, x, y, true);
                }
                true
            }
            (Leaf::Term(id), MouseEventKind::ScrollUp | MouseEventKind::ScrollDown) => {
                let up = matches!(kind, MouseEventKind::ScrollUp);
                let mut terms = self.terms.borrow_mut();
                let Some(t) = terms.get_mut(&id) else { return true };
                if t.mouse_mode() && !shift {
                    t.send_mouse(if up { 64 } else { 65 }, x, y, false);
                } else if t.alt_screen() {
                    // alternate scroll: full-screen programs without mouse get arrow keys
                    for _ in 0..3 {
                        t.send_key(KeyEvent::new(if up { KeyCode::Up } else { KeyCode::Down }, KeyModifiers::NONE));
                    }
                } else {
                    // tmux-style: the wheel enters scroll mode, and scrolling back down leaves it
                    t.wheel(if up { 3 } else { -3 });
                }
                true
            }
            _ => true,
        }
    }

    pub fn focus_leaf(&mut self, tid: usize, ti: usize, leaf: Leaf) {
        let l = self.lay(tid);
        l.active = ti;
        if let Some(t) = l.tabs.get_mut(ti) {
            t.focus = leaf;
        }
        let v = self.vm();
        if (leaf == Leaf::Conv && v.focus != Focus::Timeline) || v.focus == Focus::Sidebar {
            v.focus = Focus::Composer;
        }
    }

    // ---------- persistence (Open items) ----------

    pub fn encode_layouts(&self) -> Vec<String> {
        let terms = self.terms.borrow();
        let title = |id: usize| terms.get(&id).map(|t| t.spec.title.clone()).unwrap_or_else(|| "sh".into());
        // Takeovers and the scrollback editor aren't restored: they end with their program
        let eph = |l: &Leaf| matches!(l, Leaf::Term(i) if terms.get(i).is_some_and(|t| t.spec.ephemeral));
        let mut ids: Vec<&usize> = self.layouts.keys().collect();
        ids.sort();
        ids.into_iter()
            .filter_map(|tid| {
                let l = &self.layouts[tid];
                let tabs: Vec<String> = l.tabs.iter().filter(|t| !t.root.leaves().iter().any(eph)).map(|t| t.root.encode(&title)).collect();
                let hidden = l.panel_hidden.as_ref().map(|n| n.encode(&title)).unwrap_or_default();
                (tabs.len() > 1 || tabs.first().is_some_and(|t| t != "C") || !hidden.is_empty()).then(|| format!("{tid}={}@{}!{}{}", tabs.join(";"), l.active.min(tabs.len() - 1), if l.panel_right { "R" } else { "D" }, hidden))
            })
            .collect()
    }

    pub fn decode_layouts(&mut self, saved: &[String]) -> usize {
        let mut restored = 0;
        for s in saved {
            let Some((tid, rest)) = s.split_once('=') else { continue };
            let Ok(tid) = tid.parse::<usize>() else { continue };
            let (rest, hidden) = rest.split_once('!').unwrap_or((rest, ""));
            let (tabs_s, active) = rest.rsplit_once('@').unwrap_or((rest, "0"));
            let mut titles: Vec<String> = vec![];
            let base = self.next_term;
            let mut tabs = vec![];
            let mut mk = |title: &str| {
                titles.push(title.to_string());
                base + titles.len()
            };
            for t in tabs_s.split(';') {
                if let Some((root, "")) = Node::decode(t, &mut mk) {
                    let focus = root.leaves()[0];
                    tabs.push(Tab { root, focus, zoom: false });
                }
            }
            let panel_right = hidden.starts_with('R');
            let panel_hidden = hidden.get(1..).and_then(|h| Node::decode(h, &mut mk)).map(|x| x.0);
            if tabs.is_empty() || !tabs[0].root.contains(Leaf::Conv) {
                continue;
            }
            for title in titles {
                let mut spec = self.spec_for(tid, false);
                spec.title = title;
                self.new_term(spec);
                restored += 1;
            }
            let active = active.parse::<usize>().unwrap_or(0).min(tabs.len() - 1);
            self.layouts.insert(tid, ThreadLayout { tabs, active, panel_hidden, panel_right });
        }
        restored
    }
}
