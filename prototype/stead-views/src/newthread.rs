//! PROTOTYPE — the New thread picker (soodoh/stead#52 round 10). A Thread is stead's take on a
//! herdr workspace, so New thread opens a fuzzy picker like the owner's sesh popup (zoxide plus
//! known places) crossed with T3's project picker: Projects grouped by repository across
//! Environments (T3's `sidebarProjectGroupingMode = "repository"`), directories under the
//! configured roots, zoxide, and clone-by-URL. Choosing one creates a real, empty Thread at the
//! top of the sidebar, which owns tabs and panes from the start.

use crate::App;
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::layout::Rect;
use ratatui::style::{Color, Style, Stylize};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Clear, Paragraph};
use ratatui::Frame;

const DIM: Color = Color::DarkGray;
const SEL: Color = Color::Rgb(50, 50, 80);

#[derive(Clone)]
pub enum Kind {
    /// A registered Project: (name, repo, [(environment, path)]).
    Project(&'static str, &'static str, Vec<(&'static str, String)>),
    /// A directory under a configured root, or from zoxide: (environment, path, is a git repo).
    Dir(&'static str, String, bool),
    Clone(String),
}

#[derive(Clone)]
pub struct Row {
    pub section: &'static str,
    pub kind: Kind,
}

pub struct Nt {
    pub query: String,
    pub sel: usize,
    /// Which Environment of a grouped Project is chosen (←/→).
    pub env: usize,
    pub prefill: Option<String>,
}

fn home() -> String {
    std::env::var("HOME").unwrap_or_default()
}
fn tilde(p: &str) -> String {
    let h = home();
    if !h.is_empty() && p.starts_with(&h) { p.replacen(&h, "~", 1) } else { p.to_string() }
}

/// Registered Projects, grouped by repository identity (normalised remote URL).
fn projects() -> Vec<Kind> {
    vec![
        Kind::Project("stead", "github.com/soodoh/stead", vec![("devbox", "~/Projects/stead".into()), ("docker-host", "~/Projects/stead".into())]),
        Kind::Project("dotfiles", "github.com/soodoh/dotfiles", vec![("devbox", "~/.local/share/dotfiles-repo".into()), ("docker-host", "~/dotfiles".into()), ("mac-mini", "~/.local/share/dotfiles-repo".into())]),
        Kind::Project("homelab", "github.com/soodoh/homelab", vec![("docker-host", "/srv/homelab".into())]),
    ]
}

/// `new_thread.roots` (default ~/Projects) on this machine, read for real; registered ones skipped.
fn roots() -> Vec<Kind> {
    let mut v = vec![];
    let root = format!("{}/Projects", home());
    if let Ok(rd) = std::fs::read_dir(&root) {
        let mut ds: Vec<_> = rd.flatten().filter(|e| e.path().is_dir()).collect();
        ds.sort_by_key(|e| e.file_name());
        for e in ds {
            let name = e.file_name().to_string_lossy().to_string();
            if name.starts_with('.') || name == "stead" {
                continue;
            }
            let git = e.path().join(".git").exists();
            v.push(Kind::Dir("devbox", tilde(&e.path().display().to_string()), git));
        }
    }
    v.push(Kind::Dir("docker-host", "~/Projects/media-stack".into(), true));
    v
}

/// zoxide's list, read for real when it's installed (`new_thread.zoxide = true`).
fn zoxide() -> Vec<Kind> {
    let out = std::process::Command::new("zoxide").args(["query", "-l"]).output().ok().filter(|o| o.status.success());
    let paths: Vec<String> = match out {
        Some(o) => String::from_utf8_lossy(&o.stdout).lines().take(12).map(String::from).collect(),
        None => ["/home/dev/.config/fish", "/home/dev/Downloads/scratch", "/tmp/stead-pages", "/home/dev/.local/share/dotfiles-repo/pi-extensions"].iter().map(|s| s.to_string()).collect(),
    };
    paths.into_iter().map(|p| Kind::Dir("devbox", tilde(&p), std::path::Path::new(&p).join(".git").exists())).collect()
}

fn label(k: &Kind) -> String {
    match k {
        Kind::Project(n, r, _) => format!("{n} {r}"),
        Kind::Dir(e, p, _) => format!("{p} {e}"),
        Kind::Clone(u) => u.clone(),
    }
}

/// Subsequence match, case-insensitive; lower is better.
pub fn score(hay: &str, q: &str) -> Option<usize> {
    if q.is_empty() {
        return Some(0);
    }
    let h: Vec<char> = hay.to_lowercase().chars().collect();
    let mut pos = 0;
    let mut first = None;
    let mut gaps = 0;
    for qc in q.to_lowercase().chars().filter(|c| !c.is_whitespace()) {
        let i = (pos..h.len()).find(|i| h[*i] == qc)?;
        gaps += i - pos;
        first.get_or_insert(i);
        pos = i + 1;
    }
    Some(gaps + first.unwrap_or(0))
}

pub fn rows(q: &str) -> Vec<Row> {
    let mut out = vec![];
    let looks_like_url = q.contains("github.com") || q.starts_with("git@") || (q.matches('/').count() == 1 && !q.contains(' ') && !q.starts_with('~') && !q.starts_with('/') && q.len() > 3);
    for (section, items) in [("Projects", projects()), ("~/Projects", roots()), ("zoxide", zoxide())] {
        let mut scored: Vec<(usize, Kind)> = items.into_iter().filter_map(|k| score(&label(&k), q).map(|s| (s, k))).collect();
        if !q.is_empty() {
            scored.sort_by_key(|(s, _)| *s);
        }
        out.extend(scored.into_iter().map(|(_, kind)| Row { section, kind }));
    }
    if looks_like_url {
        out.push(Row { section: "Clone", kind: Kind::Clone(q.trim_start_matches("https://").to_string()) });
    }
    out
}

pub fn open(app: &mut App, prefill: Option<String>) {
    app.nt = Some(Nt { query: String::new(), sel: 0, env: 0, prefill });
}

pub fn key(app: &mut App, k: KeyEvent) {
    let nt = app.nt.as_mut().unwrap();
    let rs = rows(&nt.query);
    let n = rs.len();
    let ctrl = k.modifiers.contains(KeyModifiers::CONTROL);
    let envs_of = |r: Option<&Row>| match r.map(|r| &r.kind) {
        Some(Kind::Project(_, _, es)) => es.len(),
        _ => 1,
    };
    match k.code {
        KeyCode::Esc => app.nt = None,
        KeyCode::Char('g') if ctrl => app.nt = None,
        KeyCode::Down | KeyCode::Tab => {
            nt.sel = (nt.sel + 1).min(n.saturating_sub(1));
            nt.env = 0;
        }
        KeyCode::Char('n' | 'j') if ctrl => {
            nt.sel = (nt.sel + 1).min(n.saturating_sub(1));
            nt.env = 0;
        }
        KeyCode::Up | KeyCode::BackTab => {
            nt.sel = nt.sel.saturating_sub(1);
            nt.env = 0;
        }
        KeyCode::Char('p' | 'k') if ctrl => {
            nt.sel = nt.sel.saturating_sub(1);
            nt.env = 0;
        }
        KeyCode::Right => nt.env = (nt.env + 1) % envs_of(rs.get(nt.sel)),
        KeyCode::Left => nt.env = (nt.env + envs_of(rs.get(nt.sel)) - 1) % envs_of(rs.get(nt.sel)),
        KeyCode::Backspace => {
            nt.query.pop();
            nt.sel = 0;
        }
        KeyCode::Char(c) if !ctrl => {
            nt.query.push(c);
            nt.sel = 0;
        }
        KeyCode::Enter => {
            let Some(r) = rs.get(nt.sel).cloned() else { return };
            let env_i = nt.env;
            let prefill = nt.prefill.clone();
            choose(app, r, env_i, prefill);
        }
        _ => {}
    }
}

pub fn choose(app: &mut App, r: Row, env_i: usize, prefill: Option<String>) {
    match r.kind {
        Kind::Project(name, _, es) => {
            let (env, path) = es[env_i.min(es.len() - 1)].clone();
            app.nt = None;
            app.new_thread_in(name, env, &path, prefill);
        }
        Kind::Dir(env, path, true) => {
            let name: &'static str = Box::leak(path.rsplit('/').next().unwrap_or("project").to_string().into_boxed_str());
            app.nt = None;
            app.new_thread_in(name, env, &path, prefill);
            app.toast = Some(format!("Added {path} on {env} as a Project, and opened a new thread in it"));
        }
        Kind::Dir(_, path, false) => app.toast = Some(format!("{path} isn't a git repository. stead Projects are git repos: `git init` it first")),
        Kind::Clone(url) => {
            let name: &'static str = Box::leak(url.trim_end_matches(".git").rsplit('/').next().unwrap_or("repo").to_string().into_boxed_str());
            app.nt = None;
            app.new_thread_in(name, "devbox", &format!("~/Projects/{name}"), prefill);
            app.toast = Some(format!("Cloning {url} into ~/Projects/{name} on devbox; the thread starts when it's done"));
        }
    }
}

fn env_chip(e: &str, on: bool) -> Span<'static> {
    if on { format!(" {e} ").fg(Color::Black).bg(Color::Cyan) } else { format!(" {e} ").fg(Color::Gray).bg(Color::Rgb(40, 40, 48)) }
}

pub fn draw(f: &mut Frame, area: Rect, app: &App) {
    let Some(nt) = &app.nt else { return };
    let rs = rows(&nt.query);
    let w = area.width.min(96);
    let h = area.height.saturating_sub(4).min(30);
    let r = Rect { x: area.x + area.width.saturating_sub(w) / 2, y: area.y + 2, width: w, height: h };
    *app.modal.borrow_mut() = Some(r);
    f.render_widget(Clear, r);
    let b = Block::bordered().border_type(BorderType::Rounded).border_style(Style::new().fg(Color::Cyan)).title(" New thread ".bold()).title_bottom(Line::from(" Enter new thread · ←/→ environment · type a URL or owner/repo to clone · Esc ").fg(DIM));
    let inner = b.inner(r);
    f.render_widget(b, r);
    let mut lines: Vec<(Line, Option<usize>)> = vec![(Line::from(vec!["› ".fg(Color::Cyan), nt.query.clone().into(), "▏".fg(Color::Cyan), "   project, directory, zoxide or repo URL".fg(DIM)]), None), (Line::from(""), None)];
    let mut last = "";
    let iw = inner.width as usize;
    for (i, row) in rs.iter().enumerate() {
        if row.section != last {
            last = row.section;
            let note = match row.section {
                "Projects" => "  grouped by repository across Environments",
                "~/Projects" => "  new_thread.roots",
                "zoxide" => "  new_thread.zoxide",
                _ => "",
            };
            lines.push((Line::from(vec![format!(" {}", row.section.to_uppercase()).bold().fg(Color::Gray), note.fg(DIM)]), None));
        }
        let on = i == nt.sel;
        let mut s: Vec<Span> = vec![if on { "▌".fg(Color::LightMagenta) } else { " ".into() }];
        match &row.kind {
            Kind::Project(n, repo, es) => {
                s.push("\u{f02a2} ".fg(Color::LightRed)); // nf-md-git
                s.push(format!("{n:<12}").fg(Color::White).bold());
                s.push(format!("{repo:<30}").fg(DIM));
                for (j, (e, _)) in es.iter().enumerate() {
                    s.push(env_chip(e, j == if on { nt.env } else { 0 }));
                    s.push(" ".into());
                }
            }
            Kind::Dir(e, p, git) => {
                s.push(if *git { "\u{f02a2} ".fg(Color::Gray) } else { "\u{f024b} ".fg(DIM) }); // git / nf-md-folder
                let pw = iw.saturating_sub(30);
                s.push(format!("{:<pw$}", p.chars().take(pw).collect::<String>()).fg(if *git { Color::White } else { DIM }));
                s.push(env_chip(e, false));
                if !git {
                    s.push("  not a git repo".fg(DIM));
                }
            }
            Kind::Clone(u) => {
                s.push("\u{f0b7d} ".fg(Color::Cyan)); // nf-md-cloud_download_outline
                s.push(format!("Clone {u} into ~/Projects").fg(Color::White));
                s.push("  ".into());
                s.push(env_chip("devbox", true));
            }
        }
        let l = Line::from(s);
        lines.push((if on { l.bg(SEL) } else { l }, Some(i)));
    }
    let sel_line = lines.iter().position(|(_, i)| *i == Some(nt.sel)).unwrap_or(0);
    let hh = inner.height as usize;
    let scroll = sel_line.saturating_sub(hh.saturating_sub(3));
    for (n, (_, i)) in lines.iter().enumerate().skip(scroll).take(hh) {
        if let Some(i) = i {
            app.hits.borrow_mut().push((Rect { x: inner.x, y: inner.y + (n - scroll) as u16, width: inner.width, height: 1 }, crate::Hit::NewRow(*i)));
        }
    }
    f.render_widget(Paragraph::new(lines.into_iter().map(|(l, _)| l).collect::<Vec<_>>()).scroll((scroll as u16, 0)), inner);
}
