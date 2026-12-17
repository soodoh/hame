//! PROTOTYPE: hame's own terminal tabs and splits wired into the views shell (soodoh/hame#53).

use crate::keymap::{self, Ctx, Lookup};
use crate::tabs::{Leaf, Node, Tab, ThreadLayout};
use crate::term::{self, Spec, Term};
use crate::{App, Focus, Obj, Variant, PROJECTS};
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

    /// Every Terminal of a Thread runs on the Thread's Environment, in its directory.
    pub fn spec_for(&self, tid: usize, takeover: bool) -> Spec {
        let t = self.thread(tid);
        let (_, _, path) = PROJECTS[self.project];
        let home = std::env::var("HOME").unwrap_or_else(|_| "/".into());
        let local = t.env == "devbox";
        let cwd = if local && std::path::Path::new(path).is_dir() { path.to_string() } else { home };
        let shell = std::env::var("SHELL").unwrap_or_else(|_| "sh".into());
        let shell_name = shell.rsplit('/').next().unwrap_or("sh").to_string();
        if takeover {
            let h = self.harness_of(tid).tag().0;
            let bin = [h, "nvim", "vi"].into_iter().find(|b| on_path(b)).unwrap_or("vi");
            return Spec { title: format!("⧉ Takeover · {bin}"), argv: vec![bin.into()], cwd, env: t.env.into(), takeover: true };
        }
        let argv = if local {
            vec![]
        } else {
            let banner = format!("printf '\\033[2m[prototype] real hame starts this Terminal on {} through its stead, in {}. This one is a local shell.\\033[0m\\n'; exec \"${{SHELL:-sh}}\" -l", t.env, path);
            vec!["sh".into(), "-c".into(), banner]
        };
        Spec { title: shell_name, argv, cwd, env: t.env.into(), takeover: false }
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
        if self.variant == Variant::Drawer && (l.active == 0 || !self.drawer) {
            return None;
        }
        match l.tabs.get(l.active)?.focus {
            Leaf::Term(i) => Some(i),
            Leaf::Conv => None,
        }
    }

    /// Is the Conversation where keys go (ignoring popups)?
    pub fn conv_focused(&self, tid: usize) -> bool {
        let l = self.layout_of(tid);
        match self.variant {
            Variant::Drawer => l.active == 0 || !self.drawer,
            _ => l.active == 0 && l.tabs[0].focus == Leaf::Conv,
        }
    }

    pub fn term_key(&mut self, raw: KeyEvent, k: KeyEvent, id: usize) {
        let mut seq = std::mem::take(&mut self.pending);
        seq.push(k);
        // Alt chords: hame's global layer, or straight to the program (F9).
        let alt_to_program = self.alt_passthrough && seq.len() == 1 && k.modifiers.contains(KeyModifiers::ALT);
        if !alt_to_program {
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
            if let Some(text) = t.copy_key(k) {
                term::osc52(&text);
                self.toast = Some(format!("Copied {} chars to the clipboard (OSC 52 through the outer terminal)", text.chars().count()));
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
        if let Obj::Thread(tid) = self.v().obj {
            let has = self.layout_of(tid).tabs.len() > 1;
            if self.variant == Variant::Drawer && !has {
                self.drawer = false;
                self.lay(tid).active = 0;
            }
            if self.layout_of(tid).active == 0 {
                self.vm().focus = Focus::Composer;
            }
        }
        self.save_state();
    }

    fn open_tab(&mut self, tid: usize, spec: Spec) {
        let t = self.new_term(spec);
        let l = self.lay(tid);
        l.tabs.push(Tab::of(Leaf::Term(t)));
        l.active = l.tabs.len() - 1;
        l.drawer_tab = l.active;
        if self.variant == Variant::Drawer {
            self.drawer = true;
        }
    }

    /// Header toggle / `Space j`: show the terminals.
    pub fn toggle_terminals(&mut self) {
        let Some(tid) = self.tid() else { return };
        let l = self.layout_of(tid);
        match self.variant {
            Variant::Drawer => {
                if l.tabs.len() == 1 {
                    self.open_tab(tid, self.spec_for(tid, false));
                } else {
                    self.drawer = !self.drawer;
                    let dr = self.drawer;
                    let l = self.lay(tid);
                    l.active = if dr { l.drawer_tab } else { 0 };
                }
            }
            _ if l.tabs.len() == 1 => self.open_tab(tid, self.spec_for(tid, false)),
            _ => {
                let l = self.lay(tid);
                l.active = if l.active == 0 { l.drawer_tab.min(l.tabs.len() - 1).max(1) } else { 0 };
            }
        }
        self.save_state();
    }

    pub fn tab_act(&mut self, id: &str, k: KeyEvent) {
        if id == "scroll_mode" {
            match self.focused_term() {
                Some(i) => {
                    self.terms.borrow_mut().get_mut(&i).unwrap().enter_copy();
                    self.toast = Some("Copy mode: j/k C-u/C-d g/G move · v/V select · y copies · q leaves".into());
                }
                None => self.toast = Some("Copy mode is for terminals; the conversation scrolls with j/k".into()),
            }
            return;
        }
        let Some(tid) = self.tid() else {
            self.toast = Some("Tabs and splits belong to a Thread: open one first".into());
            return;
        };
        let variant = self.variant;
        let n = self.layout_of(tid).tabs.len();
        match id {
            "new_tab" => self.open_tab(tid, self.spec_for(tid, false)),
            "prev_tab" | "next_tab" => {
                if n == 1 {
                    self.toast = Some(format!("No terminal tabs yet: {} opens one", self.first_key(Ctx::Global, "new_tab")));
                    return;
                }
                let dr = self.drawer;
                let l = self.lay(tid);
                // D: with the drawer shut, A-l opens it on its tab
                l.active = if variant == Variant::Drawer && !dr { l.drawer_tab } else if id == "next_tab" { (l.active + 1) % n } else { (l.active + n - 1) % n };
                if l.active >= 1 {
                    l.drawer_tab = l.active;
                }
                if variant == Variant::Drawer {
                    self.drawer = true;
                }
            }
            "split_right" | "split_down" => {
                let right = id == "split_right";
                let l = self.layout_of(tid);
                if l.active == 0 && variant == Variant::Tabs {
                    self.toast = Some(format!("Layout T: the Conversation tab doesn't split. {} opens a terminal tab", self.first_key(Ctx::Global, "new_tab")));
                    return;
                }
                if (l.active == 0 || !self.drawer) && variant == Variant::Drawer {
                    if n == 1 {
                        return self.open_tab(tid, self.spec_for(tid, false));
                    }
                    self.drawer = true;
                    let l = self.lay(tid);
                    l.active = l.drawer_tab;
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
                None => self.toast = Some("The Conversation doesn't close; Settle or Archive the Thread".into()),
            },
            "split_focus" => self.move_focus(k),
            "zoom" => {
                let dr = self.drawer;
                let l = self.lay(tid);
                if variant == Variant::Drawer && (l.active == 0 || !dr) {
                    self.toast = Some("Focus the drawer first, then zoom it".into());
                    return;
                }
                let a = l.active;
                let tab = &mut l.tabs[a];
                tab.zoom = !tab.zoom;
                let z = tab.zoom;
                self.toast = Some(if z { "Zoomed: this split fills the tab · again to restore" } else { "Unzoomed" }.into());
            }
            _ => {}
        }
        self.save_state();
    }

    fn move_focus(&mut self, k: KeyEvent) {
        let Some(tid) = self.tid() else { return };
        let rects = self.pane_rects.borrow().clone();
        let l = self.layout_of(tid);
        let cur_leaf = if self.variant == Variant::Drawer && (l.active == 0 || !self.drawer) { Leaf::Conv } else { l.tabs[l.active].focus };
        let Some(&(_, _, cur)) = rects.iter().find(|(_, lf, _)| *lf == cur_leaf) else { return };
        let (cx, cy) = (cur.x as i32 + cur.width as i32 / 2, cur.y as i32 + cur.height as i32 / 2);
        let dir = match k.code {
            KeyCode::Char('h') | KeyCode::Left => Some((-1, 0)),
            KeyCode::Char('l') | KeyCode::Right => Some((1, 0)),
            KeyCode::Char('j') | KeyCode::Down => Some((0, 1)),
            KeyCode::Char('k') | KeyCode::Up => Some((0, -1)),
            _ => None,
        };
        let target = match dir {
            Some((dx, dy)) => rects
                .iter()
                .filter(|(_, lf, r)| {
                    *lf != cur_leaf
                        && match (dx, dy) {
                            (1, _) => r.x >= cur.x + cur.width,
                            (-1, _) => r.x + r.width <= cur.x,
                            (_, 1) => r.y >= cur.y + cur.height,
                            _ => r.y + r.height <= cur.y,
                        }
                })
                .min_by_key(|(_, _, r)| {
                    let (x, y) = (r.x as i32 + r.width as i32 / 2, r.y as i32 + r.height as i32 / 2);
                    if dx != 0 { (x - cx).abs() + 3 * (y - cy).abs() } else { 3 * (x - cx).abs() + (y - cy).abs() }
                })
                .cloned(),
            None => {
                let i = rects.iter().position(|(_, lf, _)| *lf == cur_leaf).unwrap_or(0);
                rects.get((i + 1) % rects.len().max(1)).cloned()
            }
        };
        if let Some((ti, leaf, _)) = target {
            self.focus_leaf(tid, ti, leaf);
        }
    }

    pub fn focus_leaf(&mut self, tid: usize, ti: usize, leaf: Leaf) {
        let variant = self.variant;
        let l = self.lay(tid);
        if variant == Variant::Drawer && leaf == Leaf::Conv {
            l.active = 0;
        } else {
            l.active = ti;
            if let Some(t) = l.tabs.get_mut(ti) {
                t.focus = leaf;
            }
            if ti >= 1 {
                l.drawer_tab = ti;
            }
        }
        let v = self.vm();
        if (leaf == Leaf::Conv && v.focus != Focus::Timeline) || v.focus == Focus::Sidebar {
            v.focus = Focus::Composer;
        }
    }

    /// `C-\ C-n`: leave the Terminal for the Conversation.
    pub fn leave_terminal(&mut self) {
        if let Some(tid) = self.tid() {
            let l = self.lay(tid);
            l.active = 0;
            l.tabs[0].focus = Leaf::Conv;
            self.vm().focus = Focus::Composer;
        }
    }

    /// Takeover: the harness's own TUI in a hame tab, on the Thread's Environment.
    pub fn takeover(&mut self) {
        let Some(tid) = self.tid() else { return };
        let spec = self.spec_for(tid, true);
        let bin = spec.argv[0].clone();
        self.open_tab(tid, spec);
        if self.variant == Variant::Drawer {
            let l = self.lay(tid);
            let a = l.active;
            l.tabs[a].zoom = true;
        }
        self.toast = Some(format!("Takeover: {bin} runs in its own tab (real: `{bin} --resume <session>`). The tab closes when it exits"));
        self.save_state();
    }

    /// Ended Takeovers close their tab; OSC 52 copies from programs go to the outer terminal.
    pub fn reap(&mut self) {
        let mut ended = vec![];
        for (id, t) in self.terms.borrow_mut().iter_mut() {
            for c in t.take_clips() {
                term::osc52_raw(&c);
            }
            if t.spec.takeover && t.exit_status().is_some() {
                ended.push(*id);
            }
        }
        for id in ended {
            self.close_term(id);
            self.toast = Some("Takeover ended · stead catches the Thread up from the harness session".into());
        }
    }

    pub fn cycle_variant(&mut self) {
        self.variant = match self.variant {
            Variant::Tabs => Variant::Panes,
            Variant::Panes => Variant::Drawer,
            Variant::Drawer => Variant::Tabs,
        };
        if self.variant != Variant::Panes {
            for l in self.layouts.values_mut() {
                l.normalize_conv_alone();
            }
        }
        if let Some(tid) = self.tid() {
            self.drawer = self.variant == Variant::Drawer && self.layout_of(tid).active >= 1;
        }
        self.toast = Some(
            match self.variant {
                Variant::Tabs => "Layout T · tabs: Conversation is tab 1 and never splits; terminal tabs have their own splits",
                Variant::Panes => "Layout P · panes: the Conversation is a split too, so A-v beside it gives conversation | shell",
                Variant::Drawer => "Layout D · drawer: the Conversation stays; terminal tabs and splits live in a bottom drawer (zoom fills the screen)",
            }
            .into(),
        );
        self.save_state();
    }

    // ---------- mouse ----------

    /// Returns true when the event belonged to a Terminal.
    pub fn term_mouse(&mut self, col: u16, row: u16, kind: MouseEventKind, shift: bool) -> bool {
        if let (MouseEventKind::Drag(MouseButton::Left) | MouseEventKind::Up(MouseButton::Left), Some((id, start, r))) = (kind, self.drag) {
            let p = (row.clamp(r.y, r.y + r.height - 1) - r.y, col.clamp(r.x, r.x + r.width - 1) - r.x);
            let mut terms = self.terms.borrow_mut();
            let Some(t) = terms.get_mut(&id) else { return true };
            t.sel = Some((start, p));
            if matches!(kind, MouseEventKind::Up(_)) {
                self.drag = None;
                if start != p {
                    if let Some(text) = t.selection_text() {
                        term::osc52(&text);
                        self.toast = Some(format!("Copied {} chars (OSC 52)", text.chars().count()));
                    }
                } else {
                    t.sel = None;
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
                let mut terms = self.terms.borrow_mut();
                let Some(t) = terms.get_mut(&id) else { return true };
                t.sel = None;
                if t.mouse_mode() && !shift {
                    t.send_mouse(0, x, y, false);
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
                if t.mouse_mode() {
                    t.send_mouse(if up { 64 } else { 65 }, x, y, false);
                } else if t.alt_screen() {
                    // alternate scroll: full-screen programs without mouse get arrow keys
                    for _ in 0..3 {
                        t.send_key(KeyEvent::new(if up { KeyCode::Up } else { KeyCode::Down }, KeyModifiers::NONE));
                    }
                } else if t.copy.is_none() {
                    t.scroll_by(if up { 3 } else { -3 });
                }
                true
            }
            _ => true,
        }
    }

    // ---------- persistence (Open items) ----------

    pub fn encode_layouts(&self) -> Vec<String> {
        let terms = self.terms.borrow();
        let title = |id: usize| terms.get(&id).map(|t| t.spec.title.clone()).unwrap_or_else(|| "sh".into());
        let is_takeover = |l: &Leaf| matches!(l, Leaf::Term(i) if terms.get(i).is_some_and(|t| t.spec.takeover));
        let mut ids: Vec<&usize> = self.layouts.keys().collect();
        ids.sort();
        ids.into_iter()
            .filter_map(|tid| {
                let l = &self.layouts[tid];
                // Takeovers aren't restored: they end with the harness TUI
                let tabs: Vec<String> = l.tabs.iter().filter(|t| !t.root.leaves().iter().any(is_takeover)).map(|t| t.root.encode(&title)).collect();
                (tabs.len() > 1 || tabs.first().is_some_and(|t| t != "C")).then(|| format!("{tid}={}@{}", tabs.join(";"), l.active.min(tabs.len() - 1)))
            })
            .collect()
    }

    pub fn decode_layouts(&mut self, saved: &[String]) -> usize {
        let mut restored = 0;
        for s in saved {
            let Some((tid, rest)) = s.split_once('=') else { continue };
            let Ok(tid) = tid.parse::<usize>() else { continue };
            let (tabs_s, active) = rest.rsplit_once('@').unwrap_or((rest, "0"));
            let mut titles: Vec<String> = vec![];
            let base = self.next_term;
            let mut tabs = vec![];
            for t in tabs_s.split(';') {
                let mut mk = |title: &str| {
                    titles.push(title.to_string());
                    base + titles.len()
                };
                if let Some((root, "")) = Node::decode(t, &mut mk) {
                    let focus = root.leaves()[0];
                    tabs.push(Tab { root, focus, zoom: false });
                }
            }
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
            self.layouts.insert(tid, ThreadLayout { tabs, active, drawer_tab: active.max(1) });
        }
        restored
    }
}
