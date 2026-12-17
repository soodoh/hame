//! PROTOTYPE rendering for the T3-style layout. Every clickable thing registers a hit box.

use crate::config::{Segment, Style as LineStyle, Where};
use crate::data::*;
use crate::keymap::{Ctx, DEFS};
use crate::tabs::{Leaf, Node, Tab};
use crate::{App, Focus, Hit, Mux, Obj, PickerKind, Target, Variant, View, MODES};
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style, Stylize};
use ratatui::text::{Line, Span, Text};
use ratatui::widgets::{Block, BorderType, Borders, Cell, Clear, Paragraph, Row, Table, Tabs};
use ratatui::Frame;

const DIM: Color = Color::DarkGray;
const ACCENT: Color = Color::Cyan;
const SEL: Color = Color::Rgb(50, 50, 80);
const PANEL: Color = Color::Rgb(22, 22, 26);
const CHIP: Color = Color::Rgb(40, 40, 48);
pub const NARROW: u16 = 80;
pub const PHONE_W: u16 = 46;

pub fn focused_width(app: &App, term_w: u16) -> u16 {
    let w = if app.phone { PHONE_W } else { term_w };
    match app.mux {
        Mux::None => w,
        Mux::Herdr => w.saturating_sub(24) * 2 / (app.panes.len() as u16 + 1),
        Mux::Tmux => w * 2 / (app.panes.len() as u16 + 1),
    }
}

fn hit(app: &App, r: Rect, h: Hit) {
    app.hits.borrow_mut().push((r, h));
}

pub fn draw(f: &mut Frame, app: &App) {
    app.hits.borrow_mut().clear();
    app.pane_rects.borrow_mut().clear();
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
    f.render_widget(
        Line::from(vec![
            " PROTOTYPE ".bold().fg(Color::Black).bg(Color::Yellow),
            format!(" F2 terminals: {} ", match app.variant { Variant::Tabs => "T tabs", Variant::Panes => "P panes", Variant::Drawer => "D drawer" }).fg(Color::Black).bg(Color::LightGreen).bold(),
            format!(" F9 Alt in terminal: {} ", if app.alt_passthrough { "program" } else { "hame" }).fg(Color::Black).bg(Color::Gray),
            format!(" F5 keys: {:?} ", app.keys.preset).fg(Color::Black).bg(Color::DarkGray),
            format!(" F6 phone: {} ", if app.phone { "on" } else { "off" }).fg(Color::Black).bg(Color::Gray),
            format!(" F7 statusline: {} ", app.ui.name).fg(Color::Black).bg(Color::DarkGray),
            format!(" F8 vim mode: {:?} ", app.ui.mode_where).fg(Color::Black).bg(Color::Gray),
        ]),
        bar,
    );
}

// ---------------- multiplexer chrome (fake) ----------------

fn split(area: Rect, n: usize) -> Vec<Rect> {
    let cs: Vec<Constraint> = (0..n).map(|i| if i == 0 { Constraint::Fill(2) } else { Constraint::Fill(1) }).collect();
    Layout::horizontal(cs).split(area).to_vec()
}

fn draw_herdr(f: &mut Frame, area: Rect, app: &App) {
    let [side, rest] = Layout::horizontal([Constraint::Length(if app.phone { 0 } else { 24 }), Constraint::Fill(1)]).areas(area);
    let mut lines = vec![Line::from(" herdr".bold().fg(Color::LightGreen)), Line::from(" ▾ ws hame".fg(Color::White))];
    for (i, v) in app.panes.iter().enumerate() {
        let mark = if i == app.focus { "▶" } else { " " };
        lines.push(Line::from(format!("   {mark}{} {}", i + 1, trunc(&app.obj_title(&v.obj), 16))));
    }
    lines.push(Line::from(" ▸ ws hame · wt/cleanup-race".fg(DIM)));
    f.render_widget(Paragraph::new(lines).block(Block::new().borders(Borders::RIGHT).border_style(Style::new().fg(DIM))), side);
    for (i, (r, v)) in split(rest, app.panes.len()).into_iter().zip(&app.panes).enumerate() {
        let b = Block::bordered().border_type(BorderType::Rounded).border_style(Style::new().fg(if i == app.focus { Color::LightGreen } else { DIM }));
        let inner = b.inner(r);
        f.render_widget(b, r);
        draw_view(f, inner, app, v, i == app.focus);
    }
}

fn draw_tmux(f: &mut Frame, area: Rect, app: &App) {
    let [panes, status] = Layout::vertical([Constraint::Fill(1), Constraint::Length(1)]).areas(area);
    for (i, (r, v)) in split(panes, app.panes.len()).into_iter().zip(&app.panes).enumerate() {
        let b = Block::new().borders(if i + 1 < app.panes.len() { Borders::RIGHT } else { Borders::NONE }).border_style(Style::new().fg(if i == app.focus { Color::Green } else { DIM }));
        let inner = b.inner(r);
        f.render_widget(b, r);
        draw_view(f, inner, app, v, i == app.focus);
    }
    f.render_widget(Line::from(" [hame] 0:hame* 1:zsh-".fg(Color::Black).bg(Color::Green)).bg(Color::Green), status);
}

// ---------------- one View ----------------

fn draw_view(f: &mut Frame, area: Rect, app: &App, v: &View, focused: bool) {
    match &v.obj {
        Obj::External(t, k) => external_body(f, area, t, k),
        Obj::Terminal(id) if app.mux != Mux::None => terminal_body(f, area, *id),
        _ => shell(f, area, app, v, focused),
    }
    if focused {
        if v.options.is_some() {
            draw_options(f, area, app, v);
        }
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

/// The global bar, herdr/tmux style: project, this thread's place and tabs, attention, prefix.
/// Which region has focus is shown where it lives (border, gutter, cursor), not here.
fn footer(app: &App, area: Rect, focused: bool) -> Line<'static> {
    if !focused {
        return Line::from("");
    }
    let (pname, penv, _) = crate::PROJECTS[app.project];
    let mut spans: Vec<Span> = vec![format!(" {pname} ").fg(Color::Black).bg(Color::Gray).bold(), format!(" ◉ {penv} ").fg(DIM)];
    let order = app.thread_order();
    if let Obj::Thread(id) = app.v().obj {
        let pos = order.iter().position(|t| *t == id).map(|p| p + 1).unwrap_or(0);
        spans.push(format!(" {pos}/{} ", order.len()).fg(DIM));
        let l = app.layout_of(id);
        let conv_on = app.conv_focused(id);
        for (i, t) in l.tabs.iter().enumerate() {
            let on = if i == 0 { conv_on } else { !conv_on && l.active == i };
            let label = if i == 0 { " conversation ".to_string() } else { format!(" ▣ {} ", tab_title(app, t)) };
            spans.push(if on { label.fg(Color::Black).bg(ACCENT) } else { label.fg(Color::Gray).bg(CHIP) });
        }
    } else {
        spans.push(format!(" {} ", app.obj_title(&app.v().obj)).fg(Color::Black).bg(ACCENT));
    }
    let prefix = app.pending.first().map(crate::keymap::show_key).filter(|k| k == "C-Space" || k == "C-z");
    let mut right: Vec<Span> = vec![];
    if prefix.is_some() {
        right.push(" PREFIX ".fg(Color::Black).bg(Color::Yellow).bold());
        right.push(" ".into());
    }
    if !app.inbox.is_empty() {
        right.push(format!(" ◆ {} ", app.inbox.len()).fg(Color::Magenta));
    }
    right.push(format!(" {} keys ", app.first_key(Ctx::Global, "help")).fg(DIM));
    let used: usize = spans.iter().chain(right.iter()).map(|s| s.width()).sum();
    spans.push(" ".repeat((area.width as usize).saturating_sub(used)).into());
    spans.extend(right);
    Line::from(spans)
}

fn shell(f: &mut Frame, area: Rect, app: &App, v: &View, focused: bool) {
    let nar = narrow(area);
    let [content, foot] = Layout::vertical([Constraint::Fill(1), Constraint::Length(1)]).areas(area);
    f.render_widget(footer(app, area, focused), foot);
    let threadish = matches!(v.obj, Obj::Thread(_));
    if nar {
        if v.focus == Focus::Sidebar {
            sidebar(f, content, app, v, true);
        } else if app.diff && threadish {
            right_panel(f, content, app, v);
        } else {
            main_col(f, content, app, v, true);
        }
        return;
    }
    let show_side = app.sidebar_shown || v.focus == Focus::Sidebar;
    let show_panel = app.diff && threadish && content.width >= 120;
    let [side, main, panel] = Layout::horizontal([Constraint::Length(if show_side { 34 } else { 0 }), Constraint::Fill(1), Constraint::Percentage(if show_panel { 38 } else { 0 })]).areas(content);
    if show_side {
        sidebar(f, side, app, v, false);
    }
    main_col(f, main, app, v, false);
    if show_panel {
        right_panel(f, panel, app, v);
    }
}

// ---------------- sidebar ----------------

fn sidebar(f: &mut Frame, area: Rect, app: &App, v: &View, sheet: bool) {
    let focused = v.focus == Focus::Sidebar;
    f.render_widget(Block::new().bg(PANEL), area);
    let b = Block::new().borders(if sheet { Borders::NONE } else { Borders::RIGHT }).border_style(Style::new().fg(if focused { Color::LightMagenta } else { Color::Rgb(45, 45, 55) })).bg(PANEL);
    let inner = b.inner(area);
    f.render_widget(b, area);
    let entries = app.sidebar_entries();
    let w = inner.width as usize;
    let [head, list, foot] = Layout::vertical([Constraint::Length(5), Constraint::Fill(1), Constraint::Length(6)]).areas(inner);

    let (pname, penv, _) = crate::PROJECTS[app.project];
    let mut hl = vec![Line::from(vec![format!(" {pname} ▾ ").fg(Color::Black).bg(Color::Gray).bold(), format!(" ◉ {penv}").fg(DIM)]), Line::from("")];
    hit(app, Rect { height: 1, ..head }, Hit::Toggle("project"));
    let mut rows: Vec<(Line, usize)> = vec![];
    let mut bottom: Vec<(Line, usize)> = vec![];
    for (i, e) in entries.iter().enumerate() {
        let selected = focused && i == v.side_sel;
        let current = matches!(&e.target, Target::Obj(o) if *o == v.obj);
        let bg = if selected { SEL } else if current { Color::Rgb(38, 38, 50) } else { PANEL };
        let bar = || if selected { "▌".fg(Color::LightMagenta) } else if current { "▌".fg(ACCENT) } else { " ".into() };
        match e.section {
            "top" => {
                let (g, c) = match e.kind {
                    "needs" => ("◆", Color::Magenta),
                    _ if e.title == "Search" => ("⌕", Color::Gray),
                    _ => ("+", ACCENT),
                };
                let meta = if sheet && e.kind != "needs" { String::new() } else { e.meta.clone() };
                let pad = w.saturating_sub(e.title.chars().count() + meta.chars().count() + 5);
                let mc = if e.kind == "needs" { Color::Magenta } else { DIM };
                hl.push(Line::from(vec![bar(), format!("{g} ").fg(c), e.title.clone().fg(Color::White), " ".repeat(pad).into(), meta.fg(mc), " ".into()]).bg(bg));
                hit(app, Rect { x: head.x, y: head.y + 2 + i as u16, width: head.width, height: 1 }, Hit::SideRow(i));
            }
            "bottom" => {
                let g = match e.title.as_str() {
                    "Workflows" => "▶",
                    "Pull requests" => "⇅",
                    "Issues" => "◎",
                    "Usage" => "▤",
                    _ => "⚙",
                };
                let extra = if e.title == "Workflows" { "  1 parked".fg(Color::Magenta) } else { "".into() };
                bottom.push((Line::from(vec![bar(), format!("{g} ").fg(Color::Gray), e.title.clone().fg(if current { Color::White } else { Color::Gray }), extra]).bg(bg), i));
            }
            sec => {
                if e.kind == "empty" {
                    rows.push((Line::from(""), usize::MAX));
                    rows.push((Line::from(vec![bar(), e.title.clone().fg(DIM)]).bg(bg), i));
                    rows.push((Line::from(vec![bar(), format!("{} start one", app.first_key(Ctx::Global, "new_thread")).fg(DIM)]).bg(bg), i));
                    continue;
                }
                if e.kind == "group" {
                    // a tinted band with a chevron; Enter or a click folds it, and the fold sticks
                    let open = !app.collapsed.contains(sec);
                    if !rows.is_empty() {
                        rows.push((Line::from(""), usize::MAX));
                    }
                    let count = format!("{} ", e.meta);
                    let head_bg = if selected { SEL } else { Color::Rgb(36, 36, 48) };
                    rows.push((Line::from(vec![bar(), format!("{} ", if open { "▾" } else { "▸" }).fg(Color::Gray), sec.to_uppercase().bold().fg(Color::White), " ".repeat(w.saturating_sub(sec.len() + count.len() + 3)).into(), count.fg(Color::Gray)]).bg(head_bg), i));
                    continue;
                }
                let Target::Obj(Obj::Thread(id)) = e.target else { continue };
                let t = app.thread(id);
                if sec == "Settled" {
                    // T3-style: settled threads are one quiet line each
                    let title_w = w.saturating_sub(t.age.len() + 5);
                    let fg = if current || selected { Color::Gray } else { DIM };
                    rows.push((Line::from(vec![bar(), "  ".into(), format!("{:<title_w$}", trunc(t.title, title_w)).fg(fg), format!(" {} ", t.age).fg(DIM)]).bg(bg), i));
                    continue;
                }
                let look = &app.ui.looks[t.harness.tag().0];
                let (word, sc) = status_word(t.status);
                let title_w = w.saturating_sub(t.age.len() + 5);
                if rows.last().is_some_and(|(_, j)| *j != usize::MAX && entries.get(*j).is_some_and(|x| x.kind == "thread")) {
                    rows.push((Line::from(""), usize::MAX));
                }
                rows.push((Line::from(vec![bar(), format!("{} ", look.icon).fg(look.color), format!("{:<title_w$}", trunc(t.title, title_w)).fg(if current || selected { Color::White } else { Color::Gray }).bold(), format!(" {} ", t.age).fg(DIM)]).bg(bg), i));
                let (g, gc) = t.status.glyph();
                let mut l2 = vec![bar(), "  ".into(), format!("{g} ").fg(gc)];
                if !word.is_empty() {
                    l2.push(format!("{word} · ").fg(sc));
                }
                l2.push(format!("{} ", t.env).fg(DIM));
                let mut badges: Vec<Span> = vec![];
                if id == 1 {
                    badges.extend(["▣1 ".fg(DIM), "◇2 ".fg(DIM), "#57 ".fg(Color::Green)]);
                }
                if id == 3 {
                    badges.push("▣✗ ".fg(Color::Red));
                }
                if app.inbox.iter().any(|n| n.thread == Some(id)) {
                    badges.push("◆ ".fg(Color::Magenta));
                }
                let used: usize = l2.iter().chain(badges.iter()).map(|s| s.width()).sum();
                l2.push(" ".repeat(w.saturating_sub(used)).into());
                l2.extend(badges);
                rows.push((Line::from(l2).bg(bg), i));
            }
        }
    }
    f.render_widget(Paragraph::new(hl), head);
    let sel_line = rows.iter().position(|(_, i)| *i == v.side_sel).unwrap_or(0) as u16;
    let scroll = sel_line.saturating_sub(list.height.saturating_sub(4)) as usize;
    for (n, (_, i)) in rows.iter().enumerate().skip(scroll).take(list.height as usize) {
        if *i != usize::MAX {
            hit(app, Rect { x: list.x, y: list.y + (n - scroll) as u16, width: list.width, height: 1 }, Hit::SideRow(*i));
        }
    }
    f.render_widget(Paragraph::new(rows.into_iter().map(|(l, _)| l).collect::<Vec<_>>()).scroll((scroll as u16, 0)), list);
    let mut fl = vec![Line::from("─".repeat(w).fg(Color::Rgb(45, 45, 55)))];
    for (n, (l, i)) in bottom.into_iter().enumerate() {
        hit(app, Rect { x: foot.x, y: foot.y + 1 + n as u16, width: foot.width, height: 1 }, Hit::SideRow(i));
        fl.push(l);
    }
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

// ---------------- main column ----------------

fn header(f: &mut Frame, area: Rect, app: &App, v: &View) {
    let nar = narrow(area);
    let mut spans: Vec<Span> = vec![];
    if nar || !app.sidebar_shown {
        spans.push(" ≡ ".fg(Color::Gray));
        hit(app, Rect { width: 3, ..area }, Hit::Toggle("sidebar"));
    }
    match &v.obj {
        Obj::Thread(id) => {
            let t = app.thread(*id);
            if !nar {
                spans.push(" hame ".fg(Color::Gray));
                spans.push("/ ".fg(DIM));
                if *id == 1 {
                    spans.push("Refactor holder spool / ".fg(DIM));
                }
            }
            spans.push(trunc(t.title, (area.width as usize).saturating_sub(if nar { 18 } else { 70 })).bold());
        }
        o => spans.push(format!(" {}", app.obj_title(o)).bold()),
    }
    if matches!(v.obj, Obj::Thread(_)) {
        let toggles = [("details", app.details, "i"), ("terminal", app.drawer, ">_"), ("diff", app.diff, "±")];
        let right_w: usize = toggles.iter().map(|(n, _, s)| if nar { s.len() + 3 } else { n.len() + 3 }).sum();
        let used: usize = spans.iter().map(|s| s.width()).sum();
        let pad = (area.width as usize).saturating_sub(used + right_w);
        spans.push(" ".repeat(pad).into());
        let mut x = area.x + (used + pad) as u16;
        for (name, on, s) in toggles {
            let label = if nar { s.to_string() } else { name.to_string() };
            let wdt = label.len() as u16 + 2;
            hit(app, Rect { x, y: area.y, width: wdt, height: 1 }, Hit::Toggle(name));
            x += wdt + 1;
            spans.push(format!(" {label} ").fg(if on { Color::Black } else { Color::Gray }).bg(if on { ACCENT } else { CHIP }));
            spans.push(" ".into());
        }
    }
    f.render_widget(Line::from(spans), area);
}

fn main_col(f: &mut Frame, area: Rect, app: &App, v: &View, nar: bool) {
    if let Obj::Thread(id) = v.obj {
        return thread_col(f, area, app, v, id, nar);
    }
    let drawer_h = if app.drawer && matches!(v.obj, Obj::Thread(_)) { if nar { 7 } else { 9 } } else { 0 };
    let [head, rule, body, drawer] = Layout::vertical([Constraint::Length(1), Constraint::Length(1), Constraint::Fill(1), Constraint::Length(drawer_h)]).areas(area);
    header(f, head, app, v);
    f.render_widget(Line::from("─".repeat(area.width as usize).fg(Color::Rgb(40, 40, 48))), rule);
    let pad = if nar { 0 } else { 2 };
    let inner = Rect { x: body.x + pad, width: body.width.saturating_sub(pad * 2), ..body };
    match &v.obj {
        Obj::Thread(id) => thread(f, body, app, v, *id, nar),
        Obj::Draft => draft(f, body, app, v, nar),
        Obj::Inbox => inbox_body(f, inner, app, v),
        Obj::Settings => settings_body(f, inner, app, v),
        Obj::Workflows => workflows_body(f, inner, v),
        Obj::Subagent(tid, sid) => subagent_body(f, inner, app, v, *tid, *sid),
        Obj::Terminal(id) => terminal_body(f, inner, *id),
        Obj::External(t, k) => external_body(f, inner, t, k),
    }
    if drawer_h > 0 {
        drawer_t(f, drawer, nar);
    }
    if app.details && matches!(v.obj, Obj::Thread(_)) {
        details_card(f, body, app, v);
    }
}

fn centered(area: Rect, max: u16) -> Rect {
    let w = area.width.min(max);
    Rect { x: area.x + (area.width - w) / 2, width: w, ..area }
}

fn draft(f: &mut Frame, body: Rect, app: &App, v: &View, nar: bool) {
    let col = centered(body, 100);
    let sl = app.ui.lines.len() as u16;
    let [_, title, comp, status, _] = Layout::vertical([Constraint::Length(body.height.saturating_sub(6 + sl) / 2), Constraint::Length(2), Constraint::Length(3), Constraint::Length(sl), Constraint::Fill(1)]).areas(col);
    f.render_widget(Line::from("What should we work on in hame?").bold().centered(), title);
    composer(f, comp, app, v, "Describe the task · / commands · @ files", ACCENT);
    statusline(f, status, app, 0, nar);
}

/// The composer: text with a cursor, the vim mode where the config puts it, focus by colour.
fn composer(f: &mut Frame, r: Rect, app: &App, v: &View, placeholder: &str, c: Color) {
    hit(app, r, Hit::Composer);
    let focused = v.focus == Focus::Composer && v.options.is_none() && v.picker.is_none();
    let look = app.mode_label().map(|m| app.ui.modes[m].clone());
    let mut spans: Vec<Span> = vec![];
    if let (Some(l), Where::ComposerPrefix) = (&look, app.ui.mode_where) {
        spans.push(format!("{} ", l.text).fg(l.color));
    }
    let chars: Vec<char> = v.text.chars().collect();
    let block_cursor = focused && v.normal;
    if chars.is_empty() {
        if block_cursor {
            spans.push(" ".bg(Color::Gray));
        } else if focused {
            spans.push("▏".fg(c));
        }
        spans.push(placeholder.to_string().fg(DIM));
    } else {
        let cur = v.cur.min(chars.len());
        spans.push(chars[..cur].iter().collect::<String>().into());
        if block_cursor {
            spans.push(chars.get(cur).map(|c| c.to_string()).unwrap_or(" ".into()).fg(Color::Black).bg(Color::Gray));
            spans.push(chars.iter().skip(cur + 1).collect::<String>().into());
        } else {
            if focused {
                spans.push("▏".fg(c));
            }
            spans.push(chars[cur..].iter().collect::<String>().into());
        }
    }
    let border = if focused { c } else { Color::Rgb(70, 70, 80) };
    let mut b = Block::bordered().border_type(BorderType::Rounded).border_style(Style::new().fg(border));
    if let (Some(l), Where::ComposerBorder) = (&look, app.ui.mode_where) {
        b = b.title_bottom(Line::from(format!(" {} ", l.text).fg(Color::Black).bg(l.color)).right_aligned());
    }
    if v.focus != Focus::Composer {
        b = b.title_bottom(Line::from(format!(" {} or click to type ", app.first_key(Ctx::Timeline, "write"))).fg(DIM).right_aligned());
    }
    f.render_widget(Paragraph::new(Line::from(spans)).block(b), r);
}

// ---------------- the statusline under the composer ----------------

/// One segment's spans and, if clicking it should open the options popup, which row.
fn seg_spans(app: &App, id: usize, s: &Segment) -> Option<(Vec<Span<'static>>, Option<usize>)> {
    let o = app.opts_for(id);
    let h = app.harness_of(id);
    let look = &app.ui.looks[h.tag().0];
    let model = app.model_of(id);
    let col = s.color;
    let fmt = |default: &str| s.format.clone().unwrap_or_else(|| default.to_string());
    let text = |t: String, c: Color| vec![Span::raw(t).fg(col.unwrap_or(c))];
    let usage = || -> Vec<Span<'static>> {
        let (picon, five, week) = usage_for(model, h);
        let mut u = vec![format!("{picon} ").fg(Color::Gray), format!("({five}").fg(col.unwrap_or(Color::Gray))];
        if let Some(w) = week {
            u.push(format!(" {w}").fg(DIM));
        }
        u.push(")".fg(col.unwrap_or(Color::Gray)));
        u
    };
    Some(match s.kind.as_str() {
        "model" => {
            let mut v: Vec<Span> = vec![];
            for (i, part) in fmt("{icon} {model}").split('{').enumerate() {
                if i == 0 {
                    if !part.is_empty() {
                        v.push(part.to_string().into());
                    }
                    continue;
                }
                let (key, rest) = part.split_once('}').unwrap_or((part, ""));
                match key {
                    "icon" => v.push(format!("{}{}", look.icon, if look.label.is_empty() { String::new() } else { format!(" {}", look.label) }).fg(look.color)),
                    "model" => v.push(model.split(" (").next().unwrap_or(model).to_string().fg(col.unwrap_or(Color::White))),
                    "usage" => v.extend(usage()),
                    _ => {}
                }
                if !rest.is_empty() {
                    v.push(rest.to_string().into());
                }
            }
            (v, Some(1))
        }
        "effort" => {
            let e = app.effort_of(id);
            if e == "default" {
                return None;
            }
            let c = match e {
                "max" | "xhigh" => Color::LightMagenta,
                "high" => Color::LightBlue,
                _ => Color::Gray,
            };
            (text(fmt("\u{F0EB} {effort}").replace("{effort}", e), c), Some(2))
        }
        // Mode shows only when it isn't the default.
        "mode" => {
            let (icon, label, c) = match o.mode {
                0 => return None,
                1 => ("⏵⏵", "accept edits", Color::Yellow),
                2 => ("⏸", "plan", Color::LightCyan),
                _ => ("⚠", "full access", Color::LightRed),
            };
            // `format = "{icon}"` gives the compact, icon-and-colour-only chip
            (vec![fmt("{icon} {label}").replace("{icon}", icon).replace("{label}", label).trim().to_string().fg(col.unwrap_or(c))], Some(3))
        }
        "usage" => (usage(), None),
        "context" => {
            let pct = if id == 1 { 62.4 } else { 18.0 };
            let c = if pct > 90.0 { Color::Red } else if pct > 70.0 { Color::Yellow } else { DIM };
            (text(fmt("\u{E70F} {pct}").replace("{pct}", &format!("{pct:.1}%")).replace("{window}", "200k"), c), None)
        }
        "git" => {
            let t = if id == 0 { "main" } else { app.thread(id).branch };
            let dirty = id == 1;
            let f = fmt("\u{F126} {branch} {staged}{unstaged}").replace("{branch}", t).replace("{staged}", if dirty { "+2 " } else { "" }).replace("{unstaged}", if dirty { "*3" } else { "" });
            (text(f.trim_end().to_string(), if dirty { Color::Yellow } else { Color::Green }), Some(5))
        }
        // A new thread chooses these (clickable). A running thread only reports them: no ▾.
        "env" => {
            if id == 0 {
                let (p, e, _) = crate::PROJECTS[o.project];
                (text(format!("◉ {p} · {e}"), Color::Gray), Some(4))
            } else {
                (text(format!("◉ {}", app.thread(id).env), DIM), None)
            }
        }
        "workspace" => {
            if id == 0 {
                (text(format!("\u{F126} {}", crate::CHECKOUTS[o.base]), Color::Gray), Some(5))
            } else {
                let b = app.thread(id).branch;
                (text(format!("\u{F126} {b}{}", if b.starts_with("wt/") { " · worktree" } else { "" }), DIM), None)
            }
        }
        "vim" => {
            if app.ui.mode_where != Where::Statusline {
                return None;
            }
            let l = &app.ui.modes[app.mode_label()?];
            (vec![l.text.clone().fg(l.color)], None)
        }
        other => (text(format!("{{{other}}}"), DIM), None),
    })
}

fn statusline(f: &mut Frame, area: Rect, app: &App, id: usize, nar: bool) {
    let cfg = &app.ui;
    for (li, segs) in cfg.lines.iter().enumerate() {
        if li as u16 >= area.height {
            break;
        }
        let r = Rect { y: area.y + li as u16, height: 1, ..area };
        let mut spans: Vec<Span> = vec![" ".into()];
        let mut x = r.x + 1;
        let mut first = true;
        for s in segs {
            let Some((sp, row)) = seg_spans(app, id, s) else { continue };
            let mut piece: Vec<Span> = vec![];
            if !first {
                match cfg.style {
                    LineStyle::Chips => piece.push(" ".into()),
                    LineStyle::Powerline => piece.push(format!(" {} ", cfg.separator).fg(Color::Indexed(244))),
                    LineStyle::Plain => piece.push(cfg.separator.clone().fg(DIM)),
                }
            }
            first = false;
            let sep_w: usize = piece.iter().map(|s| s.width()).sum();
            let content: Vec<Span> = if cfg.style == LineStyle::Chips {
                let mut c = vec![" ".bg(CHIP)];
                c.extend(sp.into_iter().map(|s| s.bg(CHIP)));
                c.push(if row.is_some() { " ▾ ".fg(DIM).bg(CHIP) } else { " ".bg(CHIP) });
                c
            } else {
                sp
            };
            let cw: usize = content.iter().map(|s| s.width()).sum();
            if let Some(row) = row {
                hit(app, Rect { x: x + sep_w as u16, y: r.y, width: cw as u16, height: 1 }, Hit::Chip(row));
            }
            x += (sep_w + cw) as u16;
            piece.extend(content);
            spans.extend(piece);
        }
        if li == 0 && !nar {
            let right: Vec<Vec<Span>> = cfg.right.iter().filter_map(|s| seg_spans(app, id, s)).map(|(s, _)| s).collect();
            let rw: usize = right.iter().map(|s| s.iter().map(|x| x.width()).sum::<usize>() + 3).sum();
            let used: usize = spans.iter().map(|s| s.width()).sum();
            spans.push(" ".repeat((r.width as usize).saturating_sub(used + rw)).into());
            for sp in right {
                spans.push("   ".into());
                spans.extend(sp);
            }
        }
        f.render_widget(Line::from(spans), r);
    }
}

// ---------------- the thread ----------------

fn thread(f: &mut Frame, body: Rect, app: &App, v: &View, id: usize, nar: bool) {
    let t = app.thread(id).clone();
    let col = centered(body, if nar { body.width } else { 100 });
    let col = Rect { x: col.x + u16::from(!nar), width: col.width.saturating_sub(if nar { 0 } else { 2 }), ..col };
    let queue = app.queues.get(&id).cloned().unwrap_or_default();
    let question_open = id == 2 && !app.answered.contains(&2);
    let limited = t.status == Status::Limited;
    let dock_h = if question_open { 6 } else if limited { 3 } else { 0 } + if queue.is_empty() { 0 } else { queue.len() as u16 + 1 };
    let sl = app.ui.lines.len() as u16;
    let [log, dock, comp, status] = Layout::vertical([Constraint::Fill(1), Constraint::Length(dock_h), Constraint::Length(3), Constraint::Length(sl)]).areas(col);
    hit(app, log, Hit::Timeline);

    let mut lines = timeline(app, id, log.width as usize, v.expanded);
    if let Some(o) = t.origin.filter(|_| id != 1) {
        lines.insert(0, Line::from(format!("⇠ {o}").fg(Color::LightMagenta)).centered());
    }
    let total = lines.len() as u16;
    let scroll = total.saturating_sub(log.height).saturating_sub(v.scroll.min(total));
    f.render_widget(Paragraph::new(lines).scroll((scroll, 0)), log);
    if v.focus == Focus::Timeline && col.x > body.x {
        for y in log.y..log.y + log.height {
            f.render_widget(Span::raw("▎").fg(Color::LightBlue), Rect { x: col.x - 1, y, width: 1, height: 1 });
        }
    }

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
        d.push(Line::from(" ⏸ Usage limit reached · resets 14:00 ".fg(Color::Black).bg(Color::LightRed)));
        d.push(Line::from(vec![format!(" {} Resume now ", app.first_key(Ctx::Leader, "resume_now")).fg(Color::Gray).bg(CHIP), "  ".into(), format!(" {} Resume at reset {} ", app.first_key(Ctx::Leader, "resume_reset"), if app.limit_armed { "✓" } else { "○" }).fg(Color::Black).bg(if app.limit_armed { Color::Green } else { Color::Gray })]));
        d.push(Line::from(""));
    }
    if !queue.is_empty() {
        d.push(Line::from(format!(" Queued · {} edit", app.first_key(Ctx::Compose, "edit_queue")).fg(DIM)));
        for (n, m) in queue.iter().enumerate() {
            let l = Line::from(vec!["  ↳ ".fg(DIM), trunc(m, (col.width as usize).saturating_sub(6)).into()]);
            d.push(if v.qsel == Some(n) { l.bg(SEL) } else { l });
        }
    }
    f.render_widget(Paragraph::new(d), dock);

    let (ph, c) = if question_open {
        ("Answer the question… (steering disabled)", Color::Magenta)
    } else if t.status == Status::Working && app.harness_of(id).can_steer() {
        ("Steer the running turn · Tab queues instead", ACCENT)
    } else if t.status == Status::Working {
        ("This harness can't steer: Enter queues", Color::Yellow)
    } else {
        ("Ask for follow-up changes", ACCENT)
    };
    composer(f, comp, app, v, ph, c);
    statusline(f, status, app, id, nar);
}

fn timeline(app: &App, id: usize, w: usize, expanded: bool) -> Vec<Line<'static>> {
    let items = log_for(id);
    let mut out: Vec<Line> = vec![];
    let last_user = items.iter().rposition(|i| matches!(i, Item::User(..))).unwrap_or(0);
    let mut i = 0;
    let divider = |label: String, c: Color| {
        let label = trunc(&label, w.saturating_sub(8));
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
                out.extend(text_lines(t, *m, w));
            }
            Item::Tool { .. } | Item::Subagent { .. } => {
                let start = i;
                while i < items.len() && matches!(items[i], Item::Tool { .. } | Item::Subagent { .. }) {
                    i += 1;
                }
                let group = &items[start..i];
                let live = start > last_user && app.thread(id).status == Status::Working && !items[i..].iter().any(|x| matches!(x, Item::Assistant(..)));
                if app.activity == 2 {
                    continue;
                }
                let folded = !live && !expanded && (start < last_user || app.activity != 0);
                out.push(Line::from(""));
                if folded {
                    let n = group.len();
                    let mut l = vec![format!("Worked for {}s · {n} step{}", 20 + n * 17, if n == 1 { "" } else { "s" }).fg(DIM), " ›".fg(DIM)];
                    if group.iter().any(|x| matches!(x, Item::Tool { ok: false, .. })) {
                        l.push("  ✗".fg(Color::Red));
                    }
                    if group.iter().any(|x| matches!(x, Item::Tool { mark: Mark::Rewound, .. })) {
                        l.push("  ".into());
                        l.push(" rewound ".fg(Color::Black).bg(DIM));
                    }
                    if group.iter().any(|x| matches!(x, Item::Tool { mark: Mark::Takeover, .. })) {
                        l.push("  ".into());
                        l.push(" during Takeover ".fg(Color::Black).bg(Color::Magenta));
                    }
                    out.push(Line::from(l));
                    continue;
                }
                out.push(if live { Line::from(vec!["● ".fg(Color::Yellow), "Working…".fg(Color::Yellow)]) } else { Line::from(format!("Worked for {}s ⌄", 20 + group.len() * 17).fg(DIM)) });
                for it in group {
                    match it {
                        Item::Tool { name, detail, ok, .. } => {
                            if app.activity == 1 && *ok {
                                continue;
                            }
                            out.push(Line::from(vec!["  │ ".fg(DIM), if *ok { "✓ ".fg(Color::Green) } else { "✗ ".fg(Color::Red) }, format!("{name} ").fg(Color::Gray), trunc(detail, w.saturating_sub(16)).fg(DIM)]));
                        }
                        Item::Subagent { name, status, .. } => {
                            let c = if *status == "running" { Color::Yellow } else { Color::Green };
                            out.push(Line::from(vec!["  │ ".fg(DIM), "◇ ".fg(c), trunc(name, w.saturating_sub(24)).fg(Color::Gray), format!("  {status}").fg(c)]));
                        }
                        _ => {}
                    }
                }
                continue;
            }
            Item::Plan { steps } => {
                out.push(Line::from(""));
                out.extend(card("Proposed plan", Color::LightCyan, steps.iter().enumerate().map(|(n, s)| Line::from(format!("{}. {s}", n + 1))).collect(), vec![format!(" {} Implement ", app.first_key(Ctx::Leader, "implement")).fg(Color::Black).bg(Color::LightCyan)], w));
            }
            Item::PrCard => {
                out.push(Line::from(""));
                out.extend(card("PR #57 · open", Color::Green, vec![Line::from(trunc("fix(stead): wait for holder exit before worktree removal", w.saturating_sub(6))).bold(), Line::from(vec!["✗ clippy".fg(Color::Red), "  ✓ test".fg(Color::Green), "  · approved".fg(Color::Green)])], vec![format!(" {} Open ↗ ", app.first_key(Ctx::Timeline, "open_pr")).fg(Color::Gray).bg(CHIP)], w));
            }
            Item::IssueLink | Item::Question { .. } | Item::UsageLimit => {}
        }
        i += 1;
    }
    if id == 1 && app.inbox.iter().any(|n| n.id == 1) {
        let k = |a| app.first_key(Ctx::Timeline, a);
        out.push(Line::from(""));
        out.extend(card(
            "Approval needed · git writes",
            Color::Magenta,
            vec![Line::from(trunc("$ git push --force-with-lease origin wt/cleanup-race", w.saturating_sub(6)).fg(Color::White)), Line::from(format!("answer in the conversation ({}) or from Needs you", app.first_key(Ctx::Global, "focus_timeline")).fg(DIM))],
            vec![format!(" {} Allow once ", k("allow")).fg(Color::Black).bg(Color::Magenta), " ".into(), format!(" {} For thread ", k("allow_thread")).fg(Color::Gray).bg(CHIP), " ".into(), format!(" {} Deny ", k("deny")).fg(Color::Gray).bg(CHIP)],
            w,
        ));
    }
    out
}

fn card(title: &str, c: Color, body: Vec<Line<'static>>, buttons: Vec<Span<'static>>, w: usize) -> Vec<Line<'static>> {
    let w = w.max(20);
    let mut out = vec![Line::from(vec!["╭─ ".fg(c), title.to_string().fg(c).bold(), format!(" {}╮", "─".repeat(w.saturating_sub(title.chars().count() + 5))).fg(c)])];
    let row = |spans_in: Vec<Span<'static>>| {
        let used: usize = spans_in.iter().map(|s| s.width()).sum();
        let mut spans = vec!["│ ".fg(c)];
        spans.extend(spans_in);
        spans.push(" ".repeat(w.saturating_sub(used + 4)).into());
        spans.push(" │".fg(c));
        Line::from(spans)
    };
    for l in body {
        out.push(row(l.spans));
    }
    if !buttons.is_empty() {
        out.push(row(buttons));
    }
    out.push(Line::from(format!("╰{}╯", "─".repeat(w.saturating_sub(2))).fg(c)));
    out
}

fn details_card(f: &mut Frame, body: Rect, app: &App, v: &View) {
    let Obj::Thread(id) = v.obj else { return };
    let t = app.thread(id);
    let w = 48.min(body.width);
    let r = Rect { x: body.x + body.width - w, y: body.y, width: w, height: 10.min(body.height) };
    f.render_widget(Clear, r);
    let look = &app.ui.looks[app.harness_of(id).tag().0];
    let lines = vec![
        Line::from(vec!["Harness   ".fg(DIM), format!("{} ", look.icon).fg(look.color), format!("{} · {}", crate::PROFILES[app.opts_for(id).profile].0, app.model_of(id)).into()]),
        Line::from(vec!["Sessions  ".fg(DIM), if id == 1 { "s1 claude → s2 pi → s3 ●".into() } else { "s1 ●".into() }]),
        Line::from(vec!["Lineage   ".fg(DIM), if id == 1 { "⑂ Refactor holder spool @4".fg(Color::LightMagenta) } else { t.origin.unwrap_or("—").to_string().fg(Color::LightMagenta) }]),
        Line::from(vec!["Checkout  ".fg(DIM), format!("{} · {}", if app.opts_for(id).workspace == 0 { "local" } else { "worktree" }, t.branch).fg(Color::LightBlue)]),
        Line::from(vec!["Git       ".fg(DIM), if id == 1 { "↑2 ↓0 · 3 dirty".fg(Color::Yellow) } else { "clean".fg(DIM) }]),
        Line::from(vec!["PR        ".fg(DIM), if id == 1 { "#57 ✗ clippy · approved".fg(Color::Green) } else { "—".fg(DIM) }]),
        Line::from(vec!["Context   ".fg(DIM), if id == 1 { "62.4% of 200k".fg(Color::Yellow) } else { "18% of 200k".fg(DIM) }]),
        Line::from(vec!["Lifecycle ".fg(DIM), match t.section { Section::Pinned => "pinned", Section::Active => "active", Section::Settled => "settled", Section::Archived => "archived" }.into()]),
    ];
    f.render_widget(Paragraph::new(lines).block(Block::bordered().border_type(BorderType::Rounded).border_style(Style::new().fg(ACCENT)).title(" Thread details ")).bg(PANEL), r);
}

fn right_panel(f: &mut Frame, area: Rect, app: &App, v: &View) {
    f.render_widget(Block::new().bg(PANEL), area);
    let b = Block::new().borders(Borders::LEFT).border_style(Style::new().fg(DIM)).bg(PANEL);
    let inner = b.inner(area);
    f.render_widget(b, area);
    let [tabs, scope, body] = Layout::vertical([Constraint::Length(1), Constraint::Length(2), Constraint::Fill(1)]).areas(inner);
    f.render_widget(Line::from(vec![" Diff ".fg(Color::Black).bg(ACCENT), " Files ".fg(Color::Gray), " Terminal ".fg(Color::Gray), " Subagents ".fg(Color::Gray)]), tabs);
    let Obj::Thread(id) = v.obj else { return };
    f.render_widget(Paragraph::new(vec![Line::from(vec![" This turn ▾".fg(Color::White), format!("   {} ", app.thread(id).branch).fg(Color::LightBlue)]), Line::from("")]), scope);
    let mut lines = vec![];
    for (s, p, d) in [("M", "crates/stead/src/worktree.rs", "+22 −6"), ("M", "crates/stead/src/holder.rs", "+4 −1"), ("A", "tests/worktree.rs", "+61")] {
        lines.push(Line::from(vec![format!(" {s} ").fg(if s == "A" { Color::Green } else { Color::Yellow }), trunc(p, (inner.width as usize).saturating_sub(14)).bold(), format!(" {d}").fg(DIM)]));
        if p.ends_with("worktree.rs") && s == "M" {
            lines.extend(hunk());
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
        Line::from("+  }".fg(Color::Green)),
    ]
}

fn drawer_t(f: &mut Frame, area: Rect, nar: bool) {
    let b = Block::new().borders(Borders::TOP).border_style(Style::new().fg(DIM)).bg(Color::Rgb(12, 12, 12));
    let inner = b.inner(area);
    f.render_widget(b, area);
    let mut l = vec![Line::from(vec![" bacon clippy ".fg(Color::Black).bg(Color::Gray), " cargo watch ".fg(DIM), if nar { "".into() } else { " setup · wt/settings-schema ✗ ".fg(Color::Red) }])];
    for s in terminals()[2].lines {
        l.push(Line::from(format!(" {s}")));
    }
    l.push(Line::from(" $ ▏"));
    f.render_widget(Paragraph::new(l), inner);
}

// ---------------- pages ----------------

fn inbox_body(f: &mut Frame, area: Rect, app: &App, v: &View) {
    let mut lines = vec![Line::from(" Everything waiting on you, across Environments.".fg(DIM)), Line::from("")];
    if app.inbox.is_empty() {
        lines.push(Line::from("  Nothing needs you. ✓".fg(Color::Green)));
    }
    for (i, n) in app.inbox.iter().enumerate() {
        let bg = if i == v.sel { SEL } else { Color::Reset };
        lines.push(Line::from(vec![format!(" ◆ {} ", n.kind).fg(Color::Magenta).bold(), trunc(n.source, (area.width as usize).saturating_sub(16)).bold()]).bg(bg));
        for w in wrap(n.text, (area.width as usize).saturating_sub(4)) {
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

fn workflows_body(f: &mut Frame, area: Rect, v: &View) {
    let mut lines = vec![Line::from(" Runs of your workflows. The full Workflows page is its own prototype.".fg(DIM)), Line::from("")];
    for (i, r) in runs().iter().enumerate() {
        let l = Line::from(vec![" ▶ ".fg(r.color), format!("{:<18}", r.name).bold(), format!("{:<9}", r.state).fg(r.color), r.step.fg(DIM)]);
        lines.push(if i == v.sel { l.bg(SEL) } else { l });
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

fn text_lines(text: &str, mark: Mark, width: usize) -> Vec<Line<'static>> {
    let style = if mark == Mark::Rewound { Style::new().fg(DIM).add_modifier(Modifier::CROSSED_OUT) } else { Style::new() };
    let mut out = vec![];
    for (i, chunk) in wrap(text, width).into_iter().enumerate() {
        let mut spans = vec![Span::styled(chunk, style)];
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

fn subagent_body(f: &mut Frame, area: Rect, app: &App, v: &View, tid: usize, sid: usize) {
    let s = subagents().into_iter().find(|s| s.sid == sid).unwrap();
    let [head, log, comp] = Layout::vertical([Constraint::Length(3), Constraint::Fill(1), Constraint::Length(3)]).areas(area);
    let look = &app.ui.looks[s.harness.tag().0];
    f.render_widget(Paragraph::new(vec![Line::from(vec![if s.live { " ● ".fg(Color::Yellow) } else { " ✓ ".fg(Color::Green) }, format!("{} ", look.icon).fg(look.color), "subagent of ".fg(DIM), app.thread(tid).title.to_string().bold()]), Line::from(if s.live { format!("   {} stop · {} background", app.first_key(Ctx::Subagent, "stop"), app.first_key(Ctx::Subagent, "background")) } else { "   finished · read only".into() }.fg(DIM))]), head);
    let lines: Vec<Line> = ["✓ Read crates/stead/src/**/*.rs", "✓ Grep \"worktree\" (312 matches)", "● Bash cargo nextest run -p stead", "  41/120 passed …"].iter().map(|s| Line::from(format!("  {s}"))).collect();
    f.render_widget(Paragraph::new(lines), log);
    let (ph, c) = if s.live && s.can_steer { ("Steer this subagent directly", ACCENT) } else { ("Message goes via the parent thread", Color::Yellow) };
    composer(f, comp, app, v, ph, c);
}

fn terminal_body(f: &mut Frame, area: Rect, id: usize) {
    let t = terminals().into_iter().find(|t| t.id == id).unwrap();
    let mut lines: Vec<Line> = t.lines.iter().map(|l| Line::from(l.to_string())).collect();
    if t.failed {
        lines.push(Line::from(""));
        lines.push(Line::from(vec![" Setup failed ".fg(Color::Black).bg(Color::Red), "  r Retry · c Continue anyway".fg(Color::Yellow)]));
    }
    f.render_widget(Paragraph::new(lines).bg(Color::Rgb(15, 15, 15)), area);
}

fn settings_body(f: &mut Frame, area: Rect, app: &App, v: &View) {
    let nar = narrow(area);
    let [tabs, body] = Layout::vertical([Constraint::Length(2), Constraint::Fill(1)]).areas(area);
    let titles: Vec<&str> = if nar { vec!["Env", "Proj", "Prof", "Look", "Device"] } else { vec!["Environment: devbox", "Project: hame", "Harness profiles", "Harness appearance", "This Device"] };
    f.render_widget(Tabs::new(titles).select(v.tab).highlight_style(Style::new().fg(Color::Black).bg(ACCENT)).divider("│"), tabs);
    let rows: Vec<(String, Vec<Span<'static>>, Span<'static>)> = match v.tab {
        0 | 1 => env_settings()
            .into_iter()
            .map(|(k, val, src)| {
                let (src, val) = if v.tab == 1 && app.overrides.contains(k) { ("project: hame", val) } else if src.starts_with("project") { ("environment", "mise install") } else { (src, val) };
                let c = match src {
                    "default" => DIM,
                    "environment" => Color::LightBlue,
                    _ => Color::Yellow,
                };
                (k.to_string(), vec![val.to_string().into()], format!("● {src}").fg(c))
            })
            .collect(),
        2 => profiles().into_iter().map(|(n, d)| (n.to_string(), vec![d.to_string().into()], "stead.toml".fg(DIM))).collect(),
        3 => ["claude", "pi", "agy"]
            .iter()
            .map(|h| {
                let l = &app.ui.looks[h];
                let cp = l.icon.chars().next().map(|c| c as u32).unwrap_or(0);
                let c = match l.color {
                    Color::Rgb(r, g, b) => format!("#{r:02X}{g:02X}{b:02X}"),
                    other => format!("{other:?}"),
                };
                (format!("[harness.{h}]"), vec![format!("{}  ", l.icon).fg(l.color), format!("icon = \"\\u{{{cp:X}}}\"  color = \"{c}\"  label = \"{}\"", l.label).into()], "ui.toml".fg(DIM))
            })
            .collect(),
        _ => device_prefs()
            .into_iter()
            .enumerate()
            .map(|(i, (k, val, _))| {
                let _ = i;
                (k.to_string(), vec![val.to_string().into()], "client.toml".fg(DIM))
            })
            .collect(),
    };
    let note = match v.tab {
        0 => "stead.toml on devbox, shared by every device.",
        1 => "Effective values here. o adds a Project override, x clears it.",
        2 => "Harness profiles live in [profiles.<slug>].",
        3 => "How each harness is drawn in the sidebar, the model chip and details: any Nerd Font glyph or text, a color, an optional label.",
        _ => "client.toml on this Device. Decided: only these exist; everything else is a fixed default.",
    };
    let [n, t] = Layout::vertical([Constraint::Length(2), Constraint::Fill(1)]).areas(body);
    f.render_widget(Line::from(format!(" {note}").fg(DIM)), n);
    let rows: Vec<Row> = rows
        .into_iter()
        .enumerate()
        .map(|(i, (k, val, src))| {
            let r = Row::new(vec![Cell::from(k), Cell::from(Line::from(val)), Cell::from(src)]);
            if i == v.sel { r.style(Style::new().bg(SEL)) } else { r }
        })
        .collect();
    f.render_widget(Table::new(rows, [Constraint::Percentage(30), Constraint::Percentage(55), Constraint::Fill(1)]), t);
}

fn external_body(f: &mut Frame, area: Rect, title: &str, kind: &str) {
    let body = match kind {
        "takeover" => vec![Line::from(" \u{EC82} Claude Code (native TUI, Takeover)".fg(Color::Rgb(217, 119, 87))), Line::from(""), Line::from(" > /cost"), Line::from("   Total cost: $1.84".fg(DIM)), Line::from(""), Line::from(" Esc returns (prototype)".fg(DIM))],
        "editor" => (1..12).map(|i| Line::from(vec![format!("{:>4} ", 80 + i).fg(DIM), if i == 8 { "    self.holders.wait_exit(wt.holders()).await?;".into() } else { "~".fg(Color::Blue) }])).collect(),
        _ => vec![Line::from("+ self.holders.wait_exit(wt.holders()).await?;".fg(Color::Green))],
    };
    let [t, b] = Layout::vertical([Constraint::Length(1), Constraint::Fill(1)]).areas(area);
    f.render_widget(Line::from(format!(" $ {title}").fg(Color::Yellow)), t);
    f.render_widget(Paragraph::new(body).bg(Color::Rgb(15, 15, 15)), b);
}

// ---------------- overlays ----------------

/// One popup for everything under the composer, whether or not the statusline shows it.
fn draw_options(f: &mut Frame, area: Rect, app: &App, v: &View) {
    let Some(id) = app.oid() else { return };
    let rows = app.option_rows(id);
    let info = if id == 0 { vec![] } else { app.working_in(id) };
    let sel = v.options.unwrap_or(0);
    let nar = narrow(area);
    let w = if nar { area.width } else { 80.min(area.width) };
    let h = (rows.len() as u16 * 2 + 2 + if info.is_empty() { 0 } else { info.len() as u16 + 2 }).min(area.height);
    let r = Rect { x: area.x + area.width.saturating_sub(w) / 2, y: area.y + area.height.saturating_sub(h) / 3, width: w, height: h };
    f.render_widget(Clear, r);
    let title = if id == 0 { " New thread " } else { " Thread options " };
    let keys = |a: &str| app.keys.keys_for(Ctx::Options, a).split(" / ").take(2).collect::<Vec<_>>().join("/");
    let b = Block::bordered().border_type(BorderType::Rounded).border_style(Style::new().fg(ACCENT)).title(title.bold()).title_bottom(Line::from(format!(" {} row · {} value · {} done · click to cycle ", keys("down"), keys("next"), app.first_key(Ctx::Options, "close"))).fg(DIM));
    let inner = b.inner(r);
    f.render_widget(b, r);
    let look = &app.ui.looks[app.harness_of(id).tag().0];
    let lw = if nar { 12 } else { 20 };
    let mut lines = vec![];
    for (i, (label, val)) in rows.iter().enumerate() {
        let selected = i == sel;
        let bg = if selected { SEL } else { Color::Reset };
        let mut l = vec![format!(" {:<lw$}", trunc(label, lw)).fg(Color::Gray)];
        if i <= 1 {
            l.push(format!("{} ", look.icon).fg(look.color));
        }
        if i == 3 && val == MODES[2] {
            l.push("⏸ ".fg(Color::LightCyan));
        }
        l.push(val.clone().fg(Color::White).bold());
        l.push(if selected { "  ‹ ›".fg(ACCENT) } else { "".into() });
        lines.push(Line::from(l).bg(bg));
        let hint = match i {
            0 => "another harness continues by Handoff in a new session".to_string(),
            1 => "names as the harness reports them".into(),
            3 => format!("{} cycles supervised → accept edits → plan", app.first_key(Ctx::Global, "cycle_mode")),
            4 => "the environment comes with the project".into(),
            5 => "optional: by default the agent works in the main checkout and may branch itself".into(),
            _ => String::new(),
        };
        lines.push(Line::from(format!(" {:<lw$}{}", "", trunc(&hint, (w as usize).saturating_sub(lw + 4)))).fg(DIM).bg(bg));
        hit(app, Rect { x: inner.x, y: inner.y + (i * 2) as u16, width: inner.width, height: 2 }, Hit::OptRow(i));
    }
    if !info.is_empty() {
        lines.push(Line::from(format!(" {}", "─".repeat((w as usize).saturating_sub(4))).fg(Color::Rgb(50, 50, 60))));
        lines.push(Line::from(" Working in (follows the agent)".fg(DIM)));
        for l in info {
            lines.push(Line::from(format!("   {}", trunc(&l, (w as usize).saturating_sub(6)))).fg(Color::Gray));
        }
    }
    f.render_widget(Paragraph::new(lines), inner);
}

fn draw_picker(f: &mut Frame, area: Rect, app: &App, p: &crate::Picker) {
    let items = app.palette_items(p);
    let title = match &p.kind {
        PickerKind::Palette => " Command palette ",
        PickerKind::Projects => " Projects ",
        PickerKind::Model => " Model ",
        PickerKind::Files => " Files · $EDITOR +line ",
        PickerKind::Slash { skills_only: true } => " Skills ",
        PickerKind::Slash { .. } => " / commands · skills ",
    };
    let nar = narrow(area);
    let w = if nar { area.width } else { area.width.min(76) };
    let h = (items.len() as u16 + 4).min(area.height.saturating_sub(2)).max(5);
    let r = Rect { x: area.x + (area.width.saturating_sub(w)) / 2, y: area.y + if nar { 0 } else { 2 }, width: w, height: h };
    f.render_widget(Clear, r);
    let b = Block::bordered().border_type(BorderType::Rounded).border_style(Style::new().fg(ACCENT)).title(title.bold());
    let inner = b.inner(r);
    f.render_widget(b, r);
    let mut lines = vec![Line::from(vec!["› ".fg(ACCENT), p.query.clone().into(), "▏".fg(ACCENT)]), Line::from("")];
    let start = p.sel.saturating_sub(inner.height.saturating_sub(3) as usize);
    let aw = if nar { (w as usize).saturating_sub(6) } else { 34 };
    let look = &app.ui.looks[app.harness_of(app.oid().unwrap_or(0)).tag().0];
    for (n, (i, (a, d, _))) in items.iter().enumerate().skip(start).enumerate() {
        let mut spans = vec![];
        if matches!(p.kind, PickerKind::Model) {
            spans.push(format!(" {}", look.icon).fg(look.color));
        }
        spans.push(format!(" {:<aw$}", trunc(a, aw)).into());
        if !nar {
            spans.push(format!(" {}", trunc(d, (w as usize).saturating_sub(40))).fg(DIM));
        }
        let l = Line::from(spans);
        lines.push(if i == p.sel { l.bg(SEL) } else { l });
        if (n as u16) + 2 < inner.height {
            hit(app, Rect { x: inner.x, y: inner.y + 2 + n as u16, width: inner.width, height: 1 }, Hit::PickRow(i));
        }
    }
    f.render_widget(Paragraph::new(Text::from(lines)), inner);
}

fn draw_help(f: &mut Frame, area: Rect, app: &App, v: &View) {
    let nar = narrow(area);
    let r = if nar { area } else { centered(Rect { y: area.y + 1, height: area.height.saturating_sub(2), ..area }, 100) };
    f.render_widget(Clear, r);
    let b = Block::bordered().border_type(BorderType::Rounded).border_style(Style::new().fg(Color::Yellow)).title(format!(" Keys · focus: {} · {:?} · {} ", app.focus_label(), app.keys.preset, app.keys.source).bold()).title_bottom(" j/k scroll · any other key closes ".fg(DIM));
    let inner = b.inner(r);
    f.render_widget(b, r);
    let mut lines: Vec<Line> = vec![];
    for l in wrap("Keys go to the focused region. While you type, every plain key is text; only chords (Ctrl/Alt), Enter, Tab, Shift-Tab, Esc and F-keys act.", (inner.width as usize).saturating_sub(2)) {
        lines.push(Line::from(format!(" {l}").fg(DIM)));
    }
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
            lines.push(Line::from(vec![format!(" {:<kw$}", trunc(&app.keys.keys_for(ctx, d.id), kw)).fg(ACCENT), format!(" {}", d.desc).into()]));
        }
    }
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

// ---------------- hame's own terminals (soodoh/hame#53) ----------------

pub fn tab_title(app: &App, t: &Tab) -> String {
    let terms = app.terms.borrow();
    let name = |l: Leaf| match l {
        Leaf::Conv => "Conversation".to_string(),
        Leaf::Term(i) => terms.get(&i).map(|t| t.title()).unwrap_or_default(),
    };
    let leaves = t.root.leaves();
    let main = if leaves.len() > 1 && leaves.contains(&Leaf::Conv) { "Conversation".into() } else { name(t.focus) };
    let mut s = trunc(&main, 22);
    if leaves.len() > 1 {
        s.push_str(&format!(" +{}", leaves.len() - 1));
    }
    if t.zoom {
        s.push_str(" ⤢");
    }
    s
}

fn thread_col(f: &mut Frame, area: Rect, app: &App, v: &View, id: usize, nar: bool) {
    let l = app.layout_of(id);
    match app.variant {
        Variant::Tabs | Variant::Panes => {
            let [head, strip, body] = Layout::vertical([Constraint::Length(1), Constraint::Length(1), Constraint::Fill(1)]).areas(area);
            header(f, head, app, v);
            tab_strip(f, strip, app, &l.tabs, 0, l.active, true);
            render_tab(f, body, app, v, id, l.active, &l.tabs[l.active]);
        }
        Variant::Drawer => {
            let open = app.drawer && l.tabs.len() > 1;
            let dt = if l.active >= 1 { l.active } else { l.drawer_tab.min(l.tabs.len() - 1) };
            let zoom = open && l.tabs[dt].zoom;
            let [head, rule, body] = Layout::vertical([Constraint::Length(1), Constraint::Length(1), Constraint::Fill(1)]).areas(area);
            header(f, head, app, v);
            f.render_widget(Line::from("─".repeat(area.width as usize).fg(Color::Rgb(40, 40, 48))), rule);
            let dh = if !open { 0 } else if zoom { body.height } else { (body.height * 45 / 100).max(8) };
            let [conv, drawer] = Layout::vertical([Constraint::Fill(1), Constraint::Length(dh)]).areas(body);
            if conv.height > 0 {
                render_leaf(f, conv, app, v, id, 0, Leaf::Conv, false, app.conv_focused(id));
            }
            if dh > 0 {
                let [strip, inner] = Layout::vertical([Constraint::Length(1), Constraint::Fill(1)]).areas(drawer);
                let focused = !app.conv_focused(id);
                f.render_widget(Block::new().bg(Color::Rgb(30, 30, 36)), strip);
                tab_strip(f, strip, app, &l.tabs, 1, dt, focused);
                render_tab(f, inner, app, v, id, dt, &l.tabs[dt]);
            }
        }
    }
    if app.details {
        details_card(f, area, app, v);
    }
    let _ = nar;
}

/// One row of tabs. `from` skips the Conversation tab (the drawer).
fn tab_strip(f: &mut Frame, area: Rect, app: &App, tabs: &[Tab], from: usize, active: usize, focused: bool) {
    let mut spans: Vec<Span> = vec![" ".into()];
    let mut x = area.x + 1;
    for (i, t) in tabs.iter().enumerate().skip(from) {
        let label = if i == 0 && t.root.leaves().len() == 1 { " ◆ Conversation ".to_string() } else if i == 0 { format!(" ◆ {} ", tab_title(app, t)) } else { format!(" {} ▣ {} ", i, tab_title(app, t)) };
        let w = Span::raw(&label).width() as u16;
        hit(app, Rect { x, y: area.y, width: w, height: 1 }, Hit::Tab(i));
        x += w + 1;
        let on = i == active;
        spans.push(match (on, focused) {
            (true, true) => label.fg(Color::Black).bg(ACCENT).bold(),
            (true, false) => label.fg(Color::White).bg(Color::Rgb(60, 60, 75)),
            _ => label.fg(Color::Gray).bg(CHIP),
        });
        spans.push(" ".into());
    }
    hit(app, Rect { x, y: area.y, width: 3, height: 1 }, Hit::NewTab);
    spans.push(" + ".fg(Color::Gray).bg(CHIP));
    let hint = format!("  {} tabs · {} new · {}/{} split · {} zoom ", app.first_key(crate::keymap::Ctx::Global, "next_tab"), app.first_key(crate::keymap::Ctx::Global, "new_tab"), app.first_key(crate::keymap::Ctx::Global, "split_right"), app.first_key(crate::keymap::Ctx::Global, "split_down"), app.first_key(crate::keymap::Ctx::Global, "zoom"));
    let used: usize = spans.iter().map(|s| s.width()).sum();
    if used + hint.len() < area.width as usize {
        spans.push(" ".repeat(area.width as usize - used - hint.chars().count()).into());
        spans.push(hint.fg(DIM));
    }
    f.render_widget(Line::from(spans), area);
}

fn render_tab(f: &mut Frame, area: Rect, app: &App, v: &View, tid: usize, ti: usize, tab: &Tab) {
    let multi = tab.root.leaves().len() > 1 && !tab.zoom;
    let tab_focused = !app.conv_focused(tid) || (app.variant == Variant::Panes && ti == 0);
    if tab.zoom {
        return render_leaf(f, area, app, v, tid, ti, tab.focus, false, tab_focused && true);
    }
    render_node(f, area, app, v, tid, ti, &tab.root, tab.focus, multi, tab_focused);
}

#[allow(clippy::too_many_arguments)]
fn render_node(f: &mut Frame, area: Rect, app: &App, v: &View, tid: usize, ti: usize, n: &Node, focus: Leaf, multi: bool, tab_focused: bool) {
    match n {
        Node::Leaf(l) => {
            let me = *l == focus && tab_focused && if *l == Leaf::Conv { app.conv_focused(tid) } else { true };
            render_leaf(f, area, app, v, tid, ti, *l, multi, me)
        }
        Node::Split { right, a, b } => {
            let sep = Color::Rgb(55, 55, 70);
            if *right {
                let [ra, s, rb] = Layout::horizontal([Constraint::Fill(1), Constraint::Length(1), Constraint::Fill(1)]).areas(area);
                for y in s.y..s.y + s.height {
                    f.render_widget(Span::raw("│").fg(sep), Rect { x: s.x, y, width: 1, height: 1 });
                }
                render_node(f, ra, app, v, tid, ti, a, focus, multi, tab_focused);
                render_node(f, rb, app, v, tid, ti, b, focus, multi, tab_focused);
            } else {
                let [ra, rb] = Layout::vertical([Constraint::Fill(1), Constraint::Fill(1)]).areas(area);
                render_node(f, ra, app, v, tid, ti, a, focus, multi, tab_focused);
                render_node(f, rb, app, v, tid, ti, b, focus, multi, tab_focused);
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn render_leaf(f: &mut Frame, area: Rect, app: &App, v: &View, tid: usize, ti: usize, leaf: Leaf, title_bar: bool, focused: bool) {
    if area.width < 2 || area.height < 2 {
        return;
    }
    hit(app, area, Hit::Pane(ti, leaf));
    let inner = if title_bar {
        let [bar, rest] = Layout::vertical([Constraint::Length(1), Constraint::Fill(1)]).areas(area);
        let (name, cwd) = match leaf {
            Leaf::Conv => ("◆ Conversation".to_string(), String::new()),
            Leaf::Term(i) => app.terms.borrow().get(&i).map(|t| (format!("▣ {}", t.title()), format!(" {} · {}", t.spec.env, t.spec.cwd.replace(&std::env::var("HOME").unwrap_or_default(), "~")))).unwrap_or_default(),
        };
        let st = if focused { Style::new().fg(Color::Black).bg(ACCENT) } else { Style::new().fg(Color::Gray).bg(Color::Rgb(34, 34, 42)) };
        f.render_widget(Line::from(vec![Span::styled(format!(" {name} "), st.add_modifier(Modifier::BOLD)), Span::styled(trunc(&cwd, (bar.width as usize).saturating_sub(name.chars().count() + 3)), st)]).style(st), bar);
        rest
    } else {
        area
    };
    app.pane_rects.borrow_mut().push((ti, leaf, inner));
    match leaf {
        Leaf::Conv => {
            let mut vv = v.clone();
            if !focused && vv.focus != Focus::Sidebar {
                vv.focus = Focus::Page;
            }
            thread(f, inner, app, &vv, tid, narrow(inner));
        }
        Leaf::Term(id) => {
            let mut terms = app.terms.borrow_mut();
            let Some(t) = terms.get_mut(&id) else { return };
            let cur = t.render(f.buffer_mut(), inner);
            if let Some(st) = t.exit_status() {
                let msg = format!(" [{st}] Enter closes · r restarts ");
                f.render_widget(Line::from(msg.fg(Color::Black).bg(Color::Gray)), Rect { y: inner.y + inner.height - 1, height: 1, ..inner });
            } else if t.copy.is_some() {
                let msg = " COPY  j/k C-u/C-d g/G · v/V select · y copy · q leave ";
                f.render_widget(Line::from(msg.fg(Color::Black).bg(Color::Yellow)), Rect { y: inner.y + inner.height - 1, height: 1, ..inner });
            }
            if let (Some(c), true) = (cur, focused && app.focused_term() == Some(id)) {
                f.set_cursor_position(c);
            }
        }
    }
}
