//! PROTOTYPE: a Terminal that stead draws itself (soodoh/stead#53).
//!
//! In real stead the PTY and the screen state live in the Terminal's holder (ADR 0007), which
//! keeps libghostty-vt and hands a View a snapshot plus the byte stream. Here the prototype owns
//! the PTY and `vt100` stands in for libghostty-vt. Everything dies when the prototype quits.
//!
//! Copy mode takes the best-loved parts of each multiplexer and terminal:
//! - tmux: vi copy mode, `v`/`V`/`C-v` selection, wheel scrolling that leaves at the bottom,
//!   and any other key in scroll mode goes back to the program;
//! - zellij / herdr: search with every match highlighted, and the scrollback in `$EDITOR`;
//! - WezTerm / kitty: quick-select hints, and prompt jumps plus "copy that command's output"
//!   from shell-integration marks (OSC 133, which fish 4 emits).

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use portable_pty::{native_pty_system, Child, CommandBuilder, MasterPty, PtySize};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use std::io::{Read, Write};
use std::num::NonZeroU16;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

pub const SEL_BG: Color = Color::Rgb(60, 80, 140);
const MATCH_BG: Color = Color::Rgb(110, 90, 20);
const CUR_MATCH_BG: Color = Color::Rgb(230, 160, 30);

/// Answers the queries a shell sends at startup (fish 4 waits on DA1), and collects the
/// window title, OSC 52 copies and OSC 133 prompt marks.
#[derive(Default)]
pub struct Cb {
    pub replies: Vec<u8>,
    pub title: Option<String>,
    pub clip: Vec<Vec<u8>>,
    /// (absolute line, kind): `A` prompt start, `C` command output start.
    pub marks: Vec<(i64, char)>,
}

fn history_len(s: &mut vt100::Screen) -> i64 {
    let keep = s.scrollback();
    s.set_scrollback(usize::MAX);
    let n = s.scrollback();
    s.set_scrollback(keep);
    n as i64
}

impl vt100::Callbacks for Cb {
    fn set_window_title(&mut self, _: &mut vt100::Screen, title: &[u8]) {
        self.title = Some(String::from_utf8_lossy(title).into_owned());
    }
    fn copy_to_clipboard(&mut self, _: &mut vt100::Screen, _ty: &[u8], data: &[u8]) {
        self.clip.push(data.to_vec());
    }
    fn unhandled_osc(&mut self, s: &mut vt100::Screen, params: &[&[u8]]) {
        if params.first() == Some(&&b"133"[..]) {
            if let Some(k @ (b'A' | b'C')) = params.get(1).and_then(|p| p.first()).copied() {
                let abs = history_len(s) + s.cursor_position().0 as i64;
                if self.marks.last() != Some(&(abs, k as char)) {
                    self.marks.push((abs, k as char));
                }
            }
        }
    }
    fn unhandled_csi(&mut self, s: &mut vt100::Screen, i1: Option<u8>, _i2: Option<u8>, params: &[&[u16]], c: char) {
        let p0 = params.first().and_then(|p| p.first()).copied().unwrap_or(0);
        match (i1, c) {
            (None, 'c') => self.replies.extend_from_slice(b"\x1b[?62;22c"),
            (Some(b'>'), 'c') => self.replies.extend_from_slice(b"\x1b[>1;10;0c"),
            (None, 'n') if p0 == 5 => self.replies.extend_from_slice(b"\x1b[0n"),
            (None, 'n') if p0 == 6 => {
                let (r, col) = s.cursor_position();
                self.replies.extend_from_slice(format!("\x1b[{};{}R", r + 1, col + 1).as_bytes());
            }
            // kitty keyboard protocol query: say "not enabled"
            (Some(b'?'), 'u') => self.replies.extend_from_slice(b"\x1b[?0u"),
            _ => {}
        }
    }
}

#[derive(Clone)]
pub struct Spec {
    pub title: String,
    /// Empty means the user's login shell.
    pub argv: Vec<String>,
    pub cwd: String,
    /// The Thread's Environment; every Terminal of a Thread runs there.
    pub env: String,
    pub takeover: bool,
    /// Closes its pane when the program exits (Takeover, the scrollback editor).
    pub ephemeral: bool,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum SelKind {
    Char,
    Line,
    Block,
}

/// Copy mode. Lines are "virtual": 0 is the top of the live screen, negative is scrollback.
pub struct Copy {
    pub line: i64,
    pub col: u16,
    pub anchor: Option<(i64, u16)>,
    pub kind: SelKind,
    /// Entered with the mouse wheel: just scrolling. Leaves at the bottom; other keys go to
    /// the program.
    pub passive: bool,
    pub search: String,
    pub search_back: bool,
    /// While typing a search: the query so far, and where the cursor was.
    pub editing: Option<(String, i64, u16)>,
    pub matches: Vec<(i64, u16, u16)>,
    pub pending_g: bool,
}

pub enum CopyOut {
    None,
    Yank(String, &'static str),
    Exit,
    /// Passive scroll mode: this key belongs to the program.
    PassThrough,
    Toast(String),
}

pub struct Hints {
    /// (row, col, text, label)
    pub items: Vec<(u16, u16, String, String)>,
    pub typed: String,
}

pub struct Term {
    pub spec: Spec,
    pub parser: Arc<Mutex<vt100::Parser<Cb>>>,
    master: Option<Box<dyn MasterPty + Send>>,
    writer: Option<Arc<Mutex<Box<dyn Write + Send>>>>,
    child: Option<Box<dyn Child + Send + Sync>>,
    pub exited: Arc<AtomicBool>,
    pub size: (u16, u16),
    pub copy: Option<Copy>,
    pub hints: Option<Hints>,
    /// Mouse selection on the visible screen: (row, col) start and end, and whether linewise.
    pub sel: Option<((u16, u16), (u16, u16))>,
    pub error: Option<String>,
    pub fg: crate::procicons::Fg,
}

fn nz(n: u16) -> NonZeroU16 {
    NonZeroU16::new(n.max(1)).unwrap()
}

fn class(c: char, big: bool) -> u8 {
    if c.is_whitespace() {
        0
    } else if big || c.is_alphanumeric() || c == '_' {
        1
    } else {
        2
    }
}

impl Term {
    pub fn new(spec: Spec) -> Self {
        Term { spec, parser: Arc::new(Mutex::new(vt100::Parser::new_with_callbacks(nz(24), nz(80), 10_000, Cb::default()))), master: None, writer: None, child: None, exited: Arc::new(AtomicBool::new(false)), size: (0, 0), copy: None, hints: None, sel: None, error: None, fg: Default::default() }
    }

    pub fn spawned(&self) -> bool {
        self.master.is_some() || self.error.is_some()
    }

    pub fn title(&self) -> String {
        let t = self.parser.lock().unwrap().callbacks().title.clone().filter(|t| !t.trim().is_empty());
        t.unwrap_or_else(|| self.spec.title.clone())
    }

    /// (foreground process, cwd) for tab titles.
    pub fn fg_info(&self) -> (String, String) {
        let pgid = self.master.as_ref().and_then(|m| m.process_group_leader());
        let (p, d) = self.fg.get(pgid, &self.spec.cwd);
        (if p.is_empty() { self.spec.title.clone() } else { p }, d)
    }

    pub fn alt_screen(&self) -> bool {
        self.parser.lock().unwrap().screen().alternate_screen()
    }

    pub fn mouse_mode(&self) -> bool {
        self.parser.lock().unwrap().screen().mouse_protocol_mode() != vt100::MouseProtocolMode::None
    }

    pub fn spawn(&mut self, rows: u16, cols: u16) {
        let pty = match native_pty_system().openpty(PtySize { rows, cols, pixel_width: 0, pixel_height: 0 }) {
            Ok(p) => p,
            Err(e) => {
                self.error = Some(format!("openpty: {e}"));
                return;
            }
        };
        let mut cmd = if self.spec.argv.is_empty() { CommandBuilder::new_default_prog() } else { CommandBuilder::from_argv(self.spec.argv.iter().map(Into::into).collect()) };
        cmd.cwd(&self.spec.cwd);
        cmd.env("TERM", "xterm-256color");
        cmd.env("COLORTERM", "truecolor");
        cmd.env("STEAD_ENV", &self.spec.env);
        // What real steady does for every PTY it launches: no multiplexer env leaks in.
        for k in ["TMUX", "TMUX_PANE", "HERDR_SESSION", "ZELLIJ", "ZELLIJ_SESSION_NAME"] {
            cmd.env_remove(k);
        }
        let child = match pty.slave.spawn_command(cmd) {
            Ok(c) => c,
            Err(e) => {
                self.error = Some(format!("spawn {:?}: {e}", self.spec.argv));
                return;
            }
        };
        drop(pty.slave);
        let mut reader = pty.master.try_clone_reader().unwrap();
        let writer = Arc::new(Mutex::new(pty.master.take_writer().unwrap()));
        self.parser.lock().unwrap().set_size(nz(rows), nz(cols));
        let (parser, w2, exited) = (self.parser.clone(), writer.clone(), self.exited.clone());
        std::thread::spawn(move || {
            let mut buf = [0u8; 16384];
            loop {
                match reader.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        let replies = {
                            let mut p = parser.lock().unwrap();
                            p.process(&buf[..n]);
                            std::mem::take(&mut p.callbacks_mut().replies)
                        };
                        if !replies.is_empty() {
                            let _ = w2.lock().unwrap().write_all(&replies);
                        }
                    }
                }
            }
            exited.store(true, Ordering::SeqCst);
        });
        self.master = Some(pty.master);
        self.writer = Some(writer);
        self.child = Some(child);
        self.size = (rows, cols);
    }

    pub fn restart(&mut self) {
        self.kill();
        let spec = self.spec.clone();
        *self = Term::new(spec);
    }

    pub fn kill(&mut self) {
        if let Some(c) = self.child.as_mut() {
            let _ = c.kill();
        }
        self.master = None;
        self.writer = None;
        self.child = None;
    }

    pub fn exit_status(&mut self) -> Option<String> {
        if !self.exited.load(Ordering::SeqCst) {
            return None;
        }
        Some(match self.child.as_mut().and_then(|c| c.try_wait().ok().flatten()) {
            Some(s) if s.success() => "exited 0".into(),
            Some(s) => format!("exited {}", s.exit_code()),
            None => "exited".into(),
        })
    }

    pub fn resize(&mut self, rows: u16, cols: u16) {
        if self.size == (rows, cols) || rows == 0 || cols == 0 {
            return;
        }
        self.size = (rows, cols);
        if let Some(m) = &self.master {
            let _ = m.resize(PtySize { rows, cols, pixel_width: 0, pixel_height: 0 });
        }
        self.parser.lock().unwrap().set_size(nz(rows), nz(cols));
    }

    pub fn write(&self, bytes: &[u8]) {
        if let Some(w) = &self.writer {
            let mut w = w.lock().unwrap();
            let _ = w.write_all(bytes);
            let _ = w.flush();
        }
    }

    pub fn send_key(&mut self, k: KeyEvent) {
        let app_cursor = self.parser.lock().unwrap().screen().application_cursor();
        // typing snaps back to the live screen, like every terminal
        self.parser.lock().unwrap().screen_mut().set_scrollback(0);
        self.sel = None;
        self.write(&encode(k, app_cursor));
    }

    pub fn paste(&mut self, s: &str) {
        let bracketed = self.parser.lock().unwrap().screen().bracketed_paste();
        if bracketed {
            self.write(b"\x1b[200~");
        }
        self.write(s.as_bytes());
        if bracketed {
            self.write(b"\x1b[201~");
        }
    }

    /// Mouse to the program inside, SGR encoding (what vim, nvim and harness TUIs ask for).
    pub fn send_mouse(&self, button: u8, col: u16, row: u16, release: bool) {
        let s = format!("\x1b[<{button};{};{}{}", col + 1, row + 1, if release { 'm' } else { 'M' });
        self.write(s.as_bytes());
    }

    pub fn take_clips(&self) -> Vec<Vec<u8>> {
        std::mem::take(&mut self.parser.lock().unwrap().callbacks_mut().clip)
    }

    // ---------- text ----------

    /// Every line, scrollback first; index `i` is virtual line `i - hist`.
    pub fn all_lines(&self) -> (i64, Vec<String>) {
        let mut p = self.parser.lock().unwrap();
        let (rows, cols) = (self.size.0.max(1) as i64, self.size.1.max(1));
        let keep = p.screen().scrollback();
        let hist = history_len(p.screen_mut());
        let mut out = Vec::with_capacity((hist + rows) as usize);
        let mut l = -hist;
        while l < rows {
            let s = if l < 0 { (-l) as usize } else { 0 };
            p.screen_mut().set_scrollback(s);
            let vis: Vec<String> = p.screen().rows(0, cols).collect();
            let start = (l + s as i64) as usize;
            out.extend(vis.into_iter().skip(start));
            l = -(s as i64) + rows;
        }
        p.screen_mut().set_scrollback(keep);
        (hist, out)
    }

    pub fn scrollback_text(&self) -> String {
        let (_, lines) = self.all_lines();
        let mut s: Vec<&str> = lines.iter().map(|l| l.trim_end()).collect();
        while s.last().is_some_and(|l| l.is_empty()) {
            s.pop();
        }
        s.join("\n") + "\n"
    }

    pub fn scrollback(&self) -> usize {
        self.parser.lock().unwrap().screen().scrollback()
    }

    fn set_view(&self, s: i64) {
        self.parser.lock().unwrap().screen_mut().set_scrollback(s.max(0) as usize);
    }

    // ---------- copy mode ----------

    pub fn enter_copy(&mut self, passive: bool) {
        let (row, col) = self.parser.lock().unwrap().screen().cursor_position();
        let s = self.scrollback() as i64;
        let line = if s > 0 { -s + self.size.0 as i64 - 1 } else { row as i64 };
        self.hints = None;
        self.copy = Some(Copy { line, col, anchor: None, kind: SelKind::Char, passive, search: String::new(), search_back: false, editing: None, matches: vec![], pending_g: false });
    }

    /// Mouse wheel: scrolls the view; in passive mode, reaching the bottom leaves.
    pub fn wheel(&mut self, d: i64) {
        if self.copy.is_none() {
            if d <= 0 {
                return;
            }
            self.enter_copy(true);
        }
        let rows = self.size.0 as i64;
        let s = (self.scrollback() as i64 + d).max(0);
        self.set_view(s);
        let s = self.scrollback() as i64;
        let c = self.copy.as_mut().unwrap();
        c.line = c.line.clamp(-s, rows - 1 - s);
        if s == 0 && c.passive && c.anchor.is_none() {
            self.copy = None;
        }
    }

    fn follow(&self) {
        let Some(c) = &self.copy else { return };
        let rows = self.size.0 as i64;
        let s = self.scrollback() as i64;
        let s = if c.line < -s { -c.line } else if c.line > rows - 1 - s { rows - 1 - c.line } else { s };
        self.set_view(s);
    }

    fn find(&mut self, from: (i64, u16), back: bool, lines: &[String], hist: i64) {
        let Some(c) = self.copy.as_mut() else { return };
        let q = c.editing.as_ref().map(|e| e.0.clone()).unwrap_or_else(|| c.search.clone());
        c.matches.clear();
        if q.is_empty() {
            return;
        }
        let ci = !q.chars().any(char::is_uppercase);
        let qn = if ci { q.to_lowercase() } else { q.clone() };
        for (i, l) in lines.iter().enumerate() {
            let hay = if ci { l.to_lowercase() } else { l.clone() };
            let mut start = 0;
            while let Some(pos) = hay[start..].find(&qn) {
                let b = start + pos;
                let col = hay[..b].chars().count() as u16;
                c.matches.push((i as i64 - hist, col, col + qn.chars().count() as u16));
                start = b + qn.len().max(1);
            }
        }
        let next = if back { c.matches.iter().rev().find(|m| (m.0, m.1) < from) } else { c.matches.iter().find(|m| (m.0, m.1) > from) };
        let wrap = if back { c.matches.last() } else { c.matches.first() };
        if let Some(&(l, col, _)) = next.or(wrap) {
            c.line = l;
            c.col = col;
        }
    }

    fn yank_range(&self, lines: &[String], hist: i64) -> String {
        let c = self.copy.as_ref().unwrap();
        let get = |l: i64| lines.get((l + hist) as usize).cloned().unwrap_or_default();
        let (a, b) = match c.anchor {
            Some(an) => (an.min((c.line, c.col)), an.max((c.line, c.col))),
            None => ((c.line, 0), (c.line, u16::MAX)),
        };
        let kind = if c.anchor.is_none() { SelKind::Line } else { c.kind };
        let (lc, rc) = (c.anchor.map(|x| x.1).unwrap_or(0).min(c.col) as usize, c.anchor.map(|x| x.1).unwrap_or(0).max(c.col) as usize);
        let mut out = vec![];
        for l in a.0..=b.0 {
            let ch: Vec<char> = get(l).chars().collect();
            let (from, to) = match kind {
                SelKind::Line => (0, ch.len()),
                SelKind::Block => (lc.min(ch.len()), (rc + 1).min(ch.len())),
                SelKind::Char => (if l == a.0 { (a.1 as usize).min(ch.len()) } else { 0 }, if l == b.0 { (b.1 as usize + 1).min(ch.len()) } else { ch.len() }),
            };
            out.push(ch[from..to.max(from)].iter().collect::<String>().trim_end().to_string());
        }
        out.join("\n")
    }

    /// The output of the last command at or above the cursor, from OSC 133 marks: from its
    /// `C` (output start) to the next prompt's `A`.
    fn command_output(&self, lines: &[String], hist: i64) -> Option<String> {
        let c = self.copy.as_ref()?;
        let marks: Vec<(i64, char)> = self.parser.lock().unwrap().callbacks().marks.iter().map(|(a, k)| (a - hist, *k)).collect();
        let start = marks.iter().rev().find(|(l, k)| *k == 'C' && *l <= c.line).map(|m| m.0)?;
        let end = marks.iter().find(|(l, k)| *k == 'A' && *l > start).map(|m| m.0).unwrap_or(lines.len() as i64 - hist);
        let mut out: Vec<&str> = (start..end).filter_map(|l| lines.get((l + hist) as usize)).map(|s| s.trim_end()).collect();
        while out.last().is_some_and(|l| l.is_empty()) {
            out.pop();
        }
        Some(out.join("\n"))
    }

    pub fn copy_key(&mut self, k: KeyEvent) -> CopyOut {
        let rows = self.size.0 as i64;
        let cols = self.size.1.max(1);
        let (hist, lines) = self.all_lines();
        let ctrl = k.modifiers.contains(KeyModifiers::CONTROL);
        let Some(c) = self.copy.as_mut() else { return CopyOut::None };

        // typing a search
        if let Some((q, ol, oc)) = c.editing.clone() {
            match k.code {
                KeyCode::Esc => {
                    c.editing = None;
                    c.line = ol;
                    c.col = oc;
                    c.matches.clear();
                }
                KeyCode::Enter => {
                    c.search = q;
                    c.editing = None;
                    if c.matches.is_empty() {
                        let s = c.search.clone();
                        self.follow();
                        return CopyOut::Toast(format!("No match for {s}"));
                    }
                }
                KeyCode::Backspace => {
                    let mut q = q;
                    q.pop();
                    c.editing = Some((q, ol, oc));
                    let back = c.search_back;
                    self.find((ol, oc), back, &lines, hist);
                }
                KeyCode::Char(ch) if !ctrl => {
                    c.editing = Some((format!("{q}{ch}"), ol, oc));
                    let back = c.search_back;
                    self.find((ol, oc), back, &lines, hist);
                }
                _ => {}
            }
            self.follow();
            return CopyOut::None;
        }

        let line_chars = |l: i64| -> Vec<char> { lines.get((l + hist) as usize).map(|s| s.chars().collect()).unwrap_or_default() };
        let last = rows - 1;
        let g = std::mem::take(&mut c.pending_g);
        match k.code {
            KeyCode::Char('q') => {
                self.copy = None;
                self.set_view(0);
                return CopyOut::Exit;
            }
            KeyCode::Esc if c.anchor.is_some() => c.anchor = None,
            KeyCode::Esc => {
                self.copy = None;
                self.set_view(0);
                return CopyOut::Exit;
            }
            KeyCode::Char('u') if ctrl => c.line -= rows / 2,
            KeyCode::Char('d') if ctrl => c.line += rows / 2,
            KeyCode::Char('b') if ctrl => c.line -= rows,
            KeyCode::Char('f') if ctrl => c.line += rows,
            KeyCode::Char('v') if ctrl => {
                c.anchor = Some(c.anchor.unwrap_or((c.line, c.col)));
                c.kind = SelKind::Block;
            }
            KeyCode::PageUp => c.line -= rows,
            KeyCode::PageDown => c.line += rows,
            KeyCode::Char('k') | KeyCode::Up => c.line -= 1,
            KeyCode::Char('j') | KeyCode::Down => c.line += 1,
            KeyCode::Char('h') | KeyCode::Left => c.col = c.col.saturating_sub(1),
            KeyCode::Char('l') | KeyCode::Right => c.col = (c.col + 1).min(cols - 1),
            KeyCode::Char('0') | KeyCode::Home => c.col = 0,
            KeyCode::Char('^') => c.col = line_chars(c.line).iter().position(|ch| !ch.is_whitespace()).unwrap_or(0) as u16,
            KeyCode::Char('$') | KeyCode::End => c.col = line_chars(c.line).len().saturating_sub(1) as u16,
            KeyCode::Char('g') if g => c.line = -hist,
            KeyCode::Char('g') => c.pending_g = true,
            KeyCode::Char('G') => c.line = last,
            KeyCode::Char('H') => c.line = -(self.parser.lock().unwrap().screen().scrollback() as i64),
            KeyCode::Char('M') => c.line = -(self.parser.lock().unwrap().screen().scrollback() as i64) + rows / 2,
            KeyCode::Char('L') => c.line = -(self.parser.lock().unwrap().screen().scrollback() as i64) + rows - 1,
            KeyCode::Char(w @ ('w' | 'W' | 'b' | 'B' | 'e' | 'E')) => {
                let big = w.is_uppercase();
                let (mut l, mut i) = (c.line, c.col as i64);
                let at = |l: i64, i: i64| -> char { line_chars(l).get(i as usize).copied().unwrap_or(' ') };
                let len = |l: i64| line_chars(l).len() as i64;
                let step = |l: &mut i64, i: &mut i64, fwd: bool| -> bool {
                    if fwd {
                        if *i + 1 < len(*l) {
                            *i += 1;
                        } else if *l < last {
                            *l += 1;
                            *i = 0;
                            return true;
                        } else {
                            return false;
                        }
                    } else if *i > 0 {
                        *i -= 1;
                    } else if *l > -hist {
                        *l -= 1;
                        *i = (len(*l) - 1).max(0);
                    } else {
                        return false;
                    }
                    true
                };
                match w.to_ascii_lowercase() {
                    'w' => {
                        let start = class(at(l, i), big);
                        let line0 = l;
                        while step(&mut l, &mut i, true) && class(at(l, i), big) == start && l == line0 {}
                        while class(at(l, i), big) == 0 && step(&mut l, &mut i, true) {}
                    }
                    'e' => {
                        step(&mut l, &mut i, true);
                        while class(at(l, i), big) == 0 && step(&mut l, &mut i, true) {}
                        let cl = class(at(l, i), big);
                        while i + 1 < len(l) && class(at(l, i + 1), big) == cl {
                            i += 1;
                        }
                    }
                    _ => {
                        step(&mut l, &mut i, false);
                        while class(at(l, i), big) == 0 && step(&mut l, &mut i, false) {}
                        let cl = class(at(l, i), big);
                        while i > 0 && class(at(l, i - 1), big) == cl {
                            i -= 1;
                        }
                    }
                }
                c.line = l;
                c.col = i.max(0) as u16;
            }
            KeyCode::Char('v') => {
                c.passive = false;
                if c.anchor.is_some() && c.kind == SelKind::Char {
                    c.anchor = None;
                } else {
                    c.anchor = Some(c.anchor.unwrap_or((c.line, c.col)));
                    c.kind = SelKind::Char;
                }
            }
            KeyCode::Char('V') => {
                c.passive = false;
                if c.anchor.is_some() && c.kind == SelKind::Line {
                    c.anchor = None;
                } else {
                    c.anchor = Some(c.anchor.unwrap_or((c.line, c.col)));
                    c.kind = SelKind::Line;
                }
            }
            KeyCode::Char('o') => {
                if let Some(a) = c.anchor {
                    c.anchor = Some((c.line, c.col));
                    c.line = a.0;
                    c.col = a.1;
                }
            }
            KeyCode::Char('/') | KeyCode::Char('?') => {
                c.passive = false;
                c.search_back = k.code == KeyCode::Char('?');
                c.editing = Some((String::new(), c.line, c.col));
            }
            KeyCode::Char(n @ ('n' | 'N')) => {
                let back = c.search_back != (n == 'N');
                let from = (c.line, c.col);
                self.find(from, back, &lines, hist);
            }
            KeyCode::Char(b @ ('[' | ']')) => {
                let marks: Vec<i64> = self.parser.lock().unwrap().callbacks().marks.iter().filter(|m| m.1 == 'A').map(|m| m.0 - hist).collect();
                if marks.is_empty() {
                    return CopyOut::Toast("No prompt marks: the shell doesn't emit OSC 133 (fish 4 does)".into());
                }
                let c = self.copy.as_mut().unwrap();
                let t = if b == '[' { marks.iter().rev().find(|m| **m < c.line) } else { marks.iter().find(|m| **m > c.line) };
                if let Some(t) = t {
                    c.line = *t;
                    c.col = 0;
                }
            }
            KeyCode::Char('Y') => {
                let out = self.command_output(&lines, hist);
                self.copy = None;
                self.set_view(0);
                return match out {
                    Some(t) => CopyOut::Yank(t, "that command's output"),
                    None => CopyOut::Toast("No prompt marks: the shell doesn't emit OSC 133 (fish 4 does)".into()),
                };
            }
            KeyCode::Char('y') | KeyCode::Enter => {
                let t = self.yank_range(&lines, hist);
                self.copy = None;
                self.set_view(0);
                return CopyOut::Yank(t, "the selection");
            }
            _ if c.passive => {
                self.copy = None;
                self.set_view(0);
                return CopyOut::PassThrough;
            }
            _ => {}
        }
        let c = self.copy.as_mut().unwrap();
        c.line = c.line.clamp(-hist, last);
        self.follow();
        CopyOut::None
    }

    pub fn copy_status(&self) -> Option<String> {
        let c = self.copy.as_ref()?;
        let s = self.scrollback();
        if let Some((q, ..)) = &c.editing {
            return Some(format!(" {}{}▏ {} matches ", if c.search_back { "?" } else { "/" }, q, c.matches.len()));
        }
        if c.passive {
            return Some(format!(" SCROLL ↑{s} · wheel down or q to leave · v select · / search "));
        }
        let sel = match (c.anchor, c.kind) {
            (None, _) => "",
            (_, SelKind::Char) => " VISUAL",
            (_, SelKind::Line) => " V-LINE",
            (_, SelKind::Block) => " V-BLOCK",
        };
        let m = if c.matches.is_empty() {
            String::new()
        } else {
            let i = c.matches.iter().position(|m| m.0 == c.line && m.1 == c.col).map(|i| (i + 1).to_string()).unwrap_or("-".into());
            format!(" · /{} {i}/{}", c.search, c.matches.len())
        };
        Some(format!(" COPY{sel} ↑{s}{m} · v V C-v select · y copy · Y cmd output · [ ] prompts · / search · q "))
    }

    // ---------- quick select ----------

    pub fn start_hints(&mut self) -> usize {
        let re = regex::Regex::new(r#"(?x)
            https?://[^\s<>"'`)\]]+
          | (?:~|\.{1,2})?/?[\w.@+-]+(?:/[\w.@+-]+)+(?::\d+(?::\d+)?)?
          | [\w.-]+\.(?:rs|ts|tsx|js|toml|md|json|py|go|lua|fish|sh|ya?ml):\d+(?::\d+)?
          | \b[0-9a-f]{7,40}\b
          | \b\d{1,3}(?:\.\d{1,3}){3}(?::\d+)?\b
        "#)
        .unwrap();
        let p = self.parser.lock().unwrap();
        let rows: Vec<String> = p.screen().rows(0, self.size.1.max(1)).collect();
        drop(p);
        let mut found = vec![];
        for (r, line) in rows.iter().enumerate().rev() {
            for m in re.find_iter(line) {
                let col = line[..m.start()].chars().count() as u16;
                let text = m.as_str().trim_end_matches(['.', ',', ':', ';']).to_string();
                if text.len() >= 4 && !found.iter().any(|(_, _, t): &(u16, u16, String)| *t == text) {
                    found.push((r as u16, col, text));
                }
            }
        }
        const A: &[u8] = b"asdfjklghqwertyuiopzxcvbnm";
        let two = found.len() > A.len();
        let items: Vec<_> = found.into_iter().enumerate().map(|(i, (r, c, t))| (r, c, t, if two { format!("{}{}", A[i / A.len() % A.len()] as char, A[i % A.len()] as char) } else { (A[i] as char).to_string() })).collect();
        let n = items.len();
        self.copy = None;
        self.hints = (n > 0).then_some(Hints { items, typed: String::new() });
        n
    }

    /// Returns (text, paste) once a label is complete; uppercase pastes into the program.
    pub fn hint_key(&mut self, k: KeyEvent) -> Option<(String, bool)> {
        let h = self.hints.as_mut()?;
        match k.code {
            KeyCode::Char(c) if c.is_ascii_alphabetic() => {
                h.typed.push(c.to_ascii_lowercase());
                let upper = c.is_ascii_uppercase();
                if let Some((.., t, _)) = h.items.iter().find(|i| i.3 == h.typed) {
                    let t = t.clone();
                    self.hints = None;
                    return Some((t, upper));
                }
                if !h.items.iter().any(|i| i.3.starts_with(&h.typed)) {
                    self.hints = None;
                }
            }
            _ => self.hints = None,
        }
        None
    }

    // ---------- mouse selection ----------

    pub fn select_word(&mut self, row: u16, col: u16, whole_line: bool) -> Option<String> {
        let p = self.parser.lock().unwrap();
        let line: Vec<char> = p.screen().rows(0, self.size.1.max(1)).nth(row as usize).unwrap_or_default().chars().collect();
        drop(p);
        let (a, b) = if whole_line {
            (0, line.len().saturating_sub(1))
        } else {
            let i = (col as usize).min(line.len().saturating_sub(1));
            let cl = class(*line.get(i)?, true);
            if cl == 0 {
                return None;
            }
            let mut a = i;
            while a > 0 && class(line[a - 1], true) == cl {
                a -= 1;
            }
            let mut b = i;
            while b + 1 < line.len() && class(line[b + 1], true) == cl {
                b += 1;
            }
            (a, b)
        };
        self.sel = Some(((row, a as u16), (row, b as u16)));
        Some(line[a..=b.min(line.len().saturating_sub(1)).max(a)].iter().collect::<String>().trim_end().to_string())
    }

    pub fn selection_text(&self) -> Option<String> {
        let (a, b) = self.sel?;
        let (a, b) = (a.min(b), a.max(b));
        let p = self.parser.lock().unwrap();
        Some(p.screen().contents_between(a.0, a.1, b.0, b.1 + 1))
    }

    // ---------- drawing ----------

    /// Draws the screen into `area`; returns where the cursor goes if it should show.
    pub fn render(&mut self, buf: &mut Buffer, area: Rect) -> Option<(u16, u16)> {
        if !self.spawned() {
            self.spawn(area.height, area.width);
        }
        self.resize(area.height, area.width);
        if let Some(e) = &self.error {
            buf.set_string(area.x, area.y, e, Style::new().fg(Color::Red));
            return None;
        }
        let p = self.parser.lock().unwrap();
        let screen = p.screen();
        let s = screen.scrollback() as i64;
        let sel = self.sel.map(|(a, b)| (a.min(b), a.max(b)));
        let copy = self.copy.as_ref();
        let csel = copy.and_then(|c| c.anchor.map(|an| (an.min((c.line, c.col)), an.max((c.line, c.col)), c.kind, an.1.min(c.col), an.1.max(c.col))));
        let (top, bot) = (-s, -s + area.height as i64);
        let matches: Vec<&(i64, u16, u16)> = copy.map(|c| c.matches.iter().filter(|m| m.0 >= top && m.0 < bot).collect()).unwrap_or_default();
        for row in 0..area.height {
            let vline = row as i64 - s;
            let mut col = 0;
            while col < area.width {
                let (x, y) = (area.x + col, area.y + row);
                let Some(cell) = screen.cell(row, col) else { break };
                if cell.is_wide_continuation() {
                    col += 1;
                    continue;
                }
                let mut st = Style::new().fg(conv(cell.fgcolor())).bg(conv(cell.bgcolor()));
                let mut m = Modifier::empty();
                for (on, md) in [(cell.bold(), Modifier::BOLD), (cell.dim(), Modifier::DIM), (cell.italic(), Modifier::ITALIC), (cell.underline(), Modifier::UNDERLINED), (cell.inverse(), Modifier::REVERSED)] {
                    if on {
                        m |= md;
                    }
                }
                if let Some(mt) = matches.iter().find(|mt| mt.0 == vline && col >= mt.1 && col < mt.2) {
                    let cur = copy.is_some_and(|c| c.line == mt.0 && c.col == mt.1);
                    st = st.bg(if cur { CUR_MATCH_BG } else { MATCH_BG }).fg(Color::Black);
                }
                let in_mouse = sel.is_some_and(|(a, b)| (row, col) >= a && (row, col) <= b);
                let in_copy = csel.is_some_and(|(a, b, kind, lc, rc)| match kind {
                    SelKind::Line => vline >= a.0 && vline <= b.0,
                    SelKind::Block => vline >= a.0 && vline <= b.0 && col >= lc && col <= rc,
                    SelKind::Char => (vline, col) >= a && (vline, col) <= b,
                });
                if in_mouse || in_copy {
                    st = st.bg(SEL_BG).fg(Color::White);
                }
                if copy.is_some_and(|c| !c.passive && c.line == vline && c.col == col) {
                    st = st.bg(Color::White).fg(Color::Black);
                }
                let sym = if cell.has_contents() { cell.contents() } else { " " };
                if let Some(c) = buf.cell_mut((x, y)) {
                    c.set_symbol(sym).set_style(st.add_modifier(m));
                }
                col += if cell.is_wide() { 2 } else { 1 };
            }
        }
        if let Some(h) = &self.hints {
            for (r, c, t, label) in &h.items {
                if !label.starts_with(&h.typed) {
                    continue;
                }
                let n = t.chars().count() as u16;
                for i in 0..n.min(area.width.saturating_sub(*c)) {
                    if let Some(cell) = buf.cell_mut((area.x + c + i, area.y + r)) {
                        cell.set_style(Style::new().fg(Color::LightCyan).add_modifier(Modifier::UNDERLINED));
                    }
                }
                buf.set_string(area.x + c, area.y + r, label, Style::new().fg(Color::Black).bg(Color::Yellow).add_modifier(Modifier::BOLD));
            }
        }
        if self.copy.is_some() || self.hints.is_some() || s > 0 || screen.hide_cursor() {
            return None;
        }
        let (r, c) = screen.cursor_position();
        Some((area.x + c, area.y + r))
    }
}

impl Drop for Term {
    fn drop(&mut self) {
        self.kill();
    }
}

fn conv(c: vt100::Color) -> Color {
    match c {
        vt100::Color::Default => Color::Reset,
        vt100::Color::Idx(i) => Color::Indexed(i),
        vt100::Color::Rgb(r, g, b) => Color::Rgb(r, g, b),
    }
}

/// Key to the bytes an xterm sends.
pub fn encode(k: KeyEvent, app_cursor: bool) -> Vec<u8> {
    let alt = k.modifiers.contains(KeyModifiers::ALT);
    let ctrl = k.modifiers.contains(KeyModifiers::CONTROL);
    let shift = k.modifiers.contains(KeyModifiers::SHIFT);
    let modn = 1 + u8::from(shift) + 2 * u8::from(alt) + 4 * u8::from(ctrl);
    let csi = |fin: char| -> Vec<u8> {
        if modn > 1 {
            format!("\x1b[1;{modn}{fin}").into_bytes()
        } else if app_cursor {
            format!("\x1bO{fin}").into_bytes()
        } else {
            format!("\x1b[{fin}").into_bytes()
        }
    };
    let tilde = |n: u8| -> Vec<u8> { if modn > 1 { format!("\x1b[{n};{modn}~").into_bytes() } else { format!("\x1b[{n}~").into_bytes() } };
    let mut out = match k.code {
        KeyCode::Char(c) if ctrl => {
            let b = match c.to_ascii_lowercase() {
                ' ' | '@' | '2' => 0,
                c @ 'a'..='z' => c as u8 - b'a' + 1,
                '[' | '3' => 27,
                '\\' | '4' => 28,
                ']' | '5' => 29,
                '^' | '6' => 30,
                '_' | '-' | '7' => 31,
                '8' | '?' => 127,
                c => c as u8,
            };
            vec![b]
        }
        KeyCode::Char(c) => c.to_string().into_bytes(),
        KeyCode::Enter => vec![b'\r'],
        KeyCode::Tab => vec![b'\t'],
        KeyCode::BackTab => b"\x1b[Z".to_vec(),
        KeyCode::Backspace => vec![if ctrl { 8 } else { 127 }],
        KeyCode::Esc => vec![27],
        KeyCode::Up => return csi('A'),
        KeyCode::Down => return csi('B'),
        KeyCode::Right => return csi('C'),
        KeyCode::Left => return csi('D'),
        KeyCode::Home => return csi('H'),
        KeyCode::End => return csi('F'),
        KeyCode::Insert => return tilde(2),
        KeyCode::Delete => return tilde(3),
        KeyCode::PageUp => return tilde(5),
        KeyCode::PageDown => return tilde(6),
        KeyCode::F(n @ 1..=4) => return if modn > 1 { format!("\x1b[1;{modn}{}", (b'P' + n - 1) as char).into_bytes() } else { format!("\x1bO{}", (b'P' + n - 1) as char).into_bytes() },
        KeyCode::F(n) => return tilde([15, 17, 18, 19, 20, 21, 23, 24].get((n as usize).saturating_sub(5)).copied().unwrap_or(24)),
        _ => vec![],
    };
    if alt {
        out.insert(0, 27);
    }
    out
}

/// OSC 52 to the outer terminal, which owns the system clipboard.
pub fn osc52(text: &str) {
    let mut out = std::io::stdout();
    let _ = write!(out, "\x1b]52;c;{}\x07", b64(text.as_bytes()));
    let _ = out.flush();
}

pub fn osc52_raw(b64data: &[u8]) {
    let mut out = std::io::stdout();
    let _ = out.write_all(b"\x1b]52;c;");
    let _ = out.write_all(b64data);
    let _ = out.write_all(b"\x07");
    let _ = out.flush();
}

fn b64(data: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut s = String::new();
    for ch in data.chunks(3) {
        let n = (ch[0] as u32) << 16 | (*ch.get(1).unwrap_or(&0) as u32) << 8 | *ch.get(2).unwrap_or(&0) as u32;
        for i in 0..4 {
            if i <= ch.len() {
                s.push(T[(n >> (18 - 6 * i) & 63) as usize] as char);
            } else {
                s.push('=');
            }
        }
    }
    s
}
