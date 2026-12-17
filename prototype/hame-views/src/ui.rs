//! PROTOTYPE rendering. Object bodies are shared; each layout owns its shell.

use crate::data::*;
use crate::keymap::{Ctx, DEFS};
use crate::{App, Entry, Mux, Obj, PickerKind, Target, View, VARIANTS};
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style, Stylize};
use ratatui::text::{Line, Span, Text};
use ratatui::widgets::{Block, BorderType, Borders, Cell, Clear, Paragraph, Row, Table, Tabs};
use ratatui::Frame;

const DIM: Color = Color::DarkGray;
const ACCENT: Color = Color::Cyan;
const SEL: Color = Color::Rgb(50, 50, 80);
const PANEL: Color = Color::Rgb(22, 22, 26);
pub const NARROW: u16 = 80;
pub const PHONE_W: u16 = 46;

/// Width the focused View gets, so key handling knows whether sheets replace columns.
pub fn focused_width(app: &App, term_w: u16) -> u16 {
    let w = if app.phone { PHONE_W } else { term_w };
    match app.mux {
        Mux::None => w,
        Mux::Herdr => w.saturating_sub(24) / app.panes.len() as u16,
        Mux::Tmux => w / app.panes.len() as u16,
    }
}

pub fn draw(f: &mut Frame, app: &App) {
    let [main, toast, bar] = Layout::vertical([Constraint::Fill(1), Constraint::Length(1), Constraint::Length(1)]).areas(f.area());
    let main = if app.phone {
        let w = PHONE_W + 2;
        let r = Rect { x: main.x + main.width.saturating_sub(w) / 2, y: main.y, width: w.min(main.width), height: main.height };
        let b = Block::bordered().border_type(BorderType::Rounded).border_style(Style::new().fg(Color::Gray)).title(" phone width · 46 cols ".fg(Color::Gray));
        let inner = b.inner(r);
        f.render_widget(b, r);
        inner
    } else {
        main
    };
    match app.mux {
        Mux::None => draw_view(f, main, app, &app.panes[0], true),
        Mux::Herdr => draw_herdr(f, main, app),
        Mux::Tmux => draw_tmux(f, main, app),
    }
    let mut tl = vec![];
    if !app.pending.is_empty() {
        tl.push(format!(" {} … ", crate::keymap::show_seq(&app.pending)).fg(Color::Black).bg(Color::Yellow));
    }
    if let Some(t) = &app.toast {
        tl.push(" ▸ ".fg(Color::Yellow));
        tl.push(Span::raw(t.clone()).fg(Color::Yellow));
    }
    f.render_widget(Line::from(tl), toast);
    let mux = match app.mux {
        Mux::None => "none",
        Mux::Herdr => "herdr",
        Mux::Tmux => "tmux",
    };
    let bar_line = Line::from(vec![
        " PROTOTYPE ".bold().fg(Color::Black).bg(Color::Yellow),
        format!(" F2 {} ", VARIANTS[app.variant]).fg(Color::Black).bg(Color::White),
        format!(" F3 mux: {mux} ").fg(Color::Black).bg(Color::Gray),
        format!(" F5 keys: {:?} ", app.keys.preset).fg(Color::Black).bg(Color::Gray),
        format!(" F6 phone: {} ", if app.phone { "on" } else { "off" }).fg(Color::Black).bg(Color::DarkGray),
        format!(" ? or F1 help · {} quit ", app.keys.keys_for(Ctx::Global, "quit")).fg(Color::Black).bg(Color::DarkGray),
    ]);
    f.render_widget(bar_line, bar);
}

// ---------------- multiplexer chrome (fake) ----------------

fn split_panes(area: Rect, n: usize) -> Vec<Rect> {
    let cs: Vec<Constraint> = (0..n).map(|_| Constraint::Fill(1)).collect();
    Layout::horizontal(cs).split(area).to_vec()
}

fn pane_report(app: &App, v: &View) -> (String, Color) {
    match &v.obj {
        Obj::Thread(id) => {
            let t = app.thread(*id);
            let (state, c) = match t.status {
                Status::Working => ("working", Color::Yellow),
                Status::NeedsYou => ("blocked", Color::Magenta),
                Status::Failed => ("blocked", Color::Red),
                _ => ("done", Color::Green),
            };
            (format!("{} {state}", t.harness.tag().0), c)
        }
        Obj::External(_, k) if k == "takeover" => ("claude working".into(), Color::Yellow),
        Obj::Terminal(_) => ("shell".into(), DIM),
        _ => ("hame".into(), ACCENT),
    }
}

fn draw_herdr(f: &mut Frame, area: Rect, app: &App) {
    let [side, rest] = Layout::horizontal([Constraint::Length(if app.phone { 0 } else { 24 }), Constraint::Fill(1)]).areas(area);
    let [panes, status] = Layout::vertical([Constraint::Fill(1), Constraint::Length(1)]).areas(rest);
    let mut lines = vec![Line::from(" herdr".bold().fg(Color::LightGreen)), Line::from(" ▾ ws hame".fg(Color::White)), Line::from("   tab 1".fg(DIM))];
    for (i, v) in app.panes.iter().enumerate() {
        let (rep, c) = pane_report(app, v);
        let mark = if i == app.focus { "▶" } else { " " };
        lines.push(Line::from(vec![format!("   {mark}{} ", i + 1).fg(Color::White), "● ".fg(c), rep.fg(c)]));
        lines.push(Line::from(format!("      {}", trunc(&app.obj_title(&v.obj), 16)).fg(DIM)));
    }
    lines.push(Line::from(""));
    lines.push(Line::from(" plugin: hame".fg(Color::LightGreen)));
    for a in ["  Project home", "  New thread", "  Thread picker", "  Restore open items"] {
        lines.push(Line::from(a.fg(DIM)));
    }
    f.render_widget(Paragraph::new(lines).block(Block::new().borders(Borders::RIGHT).border_style(Style::new().fg(DIM))), side);
    for (i, (r, v)) in split_panes(panes, app.panes.len()).into_iter().zip(&app.panes).enumerate() {
        let focused = i == app.focus;
        let b = Block::bordered().border_type(BorderType::Rounded).border_style(Style::new().fg(if focused { Color::LightGreen } else { DIM }));
        let inner = b.inner(r);
        f.render_widget(b, r);
        draw_view(f, inner, app, v, focused);
    }
    f.render_widget(Line::from(" herdr · ws hame · tab 1/1".fg(Color::Black).bg(Color::LightGreen)), status);
}

fn draw_tmux(f: &mut Frame, area: Rect, app: &App) {
    let [panes, status] = Layout::vertical([Constraint::Fill(1), Constraint::Length(1)]).areas(area);
    for (i, (r, v)) in split_panes(panes, app.panes.len()).into_iter().zip(&app.panes).enumerate() {
        let focused = i == app.focus;
        let b = Block::new()
            .borders(if i + 1 < app.panes.len() { Borders::TOP | Borders::RIGHT } else { Borders::TOP })
            .border_style(Style::new().fg(if focused { Color::Green } else { DIM }))
            .title(format!(" {i}: @hame_object ").fg(if focused { Color::Green } else { DIM }));
        let inner = b.inner(r);
        f.render_widget(b, r);
        draw_view(f, inner, app, v, focused);
    }
    f.render_widget(Line::from(" [hame] 0:hame* 1:zsh-".fg(Color::Black).bg(Color::Green)).bg(Color::Green), status);
}

// ---------------- one View ----------------

fn draw_view(f: &mut Frame, area: Rect, app: &App, v: &View, focused: bool) {
    if app.is_t() {
        shell_t(f, area, app, v, focused);
    } else {
        shell_a(f, area, app, v, focused);
    }
    if focused {
        if let Some(p) = &v.picker {
            draw_picker(f, area, app, p);
        }
        if v.help {
            draw_help(f, area, app, v);
        }
    }
}

fn narrow(area: Rect) -> bool {
    area.width < NARROW
}

fn obj_kind(o: &Obj) -> &'static str {
    match o {
        Obj::Home => "Home",
        Obj::Thread(_) => "Thread",
        Obj::Subagent(..) => "Subagent",
        Obj::Terminal(_) => "Terminal",
        Obj::Inbox => "Needs you",
        Obj::Settings => "Settings",
        Obj::Diff(_) => "Diff",
        Obj::External(..) => "External",
    }
}

fn breadcrumb(app: &App, v: &View, area: Rect) -> Line<'static> {
    let env = match &v.obj {
        Obj::Thread(id) => app.thread(*id).env,
        _ => "devbox",
    };
    if narrow(area) {
        let back = if v.back.is_empty() { "  ".to_string() } else { "‹ ".to_string() };
        let mut spans = vec![back.fg(ACCENT).bold(), trunc(&app.obj_title(&v.obj), area.width.saturating_sub(12) as usize).bold()];
        spans.push(format!(" {env}").fg(DIM));
        return Line::from(spans);
    }
    let mut spans = vec![format!(" {env} ").fg(Color::Black).bg(ACCENT), " hame ".fg(Color::Black).bg(Color::Gray), " ".into()];
    spans.push(format!("{}: ", obj_kind(&v.obj)).fg(DIM));
    spans.push(app.obj_title(&v.obj).bold());
    if !v.back.is_empty() {
        spans.push(format!("   ‹ {} ({})", app.keys.keys_for(Ctx::List, "back").split(" / ").next().unwrap_or("Esc"), v.back.len()).fg(DIM));
    }
    Line::from(spans)
}

/// The footer: the mode, then the most useful bindings for this context, from the live keymap.
fn hints(app: &App, area: Rect, focused: bool) -> Line<'static> {
    let mut spans: Vec<Span> = vec![];
    if !focused {
        return Line::from("");
    }
    {
        if let Some(m) = app.mode_label() {
            let c = if m == "INSERT" { Color::Green } else { Color::Blue };
            spans.push(format!(" {m} ").fg(Color::Black).bg(c).bold());
            spans.push(" ".into());
        }
    }
    let ctx = app.chain()[0];
    let budget = area.width as usize;
    let mut used: usize = spans.iter().map(|s| s.width()).sum::<usize>() + 10;
    let help = app.keys.keys_for(Ctx::Global, "help").split(" / ").next().unwrap_or("?").to_string();
    let tail = format!("{help} all keys");
    for d in DEFS.iter().filter(|d| d.ctx == ctx) {
        let k = app.keys.keys_for(ctx, d.id);
        let Some(k) = k.split(" / ").next().filter(|k| !k.is_empty()) else { continue };
        let item = format!("{k} {}", short(d.desc));
        if used + item.len() + 3 + tail.len() > budget {
            break;
        }
        used += item.len() + 3;
        spans.push(k.to_string().fg(ACCENT));
        spans.push(format!(" {} · ", short(d.desc)).fg(DIM));
    }
    spans.push(help.fg(Color::Yellow));
    spans.push(" all keys".fg(DIM));
    Line::from(spans)
}

fn short(desc: &str) -> String {
    let d = desc.split('(').next().unwrap_or(desc);
    d.rsplit(':').next().unwrap_or(d).trim().to_lowercase()
}

fn shell_a(f: &mut Frame, area: Rect, app: &App, v: &View, focused: bool) {
    let [top, body, foot] = Layout::vertical([Constraint::Length(1), Constraint::Fill(1), Constraint::Length(1)]).areas(area);
    f.render_widget(breadcrumb(app, v, area), top);
    body_for(f, body, app, v);
    f.render_widget(hints(app, area, focused), foot);
}

// ---------------- variant T: a TUI take on T3 ----------------

fn shell_t(f: &mut Frame, area: Rect, app: &App, v: &View, focused: bool) {
    let nar = narrow(area);
    let [content, foot] = Layout::vertical([Constraint::Fill(1), Constraint::Length(1)]).areas(area);
    f.render_widget(hints(app, area, focused), foot);
    if nar {
        // Phone / narrow: one surface at a time. The sidebar and right panel become sheets.
        if v.side_focus {
            sidebar_t(f, content, app, v, true);
        } else if app.t_diff && matches!(v.obj, Obj::Thread(_)) {
            right_panel_t(f, content, app, v, true);
        } else {
            main_t(f, content, app, v, true);
        }
        return;
    }
    let show_side = app.t_sidebar;
    let show_panel = app.t_diff && matches!(v.obj, Obj::Thread(_)) && content.width >= 120;
    let [side, main, panel] = Layout::horizontal([
        Constraint::Length(if show_side { 32 } else { 0 }),
        Constraint::Fill(1),
        Constraint::Percentage(if show_panel { 40 } else { 0 }),
    ])
    .areas(content);
    if show_side {
        sidebar_t(f, side, app, v, false);
    }
    main_t(f, main, app, v, false);
    if show_panel {
        right_panel_t(f, panel, app, v, false);
    } else if app.t_diff && matches!(v.obj, Obj::Thread(_)) {
        // Not enough room for a column: a sheet over the right of the main area, like T3 ≤ 980px.
        let w = (main.width * 3 / 5).max(40).min(main.width);
        let r = Rect { x: main.x + main.width - w, y: main.y, width: w, height: main.height };
        f.render_widget(Clear, r);
        right_panel_t(f, r, app, v, false);
    }
}

fn sidebar_t(f: &mut Frame, area: Rect, app: &App, v: &View, sheet: bool) {
    f.render_widget(Block::new().bg(PANEL), area);
    let b = Block::new().borders(if sheet { Borders::NONE } else { Borders::RIGHT }).border_style(Style::new().fg(if v.side_focus { ACCENT } else { DIM })).bg(PANEL);
    let inner = b.inner(area);
    f.render_widget(b, area);
    let entries = app.sidebar_entries();
    let w = inner.width as usize;
    let mut lines: Vec<Line> = vec![Line::from(vec![" hame ".bold().fg(Color::White), " ◉ devbox ▾ ".fg(Color::Black).bg(Color::Gray), if sheet { "   ✕".fg(DIM) } else { "".into() }]), Line::from("")];
    let mut bottom: Vec<Line> = vec![];
    let mut last = "";
    for (i, e) in entries.iter().enumerate() {
        let selected = v.side_focus && i == v.side_sel;
        let current = matches!(&e.target, Target::Obj(o) if *o == v.obj);
        let bg = if selected { SEL } else if current { Color::Rgb(40, 40, 48) } else { PANEL };
        if e.section == "bottom" {
            bottom.push(Line::from(vec![format!(" {} ", e.glyph.0).fg(e.glyph.1), e.title.clone().fg(Color::Gray)]).bg(bg));
            continue;
        }
        if e.section != last && e.section != "top" {
            lines.push(Line::from(""));
            let n = entries.iter().filter(|x| x.section == e.section && x.kind == "thread").count();
            lines.push(Line::from(vec![format!(" {} ", e.section).fg(DIM).bold(), format!("{n}").fg(DIM), if matches!(e.section, "Working" | "Settled") { " ▾".fg(DIM) } else { "".into() }]));
        }
        last = e.section;
        match e.kind {
            "thread" => {
                let Target::Obj(Obj::Thread(id)) = e.target else { continue };
                let t = app.thread(id);
                let (word, c) = status_word(t.status);
                let right = format!("{word} {}", t.age);
                let proj = "hame";
                lines.push(Line::from(vec![format!(" {proj}").fg(DIM), " ".repeat(w.saturating_sub(proj.len() + right.chars().count() + 3)).into(), format!("{} ", e.glyph.0).fg(c), right.fg(c)]).bg(bg));
                lines.push(Line::from(format!(" {}", trunc(t.title, w.saturating_sub(2)))).fg(if current { Color::White } else { Color::Gray }).bold().bg(bg));
                let mut badges = vec![format!(" {}", t.env).fg(DIM)];
                let mut right_b: Vec<Span> = vec![];
                if id == 1 {
                    right_b.extend(["▣1 ".fg(DIM), "◇2 ".fg(DIM), "#57 ".fg(Color::Green)]);
                }
                if id == 3 {
                    right_b.push("▣✗ ".fg(Color::Red));
                }
                let (hn, hc) = t.harness.tag();
                right_b.push(hn.fg(hc));
                let used: usize = badges.iter().chain(right_b.iter()).map(|s| s.width()).sum();
                badges.push(" ".repeat(w.saturating_sub(used + 1)).into());
                badges.extend(right_b);
                lines.push(Line::from(badges).bg(bg));
            }
            _ => {
                let meta = if e.meta.is_empty() || sheet { String::new() } else { e.meta.split(" / ").next().unwrap_or("").to_string() };
                let used = e.title.chars().count() + 4 + meta.len();
                let c = if e.kind == "needs" { Color::Magenta } else if e.kind == "more" { DIM } else { Color::White };
                lines.push(Line::from(vec![format!(" {} ", e.glyph.0).fg(e.glyph.1), e.title.clone().fg(c), " ".repeat(w.saturating_sub(used)).into(), meta.fg(DIM)]).bg(bg));
            }
        }
    }
    let [list, foot] = Layout::vertical([Constraint::Fill(1), Constraint::Length(bottom.len() as u16 + 1)]).areas(inner);
    let sel_line = lines.iter().position(|l| l.style.bg == Some(SEL)).unwrap_or(0) as u16;
    let scroll = sel_line.saturating_sub(list.height.saturating_sub(4));
    f.render_widget(Paragraph::new(lines).scroll((scroll, 0)), list);
    let mut fl = vec![Line::from("─".repeat(w).fg(DIM))];
    fl.extend(bottom);
    f.render_widget(Paragraph::new(fl), foot);
}

fn status_word(s: Status) -> (&'static str, Color) {
    match s {
        Status::Working => ("Working", Color::Yellow),
        Status::NeedsYou => ("Input", Color::Magenta),
        Status::Limited => ("Limited", Color::LightRed),
        Status::Failed => ("Failed", Color::Red),
        Status::Idle => ("", DIM),
    }
}

fn header_t(app: &App, v: &View, area: Rect) -> Line<'static> {
    let nar = narrow(area);
    let mut spans: Vec<Span> = vec![];
    if nar {
        spans.push(format!(" ≡ {} ", app.keys.keys_for(Ctx::Global, "toggle_sidebar").split(" / ").next().unwrap_or("")).fg(DIM));
    } else if !app.t_sidebar {
        spans.push(" ≡ ".fg(DIM));
    }
    match &v.obj {
        Obj::Thread(id) => {
            let t = app.thread(*id);
            if !nar {
                spans.push(" ▣ hame ".fg(Color::Gray));
                spans.push("/ ".fg(DIM));
                if *id == 1 {
                    spans.push("Refactor holder spool ".fg(DIM));
                    spans.push("/ ".fg(DIM));
                }
            }
            spans.push(trunc(t.title, area.width.saturating_sub(if nar { 16 } else { 60 }) as usize).bold());
            spans.push(" ▾".fg(DIM));
        }
        o => spans.push(format!(" {}", app.obj_title(o)).bold()),
    }
    let toggles: Vec<(&str, bool, String)> = vec![
        ("details", app.t_details, app.keys.keys_for(Ctx::Global, "toggle_details")),
        ("terminal", app.t_drawer, app.keys.keys_for(Ctx::Global, "toggle_terminal")),
        ("diff", app.t_diff, app.keys.keys_for(Ctx::Thread, "diff")),
    ];
    let mut right: Vec<Span> = vec![];
    for (name, on, keys) in toggles {
        let k = keys.split(" / ").next().unwrap_or("").to_string();
        let _ = k;
        let label = if nar { match name { "details" => "i", "terminal" => ">_", _ => "±" }.to_string() } else { name.to_string() };
        right.push(format!(" {label} ").fg(if on { Color::Black } else { Color::Gray }).bg(if on { ACCENT } else { Color::Rgb(40, 40, 48) }));
        right.push(" ".into());
    }
    let used: usize = spans.iter().chain(right.iter()).map(|s| s.width()).sum();
    spans.push(" ".repeat((area.width as usize).saturating_sub(used)).into());
    spans.extend(right);
    Line::from(spans)
}

fn main_t(f: &mut Frame, area: Rect, app: &App, v: &View, nar: bool) {
    let drawer_h = if app.t_drawer { if nar { 7 } else { 9 } } else { 0 };
    let [head, rule, body, drawer] = Layout::vertical([Constraint::Length(1), Constraint::Length(1), Constraint::Fill(1), Constraint::Length(drawer_h)]).areas(area);
    f.render_widget(header_t(app, v, area), head);
    f.render_widget(Line::from("─".repeat(area.width as usize).fg(Color::Rgb(40, 40, 48))), rule);
    match &v.obj {
        Obj::Thread(id) => thread_t(f, body, app, v, *id, nar),
        Obj::Home => new_thread_t(f, body, app, v, nar),
        _ => {
            let pad = if nar { 0 } else { 2 };
            let inner = Rect { x: body.x + pad, width: body.width.saturating_sub(pad * 2), ..body };
            body_for(f, inner, app, v)
        }
    }
    if app.t_drawer {
        drawer_t(f, drawer, nar);
    }
    if app.t_details && matches!(v.obj, Obj::Thread(_)) {
        details_card(f, body, app, v);
    }
}

fn centered(area: Rect, max: u16) -> Rect {
    let w = area.width.min(max);
    Rect { x: area.x + (area.width - w) / 2, width: w, ..area }
}

fn new_thread_t(f: &mut Frame, body: Rect, app: &App, v: &View, nar: bool) {
    let col = centered(body, 96);
    let h = col.height;
    let [_, title, comp, foot, tool, _] = Layout::vertical([Constraint::Length(h.saturating_sub(10) / 2), Constraint::Length(2), Constraint::Length(3), Constraint::Length(1), Constraint::Length(1), Constraint::Fill(1)]).areas(col);
    f.render_widget(Line::from("What should we work on in hame?").bold().centered(), title);
    composer_box(f, comp, app, v, "Ask anything, @ to mention files, / for commands", ACCENT);
    f.render_widget(composer_footer(app, None, col.width, nar), foot);
    f.render_widget(branch_toolbar(None, nar), tool);
}

fn composer_box(f: &mut Frame, r: Rect, app: &App, v: &View, placeholder: &str, c: Color) {
    let insert = app.chain()[0] == Ctx::Compose;
    let text = if v.composer.is_empty() {
        Line::from(vec![if insert { "▏".fg(c) } else { " ".into() }, placeholder.to_string().fg(DIM)])
    } else {
        Line::from(vec![v.composer.clone().into(), if insert { "▏".fg(c) } else { "".into() }])
    };
    let border = if insert { c } else { Color::Rgb(70, 70, 80) };
    f.render_widget(Paragraph::new(text).block(Block::bordered().border_type(BorderType::Rounded).border_style(Style::new().fg(border))), r);
}

fn composer_footer(app: &App, t: Option<&ThreadMeta>, w: u16, nar: bool) -> Line<'static> {
    let (model, effort) = match t.map(|t| t.profile) {
        Some("pi-sonnet") => ("pi · sonnet", "med"),
        Some("agy-default") => ("agy · gemini", "—"),
        Some("claude-sonnet") => ("claude · sonnet", "med"),
        _ => ("claude · opus", "high"),
    };
    let chip = |s: String, on: bool| format!(" {s} ").fg(if on { Color::Black } else { Color::Gray }).bg(if on { Color::LightMagenta } else { Color::Rgb(40, 40, 48) });
    let mut l: Vec<Span> = vec![" ＋".fg(DIM), " ".into()];
    if nar {
        l.push(chip(format!("{model} ▾"), false));
        l.push(" ".into());
        l.push(chip("⋯".into(), false));
    } else {
        l.push(chip(format!("{model} · {effort} ▾"), false));
        l.push(" ".into());
        l.push(chip("Supervised ▾".into(), false));
        l.push(" ".into());
        l.push(chip(if app.t_plan_mode { "◉ Plan".into() } else { "○ Plan".into() }, app.t_plan_mode));
        if let Some(t) = t {
            let pct = if t.id == 1 { 62 } else { 18 };
            l.push(format!("   ctx {pct}%").fg(if pct > 60 { Color::Yellow } else { DIM }));
        }
    }
    let working = t.is_some_and(|t| t.status == Status::Working);
    let send = if working { " ■ Stop " } else { " ↑ Send " };
    let used: usize = l.iter().map(|s| s.width()).sum::<usize>() + send.len() + 1;
    l.push(" ".repeat((w as usize).saturating_sub(used)).into());
    l.push(send.fg(Color::Black).bg(if working { Color::Gray } else { ACCENT }));
    Line::from(l)
}

fn branch_toolbar(t: Option<&ThreadMeta>, nar: bool) -> Line<'static> {
    let (env, branch) = t.map(|t| (t.env, t.branch)).unwrap_or(("devbox", "main"));
    let mode = if branch.starts_with("wt/") { "Worktree" } else { "Local" };
    if nar {
        return Line::from(vec![format!(" ◉ {env} ▾").fg(DIM), format!("  ⎇ {} ▾", trunc(branch, 18)).fg(DIM)]);
    }
    Line::from(vec![format!(" ◉ {env} ▾").fg(DIM), format!("   {mode} ▾").fg(DIM), format!("   ⎇ {branch} ▾").fg(DIM)])
}

/// T3-style timeline: right-aligned user bubbles, plain assistant text, tool runs folded into
/// "Worked for …" rows except the live one, cards for plans/PRs/approvals.
fn timeline_t(app: &App, id: usize, w: usize) -> Vec<Line<'static>> {
    let items = log_for(id);
    let mut out: Vec<Line> = vec![];
    let last_user = items.iter().rposition(|i| matches!(i, Item::User(..))).unwrap_or(0);
    let mut i = 0;
    let divider = |label: String, c: Color| {
        let side = w.saturating_sub(label.chars().count() + 2) / 2;
        Line::from(vec!["─".repeat(side).fg(Color::Rgb(50, 50, 60)), format!(" {label} ").fg(c), "─".repeat(side).fg(Color::Rgb(50, 50, 60))])
    };
    while i < items.len() {
        match &items[i] {
            Item::SessionStart { label } => {
                out.push(Line::from(""));
                out.push(divider(label.to_string(), Color::LightBlue));
            }
            Item::Fresh => {
                out.push(Line::from(""));
                out.push(divider("Fresh session".into(), Color::Yellow));
            }
            Item::User(t, m) => {
                out.push(Line::from(""));
                let maxw = (w * 4 / 5).max(20);
                let lines = wrap(t, maxw.saturating_sub(4));
                let bw = lines.iter().map(|l| l.chars().count()).max().unwrap_or(0) + 4;
                let pad = " ".repeat(w.saturating_sub(bw));
                let bg = if *m == Mark::Rewound { Color::Rgb(30, 30, 30) } else { Color::Rgb(45, 45, 58) };
                for l in lines {
                    let mut s = Span::raw(format!("  {l:<width$}  ", width = bw - 4)).bg(bg);
                    if *m == Mark::Rewound {
                        s = s.crossed_out().fg(DIM);
                    }
                    out.push(Line::from(vec![pad.clone().into(), s]));
                }
                if let Some(tag) = mark_tag(*m) {
                    out.push(Line::from(vec![" ".repeat(w.saturating_sub(tag.width())).into(), tag]));
                }
            }
            Item::Assistant(t, m) => {
                out.push(Line::from(""));
                out.extend(text_lines("".into(), t, Style::new(), *m, w + 16));
            }
            Item::Tool { .. } | Item::Subagent { .. } => {
                let start = i;
                while i < items.len() && matches!(items[i], Item::Tool { .. } | Item::Subagent { .. }) {
                    i += 1;
                }
                let group = &items[start..i];
                let live = start > last_user && app.thread(id).status == Status::Working && !items[i..].iter().any(|x| matches!(x, Item::Assistant(..)));
                let folded = !live && app.activity != 0 || (!live && start < last_user);
                if app.activity == 2 {
                    continue;
                }
                if folded {
                    let n = group.len();
                    let rewound = group.iter().filter(|x| matches!(x, Item::Tool { mark: Mark::Rewound, .. })).count();
                    let take = group.iter().filter(|x| matches!(x, Item::Tool { mark: Mark::Takeover, .. })).count();
                    let failed = group.iter().filter(|x| matches!(x, Item::Tool { ok: false, .. })).count();
                    let mut l = vec!["".into(), format!("Worked for {}s · {n} step{}", 20 + n * 17, if n == 1 { "" } else { "s" }).fg(DIM), " ›".fg(DIM)];
                    if failed > 0 {
                        l.push(format!("  ✗{failed}").fg(Color::Red));
                    }
                    if rewound > 0 {
                        l.push("  ".into());
                        l.push(" rewound ".fg(Color::Black).bg(DIM));
                    }
                    if take > 0 {
                        l.push("  ".into());
                        l.push(" during Takeover ".fg(Color::Black).bg(Color::Magenta));
                    }
                    out.push(Line::from(""));
                    out.push(Line::from(l));
                } else {
                    out.push(Line::from(""));
                    out.push(if live { Line::from(vec!["● ".fg(Color::Yellow), "Working…".fg(Color::Yellow)]) } else { Line::from(format!("Worked for {}s ⌄", 20 + group.len() * 17).fg(DIM)) });
                    for it in group {
                        match it {
                            Item::Tool { name, detail, ok, .. } => {
                                if app.activity == 1 && *ok {
                                    continue;
                                }
                                out.push(Line::from(vec!["  │ ".fg(DIM), if *ok { "✓ ".fg(Color::Green) } else { "✗ ".fg(Color::Red) }, format!("{name} ").fg(Color::Gray), trunc(detail, w.saturating_sub(16)).fg(DIM)]));
                            }
                            Item::Subagent { name, status, summary, .. } => {
                                let c = if *status == "running" { Color::Yellow } else { Color::Green };
                                out.push(Line::from(vec!["  │ ".fg(DIM), "◇ ".fg(c), trunc(name, w.saturating_sub(30)).fg(Color::Gray), format!("  {status}").fg(c), format!(" · {}", trunc(summary, 24)).fg(DIM)]));
                            }
                            _ => {}
                        }
                    }
                }
                continue;
            }
            Item::Plan { steps } => {
                out.push(Line::from(""));
                out.extend(card("Proposed plan", Color::LightMagenta, steps.iter().enumerate().map(|(n, s)| Line::from(format!("{}. {s}", n + 1))).collect(), vec![" Implement ".fg(Color::Black).bg(Color::LightMagenta), "  ".into(), " Refine ".fg(Color::Gray).bg(Color::Rgb(40, 40, 48))], w));
            }
            Item::PrCard => {
                out.push(Line::from(""));
                out.extend(card(
                    "PR #57 · open",
                    Color::Green,
                    vec![
                        Line::from("fix(stead): wait for holder exit before worktree removal").bold(),
                        Line::from(vec!["✗ clippy".fg(Color::Red), "  ✓ test  ✓ fmt".fg(Color::Green), "  · approved".fg(Color::Green), "  · blocked".fg(Color::Yellow)]),
                    ],
                    vec![" Open ↗ ".fg(Color::Gray).bg(Color::Rgb(40, 40, 48)), "  #41 worktree survives settle · open".fg(DIM)],
                    w,
                ));
            }
            Item::IssueLink | Item::Question { .. } | Item::UsageLimit => {}
        }
        i += 1;
    }
    if id == 1 && app.inbox.iter().any(|n| n.id == 1) {
        let keys = |a: &str| {
            let ctx = if app.keys.preset == crate::keymap::Preset::Vim { Ctx::Thread } else { Ctx::Compose };
            app.keys.keys_for(ctx, a).split(" / ").next().unwrap_or("").to_string()
        };
        out.push(Line::from(""));
        out.extend(card(
            "Approval needed · git writes",
            Color::Magenta,
            vec![Line::from("$ git push --force-with-lease origin wt/cleanup-race".fg(Color::White))],
            vec![format!(" {} Allow once ", keys("allow")).fg(Color::Black).bg(Color::Magenta), "  ".into(), format!(" {} Allow for thread ", keys("allow_thread")).fg(Color::Gray).bg(Color::Rgb(40, 40, 48)), "  ".into(), format!(" {} Deny ", keys("deny")).fg(Color::Gray).bg(Color::Rgb(40, 40, 48))],
            w,
        ));
    }
    out
}

fn card(title: &str, c: Color, body: Vec<Line<'static>>, buttons: Vec<Span<'static>>, w: usize) -> Vec<Line<'static>> {
    let w = w.max(20);
    let mut out = vec![Line::from(vec!["╭─ ".fg(c), title.to_string().fg(c).bold(), format!(" {}╮", "─".repeat(w.saturating_sub(title.chars().count() + 5))).fg(c)])];
    for l in body {
        let pad = w.saturating_sub(l.width() + 4);
        let mut spans = vec!["│ ".fg(c)];
        spans.extend(l.spans);
        spans.push(" ".repeat(pad).into());
        spans.push(" │".fg(c));
        out.push(Line::from(spans));
    }
    if !buttons.is_empty() {
        let bw: usize = buttons.iter().map(|s| s.width()).sum();
        let mut spans = vec!["│ ".fg(c)];
        spans.extend(buttons);
        spans.push(" ".repeat(w.saturating_sub(bw + 4)).into());
        spans.push(" │".fg(c));
        out.push(Line::from(spans));
    }
    out.push(Line::from(format!("╰{}╯", "─".repeat(w.saturating_sub(2))).fg(c)));
    out
}

fn thread_t(f: &mut Frame, body: Rect, app: &App, v: &View, id: usize, nar: bool) {
    let t = app.thread(id).clone();
    let col = centered(body, if nar { body.width } else { 96 });
    let col = Rect { x: col.x + u16::from(!nar), width: col.width.saturating_sub(if nar { 0 } else { 2 }), ..col };
    let queue = app.queues.get(&id).cloned().unwrap_or_default();
    let question_open = id == 2 && !app.answered.contains(&2);
    let limited = t.status == Status::Limited;
    let dock_h = if question_open { 6 } else if limited { 3 } else { 0 } + if queue.is_empty() { 0 } else { queue.len() as u16 + 1 };
    let [log, dock, comp, foot, tool] = Layout::vertical([Constraint::Fill(1), Constraint::Length(dock_h), Constraint::Length(3), Constraint::Length(1), Constraint::Length(1)]).areas(col);

    let mut lines = timeline_t(app, id, log.width as usize);
    if let Some(o) = t.origin.filter(|_| id != 1) {
        lines.insert(0, Line::from(format!("⇠ {o}").fg(Color::LightMagenta)).centered());
    }
    let total = lines.len() as u16;
    let scroll = total.saturating_sub(log.height).saturating_sub(v.scroll.min(total));
    f.render_widget(Paragraph::new(lines).scroll((scroll, 0)), log);

    // dock above the composer: question panel, usage banner, queued messages
    let mut d: Vec<Line> = vec![];
    if question_open {
        d.push(Line::from(vec![" ◆ ".fg(Color::Magenta), "Which build strategy should CI use?".bold()]));
        for (n, o) in ["Vendor Zig 0.15 and build", "Prebuilt archive per target", "Both, prebuilt with Zig fallback"].iter().enumerate() {
            d.push(Line::from(vec![format!("   {} ", n + 1).fg(Color::Black).bg(Color::Magenta), format!(" {o}").into()]));
        }
        d.push(Line::from("   …or type your own answer below".fg(DIM)));
        d.push(Line::from(""));
    }
    if limited {
        let k = |a| {
            let ctx = if app.keys.preset == crate::keymap::Preset::Vim { Ctx::Thread } else { Ctx::Compose };
            app.keys.keys_for(ctx, a).split(" / ").next().unwrap_or("").to_string()
        };
        d.push(Line::from(vec![" ⏸ Usage limit reached · resets 14:00 ".fg(Color::Black).bg(Color::LightRed)]));
        d.push(Line::from(vec![format!(" {} Resume now ", k("resume_now")).fg(Color::Gray).bg(Color::Rgb(40, 40, 48)), "  ".into(), format!(" {} Resume at reset {} ", k("resume_reset"), if app.limit_armed { "✓" } else { "○" }).fg(Color::Black).bg(if app.limit_armed { Color::Green } else { Color::Gray })]));
        d.push(Line::from(""));
    }
    if !queue.is_empty() {
        d.push(Line::from(format!(" Queued · {}", app.keys.keys_for(if app.keys.preset == crate::keymap::Preset::Vim { Ctx::Thread } else { Ctx::Compose }, if app.keys.preset == crate::keymap::Preset::Vim { "queue" } else { "edit_queue" })).fg(DIM)));
        for (n, m) in queue.iter().enumerate() {
            let l = Line::from(vec!["  ↳ ".fg(DIM), trunc(m, col.width as usize - 6).into()]);
            d.push(if v.qsel == Some(n) { l.bg(SEL) } else { l });
        }
    }
    f.render_widget(Paragraph::new(d), dock);

    let (ph, c) = if question_open {
        ("Answer the question… (steering disabled)", Color::Magenta)
    } else if t.status == Status::Working && t.harness.can_steer() {
        ("Steer the running turn, or Tab to queue", ACCENT)
    } else if t.status == Status::Working {
        ("agy can't steer: Enter queues", Color::Yellow)
    } else {
        ("Ask for follow-up changes", ACCENT)
    };
    composer_box(f, comp, app, v, ph, c);
    f.render_widget(composer_footer(app, Some(&t), col.width, nar), foot);
    f.render_widget(branch_toolbar(Some(&t), nar), tool);
}

fn details_card(f: &mut Frame, body: Rect, app: &App, v: &View) {
    let Obj::Thread(id) = v.obj else { return };
    let t = app.thread(id);
    let w = 44.min(body.width);
    let r = Rect { x: body.x + body.width - w, y: body.y, width: w, height: 13.min(body.height) };
    f.render_widget(Clear, r);
    let (hn, hc) = t.harness.tag();
    let lines = vec![
        Line::from(vec!["Harness  ".fg(DIM), hn.fg(hc), format!(" · {}", t.profile).into()]),
        Line::from(vec!["Sessions ".fg(DIM), if id == 1 { "s1 claude → s2 pi → s3 ●".into() } else { "s1 ●".into() }]),
        Line::from(vec!["Lineage  ".fg(DIM), if id == 1 { "⑂ Refactor holder spool @4".fg(Color::LightMagenta) } else { t.origin.unwrap_or("—").to_string().fg(Color::LightMagenta) }]),
        Line::from(vec!["Env      ".fg(DIM), t.env.into()]),
        Line::from(vec!["Branch   ".fg(DIM), t.branch.to_string().fg(Color::LightBlue)]),
        Line::from(vec!["Git      ".fg(DIM), if id == 1 { "↑2 ↓0 · 3 dirty".fg(Color::Yellow) } else { "clean".fg(DIM) }]),
        Line::from(vec!["PR       ".fg(DIM), if id == 1 { "#57 ✗ clippy · approved".fg(Color::Green) } else { "—".fg(DIM) }]),
        Line::from([vec!["Context  ".fg(DIM)], ctx_meter(if id == 1 { 62 } else { 18 }).into_iter().skip(1).collect()].concat()),
        Line::from(vec!["Terminals".fg(DIM), if id == 1 { " bacon clippy".into() } else { " —".into() }]),
        Line::from(vec!["Lifecycle".fg(DIM), format!(" {}", match t.section { Section::Pinned => "pinned", Section::Active => "active", Section::Settled => "settled", Section::Archived => "archived" }).into()]),
    ];
    f.render_widget(Paragraph::new(lines).block(Block::bordered().border_type(BorderType::Rounded).border_style(Style::new().fg(ACCENT)).title(" Thread details ")).bg(PANEL), r);
}

fn right_panel_t(f: &mut Frame, area: Rect, app: &App, v: &View, sheet: bool) {
    f.render_widget(Block::new().bg(PANEL), area);
    let b = Block::new().borders(Borders::LEFT).border_style(Style::new().fg(DIM)).bg(PANEL);
    let inner = b.inner(area);
    f.render_widget(b, area);
    let [tabs, scope, body] = Layout::vertical([Constraint::Length(1), Constraint::Length(2), Constraint::Fill(1)]).areas(inner);
    let mut t = vec![" Diff ".fg(Color::Black).bg(ACCENT), " Files ".fg(Color::Gray), " Terminal ".fg(Color::Gray), " Subagents ".fg(Color::Gray)];
    if sheet {
        t.push("   ✕".fg(DIM));
    }
    f.render_widget(Line::from(t), tabs);
    let Obj::Thread(id) = v.obj else { return };
    f.render_widget(Paragraph::new(vec![Line::from(vec![" This turn ▾".fg(Color::White), "  hame ▾".fg(DIM), format!("   {} ", app.thread(id).branch).fg(Color::LightBlue)]), Line::from("")]), scope);
    let mut lines = vec![];
    for (s, p, d) in [("M", "crates/stead/src/worktree.rs", "+22 −6"), ("M", "crates/stead/src/holder.rs", "+4 −1"), ("A", "tests/worktree.rs", "+61")] {
        lines.push(Line::from(vec![format!(" {s} ").fg(if s == "A" { Color::Green } else { Color::Yellow }), trunc(p, inner.width as usize - 14).bold(), format!(" {d}").fg(DIM)]));
        if p.ends_with("worktree.rs") && s == "M" {
            for l in hunk() {
                lines.push(l);
            }
        }
        lines.push(Line::from(""));
    }
    f.render_widget(Paragraph::new(lines), body);
}

fn hunk() -> Vec<Line<'static>> {
    vec![
        Line::from(" @@ -80,9 +80,22 @@".fg(ACCENT)),
        Line::from("-  self.git.worktree_remove(&wt.path)".fg(Color::Red)),
        Line::from("+  self.holders.wait_exit(wt.holders())?;".fg(Color::Green)),
        Line::from("+  match self.git.worktree_remove(..) {".fg(Color::Green)),
        Line::from("+    Err(e) if e.is_busy() => retry_once,".fg(Color::Green)),
        Line::from("+    r => r,".fg(Color::Green)),
        Line::from("+  }".fg(Color::Green)),
    ]
}

fn drawer_t(f: &mut Frame, area: Rect, nar: bool) {
    let b = Block::new().borders(Borders::TOP).border_style(Style::new().fg(DIM)).bg(Color::Rgb(12, 12, 12));
    let inner = b.inner(area);
    f.render_widget(b, area);
    let mut l = vec![Line::from(vec![" bacon clippy ".fg(Color::Black).bg(Color::Gray), " cargo watch ".fg(DIM), if nar { "".into() } else { " setup · wt/settings-schema ✗ ".fg(Color::Red) }, "  ＋".fg(DIM)])];
    for s in terminals()[2].lines {
        l.push(Line::from(format!(" {s}")));
    }
    l.push(Line::from(" $ ▏"));
    f.render_widget(Paragraph::new(l), inner);
}

// ---------------- object bodies (shared; used by A, and by T for non-thread pages) ----------------

fn body_for(f: &mut Frame, area: Rect, app: &App, v: &View) {
    match &v.obj {
        Obj::Home => home_body(f, area, app, v),
        Obj::Inbox => inbox_body(f, area, app, v),
        Obj::Thread(id) => thread_body(f, area, app, v, *id),
        Obj::Subagent(tid, sid) => subagent_body(f, area, app, v, *tid, *sid),
        Obj::Terminal(id) => terminal_body(f, area, *id),
        Obj::Settings => settings_body(f, area, app, v),
        Obj::Diff(id) => diff_body(f, area, app, v, *id),
        Obj::External(t, k) => external_body(f, area, t, k),
    }
}

fn section_list(entries: &[Entry], sel: Option<usize>, width: u16) -> Vec<Line<'static>> {
    let nar = width < NARROW;
    let mut lines = vec![];
    let mut last = "";
    for (i, e) in entries.iter().enumerate() {
        if e.section != last {
            if !lines.is_empty() {
                lines.push(Line::from(""));
            }
            let n = entries.iter().filter(|x| x.section == e.section && x.kind != "hidden").count();
            lines.push(Line::from(vec![format!(" {} ", e.section).bold().fg(if e.section == "Needs you" { Color::Magenta } else { Color::White }), format!("{n}").fg(DIM)]));
            last = e.section;
        }
        let selected = Some(i) == sel;
        if nar {
            // Two lines per row: the title, then its detail. Nothing is cut off sideways.
            let mut l = Line::from(vec![format!(" {} ", e.glyph.0).fg(e.glyph.1), trunc(&e.title, width as usize - 4).into()]);
            let mut m = Line::from(format!("   {}", trunc(&e.meta, width as usize - 4)).fg(DIM));
            if selected {
                l = l.bg(SEL);
                m = m.bg(SEL);
            }
            lines.push(l);
            lines.push(m);
            continue;
        }
        let tw = (width as usize).saturating_sub(6) * 3 / 5;
        let mut l = Line::from(vec![format!("  {} ", e.glyph.0).fg(e.glyph.1), format!("{:<tw$}", trunc(&e.title, tw)).into(), format!(" {}", e.meta).fg(DIM)]);
        if e.kind == "hidden" {
            l = l.fg(DIM).italic();
        }
        if selected {
            l = l.bg(SEL);
        }
        lines.push(l);
    }
    lines
}

fn home_body(f: &mut Frame, area: Rect, app: &App, v: &View) {
    let entries = app.home_entries();
    let [gitl, rest] = Layout::vertical([Constraint::Length(2), Constraint::Fill(1)]).areas(area);
    f.render_widget(Paragraph::new(vec![Line::from(vec![" main ".fg(Color::LightBlue), "↑0 ↓0 · clean · ".fg(DIM), format!("{} need you", app.inbox.len()).fg(Color::Magenta)]), Line::from("")]), gitl);
    let sel = v.sel.min(entries.len().saturating_sub(1));
    let lines = section_list(&entries, Some(sel), rest.width);
    let sel_line = lines.iter().position(|l| l.style.bg == Some(SEL)).unwrap_or(0) as u16;
    let scroll = sel_line.saturating_sub(rest.height.saturating_sub(4));
    f.render_widget(Paragraph::new(lines).scroll((scroll, 0)), rest);
}

fn inbox_body(f: &mut Frame, area: Rect, app: &App, v: &View) {
    let nar = narrow(area);
    let mut lines = vec![Line::from(" Everything waiting on you, across Environments.".fg(DIM)), Line::from("")];
    if app.inbox.is_empty() {
        lines.push(Line::from("  Nothing needs you. ✓".fg(Color::Green)));
    }
    for (i, n) in app.inbox.iter().enumerate() {
        let bg = if i == v.sel { SEL } else { Color::Reset };
        lines.push(Line::from(vec![format!(" ◆ {} ", n.kind).fg(Color::Magenta).bold(), trunc(n.source, area.width as usize - 16).bold(), if nar { "".into() } else { format!("  · {}", n.env).fg(DIM) }]).bg(bg));
        for w in wrap(n.text, area.width as usize - 4) {
            lines.push(Line::from(format!("   {w}")).bg(bg));
        }
        let mut opts: Vec<Span> = vec!["   ".into()];
        for o in n.options {
            let (k, rest) = o.split_once(' ').unwrap_or((o, ""));
            opts.push(format!("[{k}]").fg(Color::Yellow));
            opts.push(format!(" {rest}  ").into());
        }
        lines.push(Line::from(opts).bg(bg));
        lines.push(Line::from(""));
    }
    f.render_widget(Paragraph::new(lines), area);
}

fn mark_tag(m: Mark) -> Option<Span<'static>> {
    match m {
        Mark::None => None,
        Mark::Takeover => Some(" during Takeover ".fg(Color::Black).bg(Color::Magenta)),
        Mark::External => Some(" external ".fg(Color::Black).bg(Color::LightBlue)),
        Mark::Rewound => Some(" rewound ".fg(Color::Black).bg(Color::DarkGray)),
    }
}

fn wrap(s: &str, w: usize) -> Vec<String> {
    let w = w.max(10);
    let mut out = vec![];
    let mut cur = String::new();
    for word in s.split(' ') {
        if !cur.is_empty() && cur.chars().count() + 1 + word.chars().count() > w {
            out.push(std::mem::take(&mut cur));
        }
        if !cur.is_empty() {
            cur.push(' ');
        }
        cur.push_str(word);
    }
    out.push(cur);
    out
}

fn text_lines(prefix: Span<'static>, text: &str, style: Style, mark: Mark, width: usize) -> Vec<Line<'static>> {
    let style = if mark == Mark::Rewound { style.fg(DIM).add_modifier(Modifier::CROSSED_OUT) } else { style };
    let mut out = vec![];
    let pw = prefix.width();
    for (i, chunk) in wrap(text, width.saturating_sub(16)).into_iter().enumerate() {
        let mut spans = vec![if i == 0 { prefix.clone() } else { " ".repeat(pw).into() }, Span::styled(chunk, style)];
        if i == 0 {
            if let Some(t) = mark_tag(mark) {
                spans.push(" ".into());
                spans.push(t);
            }
        }
        out.push(Line::from(spans));
    }
    out
}

pub fn thread_log(app: &App, id: usize, width: usize, only_subagent: Option<usize>) -> Vec<Line<'static>> {
    let nar = width < NARROW as usize;
    let ind = if nar { "  " } else { "    " };
    let mut out: Vec<Line> = vec![];
    let rule = |label: String, c: Color| {
        let label = trunc(&label, width.saturating_sub(6));
        let fill = width.saturating_sub(label.chars().count() + 6);
        Line::from(vec!["── ".fg(c), label.fg(c), format!(" {}", "─".repeat(fill)).fg(c)])
    };
    if only_subagent.is_some() {
        for (i, s) in ["Read crates/stead/src/**/*.rs", "Grep \"worktree\" (312 matches)", "Bash cargo nextest run -p stead"].iter().enumerate() {
            out.push(Line::from(vec![if i < 2 { "  ✓ ".fg(Color::Green) } else { "  ● ".fg(Color::Yellow) }, s.to_string().into()]));
        }
        out.push(Line::from("    41/120 passed …".fg(DIM)));
        return out;
    }
    let tool_w = if nar { width.saturating_sub(4) + 16 } else { width };
    for item in log_for(id) {
        match item {
            Item::SessionStart { label } => {
                out.push(Line::from(""));
                out.push(rule(if nar { label.split(" · ").take(2).collect::<Vec<_>>().join(" · ") } else { label.to_string() }, Color::LightBlue));
            }
            Item::Fresh => {
                out.push(Line::from(""));
                out.push(rule("Fresh session".into(), Color::Yellow));
            }
            Item::User(t, m) => {
                out.push(Line::from(""));
                out.extend(text_lines(" › ".fg(ACCENT).bold(), t, Style::new().bold(), m, tool_w));
            }
            Item::Assistant(t, m) => out.extend(text_lines(ind.into(), t, Style::new(), m, tool_w)),
            Item::Tool { name, detail, ok, mark } => {
                if app.activity == 2 || (app.activity == 1 && ok && mark != Mark::Rewound) {
                    continue;
                }
                let g = if ok { "✓".fg(Color::Green) } else { "✗".fg(Color::Red) };
                let mut spans = vec![ind.into(), g, format!(" {name} ").bold().fg(Color::Gray), trunc(detail, width.saturating_sub(if nar { 12 } else { 30 })).fg(DIM)];
                if mark == Mark::Rewound {
                    spans = spans.into_iter().map(|s| s.crossed_out().fg(DIM)).collect();
                }
                let mut line = Line::from(spans);
                if let Some(t) = mark_tag(mark) {
                    if nar {
                        out.push(line);
                        line = Line::from(vec![format!("{ind}  ").into(), t]);
                    } else {
                        line.push_span(" ");
                        line.push_span(t);
                    }
                }
                out.push(line);
            }
            Item::Subagent { name, status, summary, .. } => {
                if app.activity == 2 {
                    continue;
                }
                let c = if status == "running" { Color::Yellow } else { Color::Green };
                out.push(Line::from(vec![format!("{ind}◇ ").fg(c), trunc(name, width.saturating_sub(if nar { 16 } else { 50 })).bold(), format!("  {status}").fg(c), if nar { "".into() } else { format!(" · {summary}").fg(DIM) }]));
            }
            Item::Plan { steps } => {
                out.push(Line::from(format!("{ind}┌ Plan").fg(Color::LightMagenta)));
                for (i, s) in steps.iter().enumerate() {
                    for (j, w) in wrap(&format!("{}. {s}", i + 1), width.saturating_sub(8)).into_iter().enumerate() {
                        out.push(Line::from(vec![format!("{ind}│ ").fg(Color::LightMagenta), if j == 0 { w.into() } else { format!("   {w}").into() }]));
                    }
                }
                let k = app.keys.keys_for(Ctx::Thread, "implement");
                let k = if k.is_empty() { app.keys.keys_for(Ctx::Compose, "implement") } else { k };
                out.push(Line::from(vec![format!("{ind}└ ").fg(Color::LightMagenta), format!(" {} Implement ", k.split(" / ").next().unwrap_or("")).fg(Color::Black).bg(Color::LightMagenta)]));
            }
            Item::PrCard => {
                out.push(Line::from(vec![format!("{ind}┌ ").fg(Color::Green), "PR #57 ".bold(), trunc("fix(stead): wait for holder exit before worktree removal", width.saturating_sub(16)).into()]));
                if nar {
                    out.push(Line::from(vec![format!("{ind}│ ").fg(Color::Green), "open".fg(Color::Green), " · ".fg(DIM), "✗ clippy".fg(Color::Red), " · approved".fg(Color::Green)]));
                } else {
                    out.push(Line::from(vec![format!("{ind}│ ").fg(Color::Green), "open".fg(Color::Green), " · checks ".fg(DIM), "✗ clippy".fg(Color::Red), " ✓ test ✓ fmt".fg(Color::Green), " · review ".fg(DIM), "approved".fg(Color::Green), " · mergeable ".fg(DIM), "blocked".fg(Color::Yellow)]));
                }
                out.push(Line::from(vec![format!("{ind}└ ").fg(Color::Green), format!("{} open in browser · auto-settles on merge", app.keys.keys_for(Ctx::Thread, "open_pr")).fg(DIM)]));
            }
            Item::IssueLink => out.push(Line::from(vec![format!("{ind}↳ ").fg(DIM), "#41 worktree survives settle".into(), " · open".fg(Color::Green)])),
            Item::Question { q, options } => {
                if app.answered.contains(&id) {
                    out.push(Line::from(vec![format!("{ind}? ").fg(Color::Magenta), q.to_string().fg(DIM), "  answered".fg(Color::Green)]));
                    continue;
                }
                out.push(Line::from(""));
                out.push(Line::from(vec![format!("{ind}◆ ").fg(Color::Magenta), q.to_string().bold().fg(Color::Magenta)]));
                for (i, o) in options.iter().enumerate() {
                    out.push(Line::from(vec![format!("{ind}  [{}] ", i + 1).fg(Color::Yellow), o.to_string().into()]));
                }
                out.push(Line::from(format!("{ind}  or write a free-text answer").fg(DIM)));
            }
            Item::UsageLimit => {
                let t = app.thread(id);
                if t.status != Status::Limited {
                    out.push(Line::from(format!("{ind}⏸ usage limit (resumed)").fg(DIM)));
                    continue;
                }
                let k = |a| app.keys.keys_for(if app.keys.preset == crate::keymap::Preset::Vim { Ctx::Thread } else { Ctx::Compose }, a).split(" / ").next().unwrap_or("").to_string();
                out.push(Line::from(""));
                out.push(Line::from(vec![" ⏸ Usage limit reached ".fg(Color::Black).bg(Color::LightRed), " resets 14:00".fg(Color::LightRed)]));
                out.push(Line::from(vec![format!("   {} Resume now   ", k("resume_now")).fg(Color::Yellow), format!("{} at reset: {}", k("resume_reset"), if app.limit_armed { "armed ✓" } else { "off" }).fg(if app.limit_armed { Color::Green } else { DIM })]));
            }
        }
    }
    if id == 1 && app.inbox.iter().any(|n| n.id == 1) {
        let ctx = if app.keys.preset == crate::keymap::Preset::Vim { Ctx::Thread } else { Ctx::Compose };
        let k = |a| app.keys.keys_for(ctx, a).split(" / ").next().unwrap_or("").to_string();
        out.push(Line::from(""));
        out.push(Line::from(vec![format!("{ind}◆ ").fg(Color::Magenta), "Approval: ".bold().fg(Color::Magenta), trunc("git push --force-with-lease origin wt/cleanup-race", width.saturating_sub(20)).into()]));
        out.push(Line::from(vec![format!("{ind}  ").into(), format!("{} allow once  ", k("allow")).fg(Color::Yellow), format!("{} allow for thread  ", k("allow_thread")).fg(Color::Yellow), format!("{} deny", k("deny")).fg(Color::Yellow)]));
    }
    out
}

fn ctx_meter(pct: usize) -> Vec<Span<'static>> {
    let n = pct / 10;
    let c = if pct > 80 { Color::Red } else if pct > 60 { Color::Yellow } else { Color::Green };
    vec!["ctx ".fg(DIM), "▰".repeat(n).fg(c), "▱".repeat(10 - n).fg(DIM), format!(" {pct}%").fg(c)]
}

fn thread_body(f: &mut Frame, area: Rect, app: &App, v: &View, id: usize) {
    let nar = narrow(area);
    let t = app.thread(id);
    let queue = app.queues.get(&id).cloned().unwrap_or_default();
    let question_open = id == 2 && !app.answered.contains(&2);
    let header_h = if nar { 2 } else { 3 };
    let q_h = if queue.is_empty() { 0 } else if nar { 1 } else { queue.len() as u16 + 1 };
    let q_h = if v.qsel.is_some() { queue.len() as u16 + 1 } else { q_h };
    let [head, log, q, comp] = Layout::vertical([Constraint::Length(header_h), Constraint::Fill(1), Constraint::Length(q_h), Constraint::Length(3)]).areas(area);

    let (sg, sc) = t.status.glyph();
    let (hn, hc) = t.harness.tag();
    let section = match t.section {
        Section::Pinned => " pinned",
        Section::Settled => " settled",
        Section::Archived => " archived",
        Section::Active => "",
    };
    let pct = if id == 1 { 62 } else { 18 };
    let mut l1 = vec![format!(" {sg} ").fg(sc), format!(" {hn} ").fg(Color::Black).bg(hc)];
    if nar {
        l1.push(format!(" {pct}%").fg(DIM));
        l1.push(section.to_string().fg(Color::Yellow));
        if id == 1 {
            l1.push(" #57 ✗".fg(Color::Red));
        }
    } else {
        l1.extend([format!(" {} ", t.profile).fg(DIM), section.to_string().fg(Color::Yellow), "   ".into()]);
        l1.extend(ctx_meter(pct));
    }
    if app.activity > 0 {
        l1.push(["", " · hide ok", " · Zen"][app.activity as usize].fg(Color::Yellow));
    }
    let mut lines = vec![Line::from(l1)];
    let l2 = if id == 1 {
        if nar {
            Line::from(vec![" s3 of 3 ".fg(Color::LightBlue), "⑂ forked".fg(Color::LightMagenta), format!(" · {}", t.branch).fg(DIM)])
        } else {
            Line::from(vec!["   sessions ".fg(DIM), "s1 claude → s2 pi (handoff) → ".fg(DIM), "s3 claude ●".fg(Color::LightBlue), "   ⑂ forked from “Refactor holder spool” @ turn 4".fg(Color::LightMagenta)])
        }
    } else if let Some(o) = t.origin {
        Line::from(vec![" ".into(), trunc(&format!("⇠ {o}"), area.width as usize - 2).fg(Color::LightMagenta)])
    } else {
        Line::from(format!(" {}", t.branch).fg(DIM))
    };
    lines.push(l2);
    if !nar {
        lines.push(if id == 1 {
            Line::from(vec!["  wt/cleanup-race ".fg(Color::LightBlue), "↑2 ↓0 ".fg(Color::Green), "●3 dirty ".fg(Color::Yellow), "PR #57 ".fg(Color::Green), "✗ clippy".fg(Color::Red)])
        } else {
            Line::from(vec![format!("  {} ", t.branch).fg(Color::LightBlue), "↑0 ↓0 · clean".fg(DIM)])
        });
    }
    f.render_widget(Paragraph::new(lines), head);

    let log_lines = thread_log(app, id, log.width as usize, None);
    let total = log_lines.len() as u16;
    let scroll = total.saturating_sub(log.height).saturating_sub(v.scroll.min(total));
    f.render_widget(Paragraph::new(log_lines).scroll((scroll, 0)), log);

    if !queue.is_empty() {
        let qk = app.keys.keys_for(if app.keys.preset == crate::keymap::Preset::Vim { Ctx::Thread } else { Ctx::Compose }, if app.keys.preset == crate::keymap::Preset::Vim { "queue" } else { "edit_queue" });
        let mut ql = vec![Line::from(vec![format!(" Queued {}", queue.len()).fg(Color::Yellow), format!(" · {qk} to edit").fg(DIM)])];
        if q_h > 1 {
            for (i, m) in queue.iter().enumerate() {
                let s = Line::from(vec![format!("  {}. ", i + 1).fg(Color::Yellow), trunc(m, area.width as usize - 6).into()]);
                ql.push(if v.qsel == Some(i) { s.bg(SEL) } else { s });
            }
        }
        f.render_widget(Paragraph::new(ql), q);
    }

    let insert = app.chain()[0] == Ctx::Compose;
    let (label, color) = if question_open {
        (if nar { " answer · steering off ".to_string() } else { " Answer the question · 1-3 picks an option · steering disabled ".to_string() }, Color::Magenta)
    } else if t.status == Status::Working && t.harness.can_steer() {
        (if nar { " ⏎ steer · Tab queue ".to_string() } else { " ⏎ steer · Tab queue · Alt-⏎ interrupt & send ".to_string() }, ACCENT)
    } else if t.status == Status::Working {
        (format!(" {} can't steer: ⏎ queues ", t.harness.tag().0), Color::Yellow)
    } else {
        (" ⏎ send · / commands · $ skills ".to_string(), ACCENT)
    };
    let color = if insert { color } else { Color::Rgb(70, 70, 80) };
    let text = if v.composer.is_empty() {
        let ik = app.keys.keys_for(Ctx::Thread, "insert");
        let hint = if insert { "Message…".to_string() } else { format!("{} to write", ik.split(" / ").next().unwrap_or("i")) };
        Line::from(vec![if insert { "▏".fg(color) } else { " ".into() }, hint.fg(DIM)])
    } else {
        Line::from(vec![v.composer.clone().into(), if insert { "▏".fg(color) } else { "".into() }])
    };
    f.render_widget(Paragraph::new(text).block(Block::bordered().border_type(BorderType::Rounded).border_style(Style::new().fg(color)).title(label.fg(color))), comp);
}

fn subagent_body(f: &mut Frame, area: Rect, app: &App, v: &View, tid: usize, sid: usize) {
    let s = subagents().into_iter().find(|s| s.sid == sid).unwrap();
    let [head, log, comp] = Layout::vertical([Constraint::Length(3), Constraint::Fill(1), Constraint::Length(3)]).areas(area);
    let (hn, hc) = s.harness.tag();
    let k = |a| app.keys.keys_for(Ctx::Subagent, a).split(" / ").next().unwrap_or("").to_string();
    let mut acts = vec!["   ".into()];
    if s.live && s.can_stop {
        acts.push(format!(" {} Stop ", k("stop")).fg(Color::Black).bg(Color::Red));
        acts.push(" ".into());
    }
    if s.live && s.can_background {
        acts.push(format!(" {} Background ", k("background")).fg(Color::Black).bg(Color::Gray));
        acts.push(" ".into());
    }
    if s.live && s.can_steer {
        acts.push(" Steer ".fg(Color::Black).bg(ACCENT));
    }
    if !s.live {
        acts.push("finished · read only".fg(DIM));
    }
    f.render_widget(
        Paragraph::new(vec![
            Line::from(vec![if s.live { " ● ".fg(Color::Yellow) } else { " ✓ ".fg(Color::Green) }, format!(" {hn} ").fg(Color::Black).bg(hc), " subagent of ".fg(DIM), trunc(app.thread(tid).title, area.width as usize - 24).bold()]),
            Line::from(acts),
            Line::from(""),
        ]),
        head,
    );
    f.render_widget(Paragraph::new(thread_log(app, tid, log.width as usize, Some(sid))), log);
    let (label, c) = if s.live && s.can_steer { (" steer this subagent directly ".to_string(), ACCENT) } else { (format!(" via parent → “{}” ", trunc(app.thread(tid).title, 24)), Color::Yellow) };
    let text = if v.composer.is_empty() { Line::from(vec!["▏".fg(c), "Message…".fg(DIM)]) } else { Line::from(vec![v.composer.clone().into(), "▏".fg(c)]) };
    f.render_widget(Paragraph::new(text).block(Block::bordered().border_type(BorderType::Rounded).border_style(Style::new().fg(c)).title(label.fg(c))), comp);
}

fn terminal_body(f: &mut Frame, area: Rect, id: usize) {
    let t = terminals().into_iter().find(|t| t.id == id).unwrap();
    let mut lines: Vec<Line> = t.lines.iter().map(|l| Line::from(l.to_string())).collect();
    if t.failed {
        lines.push(Line::from(""));
        lines.push(Line::from(vec![" Setup failed ".fg(Color::Black).bg(Color::Red), "  ".into(), " r Retry ".fg(Color::Black).bg(Color::Yellow), " ".into(), " c Continue anyway ".fg(Color::Black).bg(Color::Gray)]));
    }
    f.render_widget(Paragraph::new(lines).bg(Color::Rgb(15, 15, 15)), area);
}

fn settings_body(f: &mut Frame, area: Rect, app: &App, v: &View) {
    let nar = narrow(area);
    let [tabs, body] = Layout::vertical([Constraint::Length(2), Constraint::Fill(1)]).areas(area);
    let titles: Vec<&str> = if nar { vec!["Env", "Project", "Profiles", "Device"] } else { vec!["Environment: devbox", "Project: hame", "Harness profiles", "This Device"] };
    f.render_widget(Tabs::new(titles).select(v.tab).highlight_style(Style::new().fg(Color::Black).bg(ACCENT)).divider("│"), tabs);
    let rows: Vec<(String, String, Span<'static>)> = match v.tab {
        0 | 1 => env_settings()
            .into_iter()
            .map(|(k, val, src)| {
                let (src, val) = if v.tab == 1 && app.overrides.contains(k) { ("project: hame", if k == "worktrees.setup_command" { val } else { "(override)" }) } else if src.starts_with("project") { ("environment", "mise install") } else { (src, val) };
                let c = match src {
                    "default" => DIM,
                    "environment" => Color::LightBlue,
                    _ => Color::Yellow,
                };
                (k.to_string(), val.to_string(), format!("● {src}").fg(c))
            })
            .collect(),
        2 => profiles().into_iter().map(|(n, d)| (n.to_string(), d.to_string(), "stead.toml".fg(DIM))).collect(),
        _ => device_prefs()
            .into_iter()
            .enumerate()
            .map(|(i, (k, val, _))| {
                let mark = match app.device_keep.get(&i) {
                    Some(true) => "keep".fg(Color::Green),
                    Some(false) => "drop".fg(Color::Red),
                    None => "? decide".fg(Color::Yellow),
                };
                (k.to_string(), val.to_string(), mark)
            })
            .collect(),
    };
    let note = match v.tab {
        0 => "stead.toml on devbox (mise writes its keys into the same file).",
        1 => "Effective values here. o adds a Project override, x clears it.",
        2 => "Harness profiles live in [profiles.<slug>].",
        _ => "client.toml on this Device: how hame looks here. Space marks keep/drop.",
    };
    let [n, t] = Layout::vertical([Constraint::Length(if nar { 3 } else { 2 }), Constraint::Fill(1)]).areas(body);
    f.render_widget(Paragraph::new(wrap(note, n.width as usize - 2).into_iter().map(|l| Line::from(format!(" {l}").fg(DIM))).collect::<Vec<_>>()), n);
    if nar {
        let mut lines = vec![];
        for (i, (k, val, src)) in rows.into_iter().enumerate() {
            let bg = if i == v.sel { SEL } else { Color::Reset };
            lines.push(Line::from(format!(" {}", trunc(&k, t.width as usize - 2)).bold()).bg(bg));
            lines.push(Line::from(vec![format!("   {} ", trunc(&val, t.width as usize - 16)).into(), src]).bg(bg));
        }
        f.render_widget(Paragraph::new(lines), t);
        return;
    }
    let hdr = match v.tab {
        0 | 1 => ["KEY", "VALUE", "FROM"],
        2 => ["PROFILE", "HARNESS · MODEL · APPROVALS", "STORED IN"],
        _ => ["PREFERENCE (client.toml)", "VALUE", "IN v1?"],
    };
    let rows: Vec<Row> = rows.into_iter().enumerate().map(|(i, (k, val, src))| {
        let r = Row::new(vec![Cell::from(k), Cell::from(val), Cell::from(src)]);
        if i == v.sel { r.style(Style::new().bg(SEL)) } else { r }
    }).collect();
    f.render_widget(Table::new(rows, [Constraint::Percentage(40), Constraint::Percentage(40), Constraint::Fill(1)]).header(Row::new(hdr).bold()), t);
}

fn diff_body(f: &mut Frame, area: Rect, app: &App, v: &View, id: usize) {
    let nar = narrow(area);
    let [tabs, body] = Layout::vertical([Constraint::Length(2), Constraint::Fill(1)]).areas(area);
    let titles: Vec<&str> = if nar { vec!["Turn", "Thread", "Dirty", "Branch"] } else { vec!["1 This turn", "2 Whole Thread", "3 Uncommitted", "4 Branch vs main"] };
    f.render_widget(Tabs::new(titles).select(v.tab).highlight_style(Style::new().fg(Color::Black).bg(ACCENT)).divider("│"), tabs);
    let fl = [("M", "crates/stead/src/worktree.rs", "+22 −6"), ("M", "crates/stead/src/holder.rs", "+4 −1"), ("A", "tests/worktree.rs", "+61"), ("M", "Cargo.lock", "collapsed")];
    let [files, hunks] = if nar { Layout::vertical([Constraint::Length(6), Constraint::Fill(1)]).areas(body) } else { Layout::horizontal([Constraint::Length(34), Constraint::Fill(1)]).areas(body) };
    let mut lines = vec![Line::from(format!(" {} · {}", app.thread(id).branch, ["turn 6", "turns 1–6", "working tree", "main...HEAD"][v.tab]).fg(DIM))];
    if v.tab == 1 && !nar {
        lines.push(Line::from(" turn 3 merged · turn 5 pulled".fg(Color::LightMagenta)));
    }
    for (i, (s, p, d)) in fl.iter().enumerate() {
        let l = Line::from(vec![format!(" {s} ").fg(if *s == "A" { Color::Green } else { Color::Yellow }), trunc(p, (files.width as usize).saturating_sub(14)).into(), format!(" {d}").fg(DIM)]);
        lines.push(if i == v.sel { l.bg(SEL) } else { l });
    }
    let b = if nar { Block::new().borders(Borders::BOTTOM) } else { Block::new().borders(Borders::RIGHT) };
    f.render_widget(Paragraph::new(lines).block(b.border_style(Style::new().fg(DIM))), files);
    f.render_widget(Paragraph::new(hunk()), hunks);
}

fn external_body(f: &mut Frame, area: Rect, title: &str, kind: &str) {
    let body = match kind {
        "takeover" => vec![
            Line::from(" ✻ Claude Code  (native TUI, Takeover)".fg(Color::Rgb(217, 119, 87))),
            Line::from(""),
            Line::from(" > /cost".fg(Color::White)),
            Line::from("   Total cost: $1.84".fg(DIM)),
            Line::from(""),
            Line::from(" stead catches up the Thread log and marks these".fg(DIM)),
            Line::from(" items “during Takeover”. Esc returns (prototype).".fg(DIM)),
        ],
        "editor" => (1..12).map(|i| Line::from(vec![format!("{:>4} ", 80 + i).fg(DIM), if i == 8 { "    self.holders.wait_exit(wt.holders()).await?;".into() } else { "~".fg(Color::Blue) }])).collect(),
        _ => vec![Line::from("delta: crates/stead/src/worktree.rs".fg(Color::LightBlue)), Line::from("+ self.holders.wait_exit(wt.holders()).await?;".fg(Color::Green))],
    };
    let [t, b] = Layout::vertical([Constraint::Length(1), Constraint::Fill(1)]).areas(area);
    f.render_widget(Line::from(format!(" $ {title}").fg(Color::Yellow)), t);
    f.render_widget(Paragraph::new(body).bg(Color::Rgb(15, 15, 15)), b);
}

// ---------------- overlays ----------------

fn draw_picker(f: &mut Frame, area: Rect, app: &App, p: &crate::Picker) {
    let items = app.picker_items(p);
    let title = match &p.kind {
        PickerKind::GoTo if app.is_t() => " Command palette ".to_string(),
        PickerKind::GoTo => " Go to ".to_string(),
        PickerKind::NewEnv => " New thread 1/3 · Environment ".to_string(),
        PickerKind::NewProject(e) => format!(" New thread 2/3 · Project on {e} "),
        PickerKind::NewProfile(..) => " New thread 3/3 · Harness profile ".to_string(),
        PickerKind::Files => " Files · opens $EDITOR +line ".to_string(),
        PickerKind::Slash { skills_only: true } => " Skills ($) ".to_string(),
        PickerKind::Slash { .. } => " / hame · harness · skills ".to_string(),
    };
    let nar = narrow(area);
    let w = if nar { area.width } else { area.width.min(76) };
    let h = (items.len() as u16 + 4).min(area.height.saturating_sub(2)).max(5);
    let r = Rect { x: area.x + (area.width.saturating_sub(w)) / 2, y: area.y + if nar { 0 } else { 2.min(area.height.saturating_sub(h)) }, width: w, height: h };
    f.render_widget(Clear, r);
    let b = Block::bordered().border_type(BorderType::Rounded).border_style(Style::new().fg(ACCENT)).title(title.bold());
    let inner = b.inner(r);
    f.render_widget(b, r);
    let mut lines = vec![Line::from(vec!["› ".fg(ACCENT), p.query.clone().into(), "▏".fg(ACCENT)]), Line::from("")];
    let start = p.sel.saturating_sub(inner.height.saturating_sub(3) as usize);
    let aw = if nar { (w as usize).saturating_sub(4) } else { 30 };
    for (i, (a, d, _)) in items.iter().enumerate().skip(start) {
        let mut spans = vec![format!(" {:<aw$}", trunc(a, aw)).into()];
        if !nar {
            spans.push(format!(" {}", trunc(d, (w as usize).saturating_sub(36))).fg(DIM));
        }
        let l = Line::from(spans);
        lines.push(if i == p.sel { l.bg(SEL) } else { l });
    }
    f.render_widget(Paragraph::new(Text::from(lines)), inner);
}

/// `?`: every binding that applies right now, grouped by context, from the live keymap.
fn draw_help(f: &mut Frame, area: Rect, app: &App, v: &View) {
    let nar = narrow(area);
    let r = if nar { area } else { centered(Rect { y: area.y + 1, height: area.height.saturating_sub(2), ..area }, 100) };
    f.render_widget(Clear, r);
    let b = Block::bordered().border_type(BorderType::Rounded).border_style(Style::new().fg(Color::Yellow)).title(format!(" Keys · {} · preset {:?} · {} ", obj_kind(&v.obj), app.keys.preset, app.keys.source).bold()).title_bottom(" j/k scroll · any other key closes ".fg(DIM));
    let inner = b.inner(r);
    f.render_widget(b, r);
    let mut lines: Vec<Line> = vec![];
    if !app.keys.overridden.is_empty() {
        lines.push(Line::from(format!(" overrides: {}", app.keys.overridden.join(", ")).fg(Color::Yellow)));
    }
    let kw = if nar { 12 } else { 22 };
    for ctx in app.chain() {
        let defs: Vec<_> = DEFS.iter().filter(|d| d.ctx == ctx).filter(|d| !app.keys.keys_for(ctx, d.id).is_empty()).collect();
        if defs.is_empty() {
            continue;
        }
        lines.push(Line::from(""));
        lines.push(Line::from(format!(" {} ", ctx.name()).fg(Color::Black).bg(Color::Yellow).bold()));
        for d in defs {
            let k = app.keys.keys_for(ctx, d.id);
            lines.push(Line::from(vec![format!(" {:<kw$}", trunc(&k, kw)).fg(ACCENT), format!(" {}", d.desc).into()]));
        }
    }
    lines.push(Line::from(""));
    lines.push(Line::from(format!(" Remap any action in ~/.config/hame/keys.toml: [{}] action = \"key\"", app.chain()[0].name()).fg(DIM)));
    f.render_widget(Paragraph::new(lines).scroll((v.help_scroll, 0)), inner);
}

fn trunc(s: &str, n: usize) -> String {
    if s.chars().count() <= n {
        s.to_string()
    } else {
        let mut t: String = s.chars().take(n.saturating_sub(1)).collect();
        t.push('…');
        t
    }
}
