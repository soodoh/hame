//! PROTOTYPE: a Terminal that hame draws itself (soodoh/hame#53).
//!
//! In real hame the PTY and the screen state live in the Terminal's holder (ADR 0007), which
//! keeps libghostty-vt and hands a View a snapshot plus the byte stream. Here the prototype owns
//! the PTY and `vt100` stands in for libghostty-vt. Everything dies when the prototype quits.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use portable_pty::{native_pty_system, Child, CommandBuilder, MasterPty, PtySize};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use std::io::{Read, Write};
use std::num::NonZeroU16;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

/// Answers the queries a shell sends at startup (fish 4 waits on DA1), and collects the
/// window title and OSC 52 copies.
#[derive(Default)]
pub struct Cb {
    pub replies: Vec<u8>,
    pub title: Option<String>,
    pub clip: Vec<Vec<u8>>,
}

impl vt100::Callbacks for Cb {
    fn set_window_title(&mut self, _: &mut vt100::Screen, title: &[u8]) {
        self.title = Some(String::from_utf8_lossy(title).into_owned());
    }
    fn copy_to_clipboard(&mut self, _: &mut vt100::Screen, _ty: &[u8], data: &[u8]) {
        self.clip.push(data.to_vec());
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
}

/// Copy mode. Lines are "virtual": 0 is the top of the live screen, negative is scrollback.
pub struct Copy {
    pub line: i64,
    pub col: u16,
    pub anchor: Option<(i64, u16, bool)>,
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
    /// Mouse selection on the visible screen: (row, col) start and end.
    pub sel: Option<((u16, u16), (u16, u16))>,
    pub error: Option<String>,
}

fn nz(n: u16) -> NonZeroU16 {
    NonZeroU16::new(n.max(1)).unwrap()
}

impl Term {
    pub fn new(spec: Spec) -> Self {
        Term { spec, parser: Arc::new(Mutex::new(vt100::Parser::new_with_callbacks(nz(24), nz(80), 10_000, Cb::default()))), master: None, writer: None, child: None, exited: Arc::new(AtomicBool::new(false)), size: (0, 0), copy: None, sel: None, error: None }
    }

    pub fn spawned(&self) -> bool {
        self.master.is_some() || self.error.is_some()
    }

    pub fn title(&self) -> String {
        let t = self.parser.lock().unwrap().callbacks().title.clone().filter(|t| !t.trim().is_empty());
        t.unwrap_or_else(|| self.spec.title.clone())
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
        cmd.env("HAME_ENV", &self.spec.env);
        // What real stead does for every PTY it launches: no multiplexer env leaks in.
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
        {
            let mut p = self.parser.lock().unwrap();
            p.set_size(nz(rows), nz(cols));
        }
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
        let b = encode(k, app_cursor);
        self.write(&b);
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

    // ---------- scrollback and copy mode ----------

    pub fn scrollback(&self) -> usize {
        self.parser.lock().unwrap().screen().scrollback()
    }

    pub fn scroll_by(&mut self, d: i64) {
        let mut p = self.parser.lock().unwrap();
        let s = p.screen().scrollback() as i64;
        p.screen_mut().set_scrollback((s + d).max(0) as usize);
    }

    fn history_len(p: &mut vt100::Parser<Cb>) -> i64 {
        let s = p.screen().scrollback();
        p.screen_mut().set_scrollback(usize::MAX);
        let n = p.screen().scrollback();
        p.screen_mut().set_scrollback(s);
        n as i64
    }

    pub fn enter_copy(&mut self) {
        let (row, col) = self.parser.lock().unwrap().screen().cursor_position();
        let s = self.scrollback() as i64;
        let line = if s > 0 { -s + self.size.0 as i64 / 2 } else { row as i64 };
        self.copy = Some(Copy { line, col, anchor: None });
    }

    /// Returns text to copy when the key yanks.
    pub fn copy_key(&mut self, k: KeyEvent) -> Option<String> {
        let rows = self.size.0 as i64;
        let cols = self.size.1;
        let hist = Self::history_len(&mut self.parser.lock().unwrap());
        let c = self.copy.as_mut()?;
        let ctrl = k.modifiers.contains(KeyModifiers::CONTROL);
        match k.code {
            KeyCode::Esc | KeyCode::Char('q') => {
                self.copy = None;
                self.parser.lock().unwrap().screen_mut().set_scrollback(0);
                return None;
            }
            KeyCode::Char('u') if ctrl => c.line -= rows / 2,
            KeyCode::Char('d') if ctrl => c.line += rows / 2,
            KeyCode::Char('b') if ctrl => c.line -= rows,
            KeyCode::Char('f') if ctrl => c.line += rows,
            KeyCode::PageUp => c.line -= rows,
            KeyCode::PageDown => c.line += rows,
            KeyCode::Char('k') | KeyCode::Up => c.line -= 1,
            KeyCode::Char('j') | KeyCode::Down => c.line += 1,
            KeyCode::Char('h') | KeyCode::Left => c.col = c.col.saturating_sub(1),
            KeyCode::Char('l') | KeyCode::Right => c.col = (c.col + 1).min(cols.saturating_sub(1)),
            KeyCode::Char('0') | KeyCode::Home => c.col = 0,
            KeyCode::Char('$') | KeyCode::End => c.col = cols.saturating_sub(1),
            KeyCode::Char('g') => c.line = -hist,
            KeyCode::Char('G') => c.line = rows - 1,
            KeyCode::Char('v') => c.anchor = if c.anchor.is_some() { None } else { Some((c.line, c.col, false)) },
            KeyCode::Char('V') => c.anchor = if c.anchor.is_some() { None } else { Some((c.line, 0, true)) },
            KeyCode::Char('y') | KeyCode::Enter => {
                let (a, b, linewise) = match c.anchor {
                    Some((l, col, lw)) => ((l, col).min((c.line, c.col)), (l, col).max((c.line, c.col)), lw),
                    None => ((c.line, 0), (c.line, cols), true),
                };
                let text = self.text_between(a, b, linewise);
                self.copy = None;
                self.parser.lock().unwrap().screen_mut().set_scrollback(0);
                return Some(text);
            }
            _ => {}
        }
        c.line = c.line.clamp(-hist, rows - 1);
        // keep the cursor line visible: the screen shows virtual lines [-s, rows-1-s]
        let mut p = self.parser.lock().unwrap();
        let s = p.screen().scrollback() as i64;
        let s = if c.line < -s { -c.line } else if c.line > rows - 1 - s { (rows - 1 - c.line).max(0) } else { s };
        p.screen_mut().set_scrollback(s as usize);
        None
    }

    fn line_text(p: &mut vt100::Parser<Cb>, line: i64, cols: u16) -> String {
        let s = if line < 0 { (-line) as usize } else { 0 };
        p.screen_mut().set_scrollback(s);
        let r = (line + s as i64) as usize;
        p.screen().rows(0, cols).nth(r).unwrap_or_default()
    }

    fn text_between(&self, a: (i64, u16), b: (i64, u16), linewise: bool) -> String {
        let cols = self.size.1;
        let mut p = self.parser.lock().unwrap();
        let keep = p.screen().scrollback();
        let mut out = vec![];
        for line in a.0..=b.0 {
            let t = Self::line_text(&mut p, line, cols);
            let chars: Vec<char> = t.chars().collect();
            let (from, to) = if linewise {
                (0, chars.len())
            } else {
                let from = if line == a.0 { a.1 as usize } else { 0 };
                let to = if line == b.0 { (b.1 as usize + 1).min(chars.len()) } else { chars.len() };
                (from.min(chars.len()), to.max(from.min(chars.len())))
            };
            out.push(chars[from..to].iter().collect::<String>().trim_end().to_string());
        }
        p.screen_mut().set_scrollback(keep);
        out.join("\n")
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
        let copy_sel = self.copy.as_ref().map(|c| {
            let (l, col, lw) = c.anchor.unwrap_or((c.line, c.col, false));
            let (a, b) = ((l, col).min((c.line, c.col)), (l, col).max((c.line, c.col)));
            (a, b, lw, c.anchor.is_some(), c.line, c.col)
        });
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
                if cell.bold() {
                    m |= Modifier::BOLD;
                }
                if cell.dim() {
                    m |= Modifier::DIM;
                }
                if cell.italic() {
                    m |= Modifier::ITALIC;
                }
                if cell.underline() {
                    m |= Modifier::UNDERLINED;
                }
                if cell.inverse() {
                    m |= Modifier::REVERSED;
                }
                let in_mouse_sel = sel.is_some_and(|(a, b)| (row, col) >= a && (row, col) <= b);
                let in_copy_sel = copy_sel.is_some_and(|(a, b, lw, on, _, _)| on && if lw { vline >= a.0 && vline <= b.0 } else { (vline, col) >= a && (vline, col) <= b });
                if in_mouse_sel || in_copy_sel {
                    st = st.bg(Color::Rgb(60, 80, 140)).fg(Color::White);
                }
                if copy_sel.is_some_and(|(.., l, c)| l == vline && c == col) {
                    st = st.bg(Color::Yellow).fg(Color::Black);
                }
                let sym = if cell.has_contents() { cell.contents() } else { " " };
                if let Some(c) = buf.cell_mut((x, y)) {
                    c.set_symbol(sym).set_style(st.add_modifier(m));
                }
                col += if cell.is_wide() { 2 } else { 1 };
            }
        }
        if s > 0 {
            let tag = format!(" [{s}/{}] ", if self.copy.is_some() { "copy" } else { "scroll" });
            let x = area.x + area.width.saturating_sub(tag.len() as u16);
            buf.set_string(x, area.y, tag, Style::new().fg(Color::Black).bg(Color::Yellow));
        }
        if self.copy.is_some() || s > 0 || screen.hide_cursor() {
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
    if alt && !matches!(k.code, KeyCode::Up | KeyCode::Down | KeyCode::Left | KeyCode::Right) {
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
