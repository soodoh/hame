//! PROTOTYPE rendering. Object bodies are shared; each variant owns its shell and navigation.

use crate::data::*;
use crate::{App, Entry, Mux, Obj, PickerKind, View, VARIANTS};
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style, Stylize};
use ratatui::text::{Line, Span, Text};
use ratatui::widgets::{Block, BorderType, Borders, Cell, Clear, Paragraph, Row, Table, Tabs};
use ratatui::Frame;

const DIM: Color = Color::DarkGray;
const ACCENT: Color = Color::Cyan;

pub fn draw(f: &mut Frame, app: &App) {
    let [main, toast, bar] = Layout::vertical([Constraint::Fill(1), Constraint::Length(1), Constraint::Length(1)]).areas(f.area());
    match app.mux {
        Mux::None => draw_view(f, main, app, &app.panes[0], true),
        Mux::Herdr => draw_herdr(f, main, app),
        Mux::Tmux => draw_tmux(f, main, app),
    }
    if let Some(t) = &app.toast {
        f.render_widget(Line::from(vec![" ▸ ".fg(Color::Yellow), Span::raw(t.clone()).fg(Color::Yellow)]), toast);
    }
    let mux = match app.mux {
        Mux::None => "none (in place)",
        Mux::Herdr => "herdr",
        Mux::Tmux => "tmux",
    };
    let bar_line = Line::from(vec![
        " PROTOTYPE ".bold().fg(Color::Black).bg(Color::Yellow),
        format!(" F2 variant: {} ", VARIANTS[app.variant]).fg(Color::Black).bg(Color::White),
        format!(" F3 mux: {mux} ").fg(Color::Black).bg(Color::Gray),
        " F4 next pane · F8 close pane · Ctrl-P go to · Ctrl-N new thread · Ctrl-Q quit ".fg(Color::Black).bg(Color::DarkGray),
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
    let [side, rest] = Layout::horizontal([Constraint::Length(24), Constraint::Fill(1)]).areas(area);
    let [panes, status] = Layout::vertical([Constraint::Fill(1), Constraint::Length(1)]).areas(rest);
    let mut lines = vec![Line::from(" herdr".bold().fg(Color::LightGreen)), Line::from(" ▾ ws hame".fg(Color::White)), Line::from("   tab 1".fg(DIM))];
    for (i, v) in app.panes.iter().enumerate() {
        let (rep, c) = pane_report(app, v);
        let mark = if i == app.focus { "▶" } else { " " };
        lines.push(Line::from(vec![format!("   {mark}{} ", i + 1).fg(Color::White), "● ".fg(c), rep.fg(c)]));
        lines.push(Line::from(format!("      {}", trunc(&app.obj_title(&v.obj), 16)).fg(DIM)));
    }
    lines.push(Line::from(""));
    lines.push(Line::from(" ▸ ws dotfiles".fg(DIM)));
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
    f.render_widget(Line::from(" herdr · ws hame · tab 1/1 · C-a prefix · notifications: herdr-focus-notify".fg(Color::Black).bg(Color::LightGreen)), status);
}

fn draw_tmux(f: &mut Frame, area: Rect, app: &App) {
    let [panes, status] = Layout::vertical([Constraint::Fill(1), Constraint::Length(1)]).areas(area);
    for (i, (r, v)) in split_panes(panes, app.panes.len()).into_iter().zip(&app.panes).enumerate() {
        let focused = i == app.focus;
        let b = Block::new()
            .borders(if i + 1 < app.panes.len() { Borders::TOP | Borders::RIGHT } else { Borders::TOP })
            .border_style(Style::new().fg(if focused { Color::Green } else { DIM }))
            .title(format!(" {}: @hame_object ", i).fg(if focused { Color::Green } else { DIM }));
        let inner = b.inner(r);
        f.render_widget(b, r);
        draw_view(f, inner, app, v, focused);
    }
    let windows: String = format!(" 0:hame* 1:zsh- ");
    f.render_widget(Line::from(vec!["[hame] ".fg(Color::Black).bg(Color::Green), windows.fg(Color::Black).bg(Color::Green), "  pane-border-format: #{@hame_status}".fg(Color::Black).bg(Color::Green)]).bg(Color::Green), status);
}

// ---------------- one View ----------------

fn draw_view(f: &mut Frame, area: Rect, app: &App, v: &View, focused: bool) {
    match app.variant {
        0 => shell_a(f, area, app, v),
        1 => shell_b(f, area, app, v),
        _ => shell_c(f, area, app, v),
    }
    if focused {
        if let Some(p) = &v.picker {
            draw_picker(f, area, app, p);
        }
    }
}

fn breadcrumb(app: &App, v: &View) -> Line<'static> {
    let env = match &v.obj {
        Obj::Thread(id) => app.thread(*id).env,
        _ => "devbox",
    };
    let mut spans = vec![format!(" {env} ").fg(Color::Black).bg(ACCENT), " hame ".fg(Color::Black).bg(Color::Gray), " ".into()];
    let kind = match &v.obj {
        Obj::Home => "Home",
        Obj::Thread(_) => "Thread",
        Obj::Subagent(..) => "Subagent",
        Obj::Terminal(_) => "Terminal",
        Obj::Inbox => "Needs you",
        Obj::Settings => "Settings",
        Obj::Diff(_) => "Diff",
        Obj::External(..) => "External",
    };
    spans.push(format!("{kind}: ").fg(DIM));
    spans.push(app.obj_title(&v.obj).bold());
    if !v.back.is_empty() {
        spans.push(format!("   ← Esc ({})", v.back.len()).fg(DIM));
    }
    Line::from(spans)
}

fn git_line(t: &ThreadMeta) -> Line<'static> {
    if t.id != 1 {
        return Line::from(vec![format!("  {} ", t.branch).fg(Color::LightBlue), "↑0 ↓0 · clean".fg(DIM)]);
    }
    Line::from(vec!["  wt/cleanup-race ".fg(Color::LightBlue), "↑2 ↓0 ".fg(Color::Green), "●3 dirty ".fg(Color::Yellow), "PR #57 ".fg(Color::Green), "✗ clippy".fg(Color::Red)])
}

fn hints(v: &View, app: &App) -> Line<'static> {
    let s = match &v.obj {
        Obj::Home if app.variant == 2 => ": command · / filter · Tab resource · Enter open · w workflow threads · i needs you · , settings · f files",
        Obj::Home => "↑↓ select · Enter open · i needs you · , settings · f files · w workflow threads · r/c retry/continue setup",
        Obj::Inbox => "↑↓ · y allow once · a allow for thread · n deny · 1-3 answer · t answer in thread · Enter open source",
        Obj::Thread(_) => "Enter steer/send · Tab queue · Alt-Enter interrupt+send · ↑ edit queue · / menu · $ skills · ^F activity · ^D diff · ^E files · ^T takeover · ^S subagents",
        Obj::Subagent(..) => "^X stop · ^G background · Enter send · Esc back",
        Obj::Settings => "←→ tab · ↑↓ · Enter edit · o add Project override · x clear override · space mark keep/drop (Device)",
        Obj::Diff(_) => "1-4 range · ↑↓ file · Enter $EDITOR +line · p open range in $PAGER/delta",
        Obj::Terminal(2) => "r Retry · c Continue anyway · (keys otherwise go to the PTY)",
        Obj::Terminal(_) => "keys go to the PTY",
        Obj::External(..) => "Esc / Ctrl-] return",
    };
    let s = if app.variant == 1 { format!("^B rail · {s}") } else { s.to_string() };
    Line::from(s.fg(DIM))
}

fn shell_a(f: &mut Frame, area: Rect, app: &App, v: &View) {
    let [top, body, foot] = Layout::vertical([Constraint::Length(1), Constraint::Fill(1), Constraint::Length(1)]).areas(area);
    f.render_widget(breadcrumb(app, v), top);
    body_for(f, body, app, v);
    f.render_widget(hints(v, app), foot);
}

fn shell_b(f: &mut Frame, area: Rect, app: &App, v: &View) {
    let show_rail = area.width >= 70;
    let [rail, main] = Layout::horizontal([Constraint::Length(if show_rail { 30 } else { 0 }), Constraint::Fill(1)]).areas(area);
    if show_rail {
        let entries = app.rail_entries();
        let mut lines = vec![];
        let mut last = "";
        for (i, e) in entries.iter().enumerate() {
            if e.section != last {
                let count = entries.iter().filter(|x| x.section == e.section).count();
                if e.section != "Go" {
                    lines.push(Line::from(format!(" {} {}", e.section.to_uppercase(), count).fg(DIM).bold()));
                }
                last = e.section;
            }
            let current = matches!(&e.target, crate::Target::Obj(o) if *o == v.obj);
            let selected = v.rail_focus && i == v.rail_sel;
            let mut l = Line::from(vec![format!(" {} ", e.glyph.0).fg(e.glyph.1), Span::raw(trunc(&e.title, 25))]);
            if selected {
                l = l.bg(Color::Rgb(50, 50, 80));
            } else if current {
                l = l.bold().fg(Color::White).bg(Color::Rgb(35, 35, 35));
            }
            lines.push(l);
        }
        let b = Block::new().borders(Borders::RIGHT).border_style(Style::new().fg(if v.rail_focus { ACCENT } else { DIM }));
        f.render_widget(Paragraph::new(lines).block(b), rail);
    }
    let [top, body, foot] = Layout::vertical([Constraint::Length(1), Constraint::Fill(1), Constraint::Length(1)]).areas(main);
    f.render_widget(breadcrumb(app, v), top);
    body_for(f, body, app, v);
    f.render_widget(hints(v, app), foot);
}

fn shell_c(f: &mut Frame, area: Rect, app: &App, v: &View) {
    let compact = area.height < 20;
    let info_h = if compact { 0 } else { 5 };
    let [info, cmd, body, crumbs] = Layout::vertical([Constraint::Length(info_h), Constraint::Length(if v.cmdline.is_some() { 3 } else { 0 }), Constraint::Fill(1), Constraint::Length(1)]).areas(area);
    if !compact {
        let [kv, keys, logo] = Layout::horizontal([Constraint::Length(34), Constraint::Fill(1), Constraint::Length(10)]).areas(info);
        let (ctx, prof) = match &v.obj {
            Obj::Thread(id) => (if *id == 1 { "62%" } else { "18%" }, app.thread(*id).profile),
            _ => ("—", "—"),
        };
        let kvs = [("Env", "devbox (local)"), ("Project", "hame"), ("Git", "wt/cleanup-race ↑2 ●3"), ("Profile", prof), ("Context", ctx)];
        let lines: Vec<Line> = kvs.iter().map(|(k, val)| Line::from(vec![format!(" {k:<8}").fg(Color::Yellow), val.to_string().fg(Color::White)])).collect();
        f.render_widget(Paragraph::new(lines), kv);
        let mut hint = hints(v, app).to_string();
        hint = hint.replace(" · ", "\n");
        let hl: Vec<&str> = hint.lines().collect();
        let cols = hl.chunks(5).map(|c| c.iter().map(|s| format!("<{}>", s.split_whitespace().next().unwrap_or("")) + " " + &s.split_whitespace().skip(1).collect::<Vec<_>>().join(" ")).collect::<Vec<_>>()).collect::<Vec<_>>();
        let mut lines = vec![];
        for row in 0..5 {
            let mut spans = vec![];
            for c in &cols {
                if let Some(s) = c.get(row) {
                    spans.push(format!("{:<26}", trunc(s, 25)).fg(ACCENT));
                }
            }
            lines.push(Line::from(spans));
        }
        f.render_widget(Paragraph::new(lines), keys);
        f.render_widget(Paragraph::new(vec![Line::from(" _"), Line::from("| |_  ___"), Line::from("|  _|/ -_)"), Line::from("|_|  \\___|"), Line::from(" hame".fg(DIM))]).fg(Color::Yellow), logo);
    }
    if let Some(c) = &v.cmdline {
        f.render_widget(Paragraph::new(Line::from(vec![if c.starts_with('/') { "".into() } else { ":".fg(ACCENT) }, c.clone().into(), "▏".fg(ACCENT)])).block(Block::bordered().border_style(Style::new().fg(ACCENT))), cmd);
    }
    let title = match &v.obj {
        Obj::Home => {
            let res = App::c_resources()[v.tab];
            let n = app.list_for(v).len();
            let filt = if v.filter.is_empty() { String::new() } else { format!(" </{}>", v.filter) };
            format!(" {}({})[{n}]{filt} ", res, "hame")
        }
        o => format!(" {} ", app.obj_title(o)),
    };
    let b = Block::bordered().border_style(Style::new().fg(ACCENT)).title(title.fg(Color::White).bold()).title_alignment(ratatui::layout::Alignment::Center);
    let inner = b.inner(body);
    f.render_widget(b, body);
    match &v.obj {
        Obj::Home | Obj::Inbox => draw_table(f, inner, app, v),
        _ => body_for(f, inner, app, v),
    }
    let mut crumbs_sp: Vec<Span> = vec![];
    for o in v.back.iter().chain(std::iter::once(&v.obj)) {
        let label = match o {
            Obj::Home => "home".to_string(),
            Obj::Thread(id) => format!("thread:t{id}"),
            Obj::Inbox => "needs-you".into(),
            other => trunc(&app.obj_title(other), 14).to_lowercase(),
        };
        crumbs_sp.push(format!(" <{label}> ").fg(Color::Black).bg(if o == &v.obj { Color::Yellow } else { ACCENT }));
        crumbs_sp.push(" ".into());
    }
    f.render_widget(Line::from(crumbs_sp), crumbs);
}

fn draw_table(f: &mut Frame, area: Rect, app: &App, v: &View) {
    let entries = app.list_for(v);
    let header = Row::new(["", "KIND", "NAME", "DETAIL"]).style(Style::new().fg(Color::White).bold());
    let rows: Vec<Row> = entries
        .iter()
        .enumerate()
        .map(|(i, e)| {
            let r = Row::new(vec![Cell::from(e.glyph.0.clone().fg(e.glyph.1)), Cell::from(e.kind.to_uppercase()), Cell::from(e.title.clone()), Cell::from(e.meta.clone())]);
            if i == v.sel {
                r.style(Style::new().bg(ACCENT).fg(Color::Black))
            } else {
                r.style(Style::new().fg(if e.kind == "needs" { Color::Magenta } else { ACCENT }))
            }
        })
        .collect();
    f.render_widget(Table::new(rows, [Constraint::Length(2), Constraint::Length(9), Constraint::Percentage(55), Constraint::Fill(1)]).header(header), area);
}

// ---------------- object bodies (shared) ----------------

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
        let tw = (width as usize).saturating_sub(6) * 3 / 5;
        let mut l = Line::from(vec![format!("  {} ", e.glyph.0).fg(e.glyph.1), format!("{:<tw$}", trunc(&e.title, tw)).into(), format!(" {}", e.meta).fg(DIM)]);
        if e.kind == "hidden" {
            l = l.fg(DIM).italic();
        }
        if Some(i) == sel {
            l = l.bg(Color::Rgb(50, 50, 80));
        }
        lines.push(l);
    }
    lines
}

fn home_body(f: &mut Frame, area: Rect, app: &App, v: &View) {
    let entries = app.list_for(v);
    let [gitl, rest] = Layout::vertical([Constraint::Length(2), Constraint::Fill(1)]).areas(area);
    f.render_widget(Paragraph::new(vec![Line::from(vec![" main ".fg(Color::LightBlue), "↑0 ↓0 · clean · 2 worktrees · ".fg(DIM), format!("{} need you", app.inbox.len()).fg(Color::Magenta)]), Line::from("")]), gitl);
    if app.variant == 1 {
        // B: threads live in the rail, so home is a dashboard of the rest.
        let [left, right] = Layout::horizontal([Constraint::Fill(1), Constraint::Fill(1)]).areas(rest);
        let sel = if v.rail_focus { None } else { Some(v.sel) };
        f.render_widget(Paragraph::new(section_list(&entries, sel, left.width)).block(Block::bordered().title(" Activity ").border_style(Style::new().fg(DIM))), left);
        let mut lines = vec![Line::from(" Terminals".bold())];
        for t in terminals() {
            lines.push(Line::from(vec![if t.failed { "  ✗ ".fg(Color::Red) } else { "  ▣ ".fg(ACCENT) }, t.title.into()]));
        }
        lines.push(Line::from(""));
        lines.push(Line::from(" Worktrees".bold()));
        lines.push(Line::from("  wt/cleanup-race  · Worktree cleanup…".fg(DIM)));
        lines.push(Line::from("  wt/settings-schema · setup failed".fg(Color::Red)));
        f.render_widget(Paragraph::new(lines).block(Block::bordered().title(" Workspace ").border_style(Style::new().fg(DIM))), right);
        return;
    }
    let sel = v.sel.min(entries.len().saturating_sub(1));
    let lines = section_list(&entries, Some(sel), rest.width);
    // keep the selection visible
    let sel_line = lines.iter().position(|l| l.style.bg == Some(Color::Rgb(50, 50, 80))).unwrap_or(0) as u16;
    let scroll = sel_line.saturating_sub(rest.height.saturating_sub(3));
    f.render_widget(Paragraph::new(lines).scroll((scroll, 0)), rest);
}

fn inbox_body(f: &mut Frame, area: Rect, app: &App, v: &View) {
    let mut lines = vec![Line::from(" Everything waiting on you, across Environments. Answer from any device.".fg(DIM)), Line::from("")];
    if app.inbox.is_empty() {
        lines.push(Line::from("  Nothing needs you. ✓".fg(Color::Green)));
    }
    for (i, n) in app.inbox.iter().enumerate() {
        let sel = i == v.sel;
        let bg = if sel { Color::Rgb(50, 50, 80) } else { Color::Reset };
        lines.push(Line::from(vec![format!(" ◆ {:<9}", n.kind).fg(Color::Magenta).bold(), n.source.to_string().bold(), format!("  · {}", n.env).fg(DIM)]).bg(bg));
        lines.push(Line::from(format!("   {}", n.text)).bg(bg));
        let mut opts = vec!["   ".into()];
        for o in n.options {
            let (k, rest) = o.split_once(' ').unwrap_or((o, ""));
            opts.push(format!("[{k}]").fg(Color::Yellow));
            opts.push(format!(" {rest}   ").into());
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
    for (i, chunk) in wrap(text, width.saturating_sub(16)).into_iter().enumerate() {
        let mut spans = vec![if i == 0 { prefix.clone() } else { "    ".into() }, Span::styled(chunk, style)];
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
    let mut out: Vec<Line> = vec![];
    let rule = |label: String, c: Color| {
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
    for item in log_for(id) {
        match item {
            Item::SessionStart { label } => {
                out.push(Line::from(""));
                out.push(rule(label.to_string(), Color::LightBlue));
            }
            Item::Fresh => {
                out.push(Line::from(""));
                out.push(rule("Fresh session · harness context cleared, log continues".into(), Color::Yellow));
            }
            Item::User(t, m) => {
                out.push(Line::from(""));
                out.extend(text_lines("  › ".fg(ACCENT).bold(), t, Style::new().bold(), m, width));
            }
            Item::Assistant(t, m) => out.extend(text_lines("    ".into(), t, Style::new(), m, width)),
            Item::Tool { name, detail, ok, mark } => {
                if app.activity == 2 || (app.activity == 1 && ok && mark != Mark::Rewound) {
                    continue;
                }
                let g = if ok { "✓".fg(Color::Green) } else { "✗".fg(Color::Red) };
                let mut spans = vec!["    ".into(), g, format!(" {name} ").bold().fg(Color::Gray), trunc(detail, width.saturating_sub(30)).fg(DIM)];
                if mark == Mark::Rewound {
                    spans = spans.into_iter().map(|s| s.crossed_out().fg(DIM)).collect();
                }
                if let Some(t) = mark_tag(mark) {
                    spans.push(" ".into());
                    spans.push(t);
                }
                out.push(Line::from(spans));
            }
            Item::Subagent { name, status, summary, .. } => {
                if app.activity == 2 {
                    continue;
                }
                let c = if status == "running" { Color::Yellow } else { Color::Green };
                out.push(Line::from(vec!["    ◇ ".fg(c), "Subagent ".fg(DIM), name.to_string().bold(), format!("  {status}").fg(c), format!(" · {summary}").fg(DIM), "  ^S".fg(DIM)]));
            }
            Item::Plan { steps } => {
                out.push(Line::from("    ┌ Plan ──────────────────────────".fg(Color::LightMagenta)));
                for (i, s) in steps.iter().enumerate() {
                    out.push(Line::from(vec!["    │ ".fg(Color::LightMagenta), format!("{}. {s}", i + 1).into()]));
                }
                out.push(Line::from(vec!["    └ ".fg(Color::LightMagenta), " ^Y Implement ".fg(Color::Black).bg(Color::LightMagenta), "  or keep planning in the composer".fg(DIM)]));
            }
            Item::PrCard => {
                out.push(Line::from(vec!["    ┌ ".fg(Color::Green), "PR #57 ".bold(), "fix(stead): wait for holder exit before worktree removal".into()]));
                out.push(Line::from(vec!["    │ ".fg(Color::Green), "open".fg(Color::Green), " · checks ".fg(DIM), "✗ clippy".fg(Color::Red), " ✓ test ✓ fmt".fg(Color::Green), " · review ".fg(DIM), "approved".fg(Color::Green), " · mergeable ".fg(DIM), "blocked".fg(Color::Yellow)]));
                out.push(Line::from(vec!["    └ ".fg(Color::Green), "^O open in browser · auto-settles on merge".fg(DIM)]));
            }
            Item::IssueLink => out.push(Line::from(vec!["    ↳ ".fg(DIM), "linked issue ".fg(DIM), "#41 worktree survives settle".into(), " · open".fg(Color::Green)])),
            Item::Question { q, options } => {
                if app.answered.contains(&id) {
                    out.push(Line::from(vec!["    ? ".fg(Color::Magenta), q.to_string().fg(DIM), "  answered".fg(Color::Green)]));
                    continue;
                }
                out.push(Line::from(""));
                out.push(Line::from(vec!["    ◆ ".fg(Color::Magenta), q.to_string().bold().fg(Color::Magenta)]));
                for (i, o) in options.iter().enumerate() {
                    out.push(Line::from(vec![format!("      [{}] ", i + 1).fg(Color::Yellow), o.to_string().into()]));
                }
                out.push(Line::from("      or type a free-text answer below".fg(DIM)));
            }
            Item::UsageLimit => {
                let t = app.thread(id);
                if t.status != Status::Limited {
                    out.push(Line::from("    ⏸ usage limit (resumed)".fg(DIM)));
                    continue;
                }
                out.push(Line::from(""));
                out.push(Line::from(vec![" ⏸ Usage limit reached ".fg(Color::Black).bg(Color::LightRed), "  resets 14:00 (in 2h 13m)".fg(Color::LightRed)]));
                out.push(Line::from(vec!["   ^R Resume now   ".fg(Color::Yellow), format!("^A Resume at reset: {}", if app.limit_armed { "armed ✓" } else { "off" }).fg(if app.limit_armed { Color::Green } else { DIM })]));
            }
        }
    }
    out
}

fn ctx_meter(pct: usize) -> Vec<Span<'static>> {
    let n = pct / 10;
    let c = if pct > 80 { Color::Red } else if pct > 60 { Color::Yellow } else { Color::Green };
    vec!["ctx ".fg(DIM), "▰".repeat(n).fg(c), "▱".repeat(10 - n).fg(DIM), format!(" {pct}%").fg(c)]
}

fn thread_body(f: &mut Frame, area: Rect, app: &App, v: &View, id: usize) {
    let t = app.thread(id);
    let queue = app.queues.get(&id).cloned().unwrap_or_default();
    let question_open = id == 2 && !app.answered.contains(&2);
    let header_h = if app.variant == 2 { 2 } else { 3 };
    let [head, log, q, comp] = Layout::vertical([Constraint::Length(header_h), Constraint::Fill(1), Constraint::Length(queue.len() as u16 + u16::from(!queue.is_empty())), Constraint::Length(3)]).areas(area);

    // header: harness, status, sessions, lineage, git, ctx
    let (sg, sc) = t.status.glyph();
    let (hn, hc) = t.harness.tag();
    let section = match t.section {
        Section::Pinned => " pinned",
        Section::Settled => " settled",
        Section::Archived => " archived",
        Section::Active => "",
    };
    let mut l1 = vec![format!(" {sg} ").fg(sc), format!(" {hn} ").fg(Color::Black).bg(hc), format!(" {} ", t.profile).fg(DIM), section.to_string().fg(Color::Yellow), "   ".into()];
    l1.extend(ctx_meter(if id == 1 { 62 } else { 18 }));
    if app.activity > 0 {
        l1.push(["", "  · hiding successful", "  · Zen"][app.activity as usize].fg(Color::Yellow));
    }
    let mut lines = vec![Line::from(l1)];
    let l2 = if id == 1 {
        Line::from(vec!["   sessions ".fg(DIM), "s1 claude".fg(DIM), " → ".fg(DIM), "s2 pi (handoff)".fg(DIM), " → ".fg(DIM), "s3 claude ●".fg(Color::LightBlue), "   ⑂ forked from “Refactor holder spool” @ turn 4".fg(Color::LightMagenta)])
    } else if let Some(o) = t.origin {
        Line::from(vec!["   ".into(), format!("⇠ {o}").fg(Color::LightMagenta)])
    } else {
        Line::from("   sessions s1 ●".fg(DIM))
    };
    lines.push(l2);
    if header_h == 3 {
        lines.push(git_line(t));
    }
    f.render_widget(Paragraph::new(lines), head);

    let log_lines = thread_log(app, id, log.width as usize, None);
    let total = log_lines.len() as u16;
    let scroll = total.saturating_sub(log.height).saturating_sub(v.scroll);
    f.render_widget(Paragraph::new(log_lines).scroll((scroll, 0)), log);

    if !queue.is_empty() {
        let mut ql = vec![Line::from(vec![" Queued ".fg(DIM), format!("{} · ↑ select · e edit · x cancel · Shift-↑↓ reorder", queue.len()).fg(DIM)])];
        for (i, m) in queue.iter().enumerate() {
            let s = Line::from(vec![format!("  {}. ", i + 1).fg(Color::Yellow), m.clone().into()]);
            ql.push(if v.qsel == Some(i) { s.bg(Color::Rgb(50, 50, 80)) } else { s });
        }
        f.render_widget(Paragraph::new(ql), q);
    }

    let (label, color) = if question_open {
        (" Answer the question · 1-3 picks an option · steering disabled ".to_string(), Color::Magenta)
    } else if t.status == Status::Working && t.harness.can_steer() {
        (" ⏎ steer · Tab queue · Alt-⏎ interrupt & send ".to_string(), ACCENT)
    } else if t.status == Status::Working {
        (format!(" {} can't steer: ⏎ queues · Alt-⏎ interrupt & send ", t.harness.tag().0), Color::Yellow)
    } else {
        (" ⏎ send · / commands · $ skills ".to_string(), ACCENT)
    };
    let text = if v.composer.is_empty() { Line::from(vec!["▏".fg(color), "Message…".fg(DIM)]) } else { Line::from(vec![v.composer.clone().into(), "▏".fg(color)]) };
    f.render_widget(Paragraph::new(text).block(Block::bordered().border_type(BorderType::Rounded).border_style(Style::new().fg(color)).title(label.fg(color))), comp);
}

fn subagent_body(f: &mut Frame, area: Rect, app: &App, v: &View, tid: usize, sid: usize) {
    let s = subagents().into_iter().find(|s| s.sid == sid).unwrap();
    let [head, log, comp] = Layout::vertical([Constraint::Length(3), Constraint::Fill(1), Constraint::Length(3)]).areas(area);
    let (hn, hc) = s.harness.tag();
    let mut acts = vec!["   ".into()];
    if s.live && s.can_stop {
        acts.push(" ^X Stop ".fg(Color::Black).bg(Color::Red));
        acts.push(" ".into());
    }
    if s.live && s.can_background {
        acts.push(" ^G Background ".fg(Color::Black).bg(Color::Gray));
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
            Line::from(vec![if s.live { " ● ".fg(Color::Yellow) } else { " ✓ ".fg(Color::Green) }, format!(" {hn} ").fg(Color::Black).bg(hc), " subagent of ".fg(DIM), app.thread(tid).title.to_string().bold()]),
            Line::from(acts),
            Line::from(""),
        ]),
        head,
    );
    f.render_widget(Paragraph::new(thread_log(app, tid, log.width as usize, Some(sid))), log);
    let (label, c) = if s.live && s.can_steer { (" steer this subagent directly ".to_string(), ACCENT) } else { (format!(" via parent → “{}” ", trunc(app.thread(tid).title, 30)), Color::Yellow) };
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
    let [tabs, body] = Layout::vertical([Constraint::Length(2), Constraint::Fill(1)]).areas(area);
    f.render_widget(Tabs::new(["Environment: devbox", "Project: hame", "Harness profiles", "This Device"]).select(v.tab).highlight_style(Style::new().fg(Color::Black).bg(ACCENT)).divider("│"), tabs);
    let rows: Vec<Row> = match v.tab {
        0 | 1 => env_settings()
            .into_iter()
            .map(|(k, val, src)| {
                let (src, val) = if v.tab == 1 && app.overrides.contains(k) { ("project: hame", if k == "worktrees.setup_command" { val } else { "(override)" }) } else if src.starts_with("project") { ("environment", "mise install") } else { (src, val) };
                let c = match src {
                    "default" => DIM,
                    "environment" => Color::LightBlue,
                    _ => Color::Yellow,
                };
                Row::new(vec![Cell::from(k), Cell::from(val), Cell::from(format!("● {src}").fg(c))])
            })
            .collect(),
        2 => profiles().into_iter().map(|(n, d)| Row::new(vec![Cell::from(n), Cell::from(d), Cell::from("stead.toml".fg(DIM))])).collect(),
        _ => device_prefs()
            .into_iter()
            .enumerate()
            .map(|(i, (k, val, _))| {
                let mark = match app.device_keep.get(&i) {
                    Some(true) => "keep".fg(Color::Green),
                    Some(false) => "drop".fg(Color::Red),
                    None => "? decide".fg(Color::Yellow),
                };
                Row::new(vec![Cell::from(k), Cell::from(val), Cell::from(mark)])
            })
            .collect(),
    };
    let rows: Vec<Row> = rows.into_iter().enumerate().map(|(i, r)| if i == v.sel { r.style(Style::new().bg(Color::Rgb(50, 50, 80))) } else { r }).collect();
    let hdr = match v.tab {
        0 | 1 => ["KEY", "VALUE", "FROM"],
        2 => ["PROFILE", "HARNESS · MODEL · APPROVALS", "STORED IN"],
        _ => ["PREFERENCE (client.toml)", "VALUE", "IN v1?"],
    };
    let note = match v.tab {
        0 => "Values from stead.toml on devbox. Same file mise writes its keys into.",
        1 => "Effective values for this Project. o adds an override for the key, x clears it.",
        2 => "Harness profiles live in [profiles.<slug>].",
        _ => "Per-Device display preferences. Space toggles keep/drop: this is the decision the ticket asks for.",
    };
    let [n, t] = Layout::vertical([Constraint::Length(2), Constraint::Fill(1)]).areas(body);
    f.render_widget(Line::from(format!(" {note}").fg(DIM)), n);
    f.render_widget(Table::new(rows, [Constraint::Percentage(40), Constraint::Percentage(40), Constraint::Fill(1)]).header(Row::new(hdr).bold()), t);
}

fn diff_body(f: &mut Frame, area: Rect, app: &App, v: &View, id: usize) {
    let [tabs, body] = Layout::vertical([Constraint::Length(2), Constraint::Fill(1)]).areas(area);
    f.render_widget(Tabs::new(["1 This turn", "2 Whole Thread", "3 Uncommitted", "4 Branch vs main"]).select(v.tab).highlight_style(Style::new().fg(Color::Black).bg(ACCENT)).divider("│"), tabs);
    let [files, hunks] = Layout::horizontal([Constraint::Length(34), Constraint::Fill(1)]).areas(body);
    let fl = [("M", "crates/stead/src/worktree.rs", "+22 −6"), ("M", "crates/stead/src/holder.rs", "+4 −1"), ("A", "tests/worktree.rs", "+61"), ("M", "Cargo.lock", "collapsed")];
    let mut lines = vec![Line::from(format!(" {} · {}", app.thread(id).branch, ["turn 6", "turns 1–6", "working tree", "main...HEAD"][v.tab]).fg(DIM))];
    if v.tab == 1 {
        lines.push(Line::from(" turn 3 merged · turn 5 pulled".fg(Color::LightMagenta)));
    }
    for (i, (s, p, d)) in fl.iter().enumerate() {
        let l = Line::from(vec![format!(" {s} ").fg(if *s == "A" { Color::Green } else { Color::Yellow }), trunc(p, 22).into(), format!(" {d}").fg(DIM)]);
        lines.push(if i == v.sel { l.bg(Color::Rgb(50, 50, 80)) } else { l });
    }
    f.render_widget(Paragraph::new(lines).block(Block::new().borders(Borders::RIGHT).border_style(Style::new().fg(DIM))), files);
    let h = vec![
        Line::from("@@ -80,9 +80,22 @@ impl Worktrees".fg(ACCENT)),
        Line::from("   pub async fn remove(&self, wt: &Worktree) -> Result<()> {"),
        Line::from("-      self.git.worktree_remove(&wt.path).await".fg(Color::Red)),
        Line::from("+      self.holders.wait_exit(wt.holders()).await?;".fg(Color::Green)),
        Line::from("+      match self.git.worktree_remove(&wt.path).await {".fg(Color::Green)),
        Line::from("+          Err(e) if e.is_busy() => self.retry_once(wt).await,".fg(Color::Green)),
        Line::from("+          r => r,".fg(Color::Green)),
        Line::from("+      }".fg(Color::Green)),
        Line::from("   }"),
    ];
    f.render_widget(Paragraph::new(h), hunks);
}

fn external_body(f: &mut Frame, area: Rect, title: &str, kind: &str) {
    let body = match kind {
        "takeover" => vec![
            Line::from(" ╭───────────────────────────────────────────╮".fg(Color::Rgb(217, 119, 87))),
            Line::from(" │ ✻ Claude Code  (native TUI, Takeover)      │".fg(Color::Rgb(217, 119, 87))),
            Line::from(" ╰───────────────────────────────────────────╯".fg(Color::Rgb(217, 119, 87))),
            Line::from(""),
            Line::from(" > /cost".fg(Color::White)),
            Line::from("   Total cost: $1.84".fg(DIM)),
            Line::from(""),
            Line::from(" stead catches up the Thread log from the session file and marks".fg(DIM)),
            Line::from(" these items “during Takeover”.".fg(DIM)),
        ],
        "editor" => (1..12).map(|i| Line::from(vec![format!("{:>4} ", 80 + i).fg(DIM), if i == 8 { "        self.holders.wait_exit(wt.holders()).await?;".into() } else { "~".fg(Color::Blue) }])).collect(),
        _ => vec![Line::from("delta: crates/stead/src/worktree.rs".fg(Color::LightBlue)), Line::from("─────────────────────────────".fg(DIM)), Line::from("+ self.holders.wait_exit(wt.holders()).await?;".fg(Color::Green))],
    };
    let [t, b] = Layout::vertical([Constraint::Length(1), Constraint::Fill(1)]).areas(area);
    f.render_widget(Line::from(format!(" $ {title}").fg(Color::Yellow)), t);
    f.render_widget(Paragraph::new(body).bg(Color::Rgb(15, 15, 15)), b);
}

// ---------------- pickers ----------------

fn draw_picker(f: &mut Frame, area: Rect, app: &App, p: &crate::Picker) {
    let items = app.picker_items(p);
    let title = match &p.kind {
        PickerKind::GoTo => " Go to (threads, terminals, subagents, views) ".to_string(),
        PickerKind::NewEnv => " New thread 1/3 · Environment ".to_string(),
        PickerKind::NewProject(e) => format!(" New thread 2/3 · Project on {e} "),
        PickerKind::NewProfile(..) => " New thread 3/3 · Harness profile ".to_string(),
        PickerKind::Files => " Files · opens $EDITOR +line ".to_string(),
        PickerKind::Slash { skills_only: true } => " Skills ($) ".to_string(),
        PickerKind::Slash { .. } => " / hame · harness · skills ".to_string(),
    };
    let w = area.width.min(76).max(30);
    let h = (items.len() as u16 + 4).min(area.height.saturating_sub(2)).max(5);
    let r = Rect { x: area.x + (area.width.saturating_sub(w)) / 2, y: area.y + 2.min(area.height.saturating_sub(h)), width: w, height: h };
    f.render_widget(Clear, r);
    let b = Block::bordered().border_type(BorderType::Rounded).border_style(Style::new().fg(ACCENT)).title(title.bold());
    let inner = b.inner(r);
    f.render_widget(b, r);
    let mut lines = vec![Line::from(vec!["› ".fg(ACCENT), p.query.clone().into(), "▏".fg(ACCENT)]), Line::from("")];
    let start = p.sel.saturating_sub(inner.height.saturating_sub(3) as usize);
    for (i, (a, d, _)) in items.iter().enumerate().skip(start) {
        let l = Line::from(vec![format!(" {:<30}", trunc(a, 30)).into(), format!(" {}", trunc(d, (w as usize).saturating_sub(36))).fg(DIM)]);
        lines.push(if i == p.sel { l.bg(Color::Rgb(50, 50, 80)) } else { l });
    }
    f.render_widget(Paragraph::new(Text::from(lines)), inner);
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
