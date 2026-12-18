//! PROTOTYPE — the Usage page's "Cost & tokens" tab (soodoh/stead#52), after T3 v0.1.16's
//! usage dashboard (`apps/web/src/components/usage/UsagePage.tsx`): a total, a provider list, a
//! timeline (hourly for 24h, daily otherwise; one overlapping line per harness), totals tiles,
//! "Cost by type" as one 100% share bar, and a Model / Day breakdown. Fake, deterministic data.

use crate::App;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Style, Stylize};
use ratatui::symbols::Marker;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Axis, Block, Borders, Chart, Dataset, GraphType, Paragraph};
use ratatui::Frame;

const DIM: Color = Color::DarkGray;
const RULE: Color = Color::Rgb(45, 45, 55);

pub const PERIODS: [(&str, usize); 4] = [("Past 24h", 1), ("7 days", 7), ("30 days", 30), ("90 days", 90)];
pub const PROVIDER_FILTERS: [&str; 4] = ["All harnesses", "claude", "pi", "agy"];
pub const ENV_FILTERS: [&str; 3] = ["All environments", "devbox", "docker-host"];

/// (harness, colour, cost per day at baseline, tokens per day at baseline (M))
const HARNESSES: [(&str, Color, f64, f64); 3] = [("claude", Color::Rgb(217, 119, 87), 38.0, 61.0), ("pi", Color::Rgb(120, 180, 255), 9.0, 22.0), ("agy", Color::Rgb(150, 220, 120), 6.5, 30.0)];

/// (model, harness index, share of that harness's cost, share of its tokens)
const MODELS: [(&str, usize, f64, f64); 7] = [
    ("Opus 5.5", 0, 0.71, 0.52),
    ("Sonnet 5.5", 0, 0.24, 0.38),
    ("Haiku 5.5 · titles", 0, 0.05, 0.10),
    ("Sonnet 5.5 (Copilot)", 1, 0.55, 0.60),
    ("GPT-5.5 (ChatGPT)", 1, 0.45, 0.40),
    ("Gemini 3 Pro", 2, 0.83, 0.70),
    ("Gemini 3 Flash", 2, 0.17, 0.30),
];

/// Share of cost by type: input, cache read, cache write, output (T3 adds "Other" for any rest).
const COST_TYPES: [(&str, Color, f64); 4] = [("Input", Color::LightBlue, 0.14), ("Cache read", Color::Cyan, 0.21), ("Cache write", Color::LightMagenta, 0.27), ("Output", Color::Yellow, 0.38)];
/// Share of tokens by type: cached input dominates agent work.
const TOKEN_TYPES: [(&str, Color, f64); 4] = [("Input", Color::LightBlue, 0.04), ("Cache read", Color::Cyan, 0.86), ("Cache write", Color::LightMagenta, 0.07), ("Output", Color::Yellow, 0.03)];

pub struct CState {
    pub period: usize,
    pub tokens: bool,
    pub provider: usize,
    pub env: usize,
    pub by_day: bool,
}

impl CState {
    pub fn new() -> Self {
        CState { period: 1, tokens: false, provider: 0, env: 0, by_day: false }
    }
}

/// One bucket's value for a harness: hourly buckets for 24h, daily otherwise.
fn value(h: usize, i: usize, hourly: bool, tokens: bool, env: usize) -> f64 {
    let (_, _, cost, tok) = HARNESSES[h];
    let base = if tokens { tok } else { cost };
    let x = i as f64;
    let wave = if hourly {
        // quiet at night, busy in the afternoon; the workflows run around the clock on docker-host
        let hour = (i + 1) % 24;
        let day = if (9..23).contains(&hour) { 1.0 } else { 0.25 };
        day * (1.0 + 0.4 * (x * 0.9 + h as f64).sin()) / 24.0 * 1.6
    } else {
        let weekend = if i % 7 == 5 || i % 7 == 6 { 0.45 } else { 1.0 };
        weekend * (1.0 + 0.45 * (x * 0.55 + h as f64 * 1.7).sin() + 0.2 * (x * 1.9).cos())
    };
    let env_share = match env {
        1 => [0.55, 0.7, 0.3][h],
        2 => [0.45, 0.3, 0.7][h],
        _ => 1.0,
    };
    (base * wave * env_share).max(0.0)
}

fn harness_on(c: &CState, h: usize) -> bool {
    c.provider == 0 || c.provider == h + 1
}

fn money(v: f64) -> String {
    if v >= 1000.0 { format!("${:.1}k", v / 1000.0) } else { format!("${v:.2}") }
}
fn toks(m: f64) -> String {
    if m >= 1000.0 { format!("{:.2}B", m / 1000.0) } else if m >= 1.0 { format!("{m:.1}M") } else { format!("{:.0}k", m * 1000.0) }
}

pub fn draw(f: &mut Frame, area: Rect, app: &App) {
    let c = &app.cs;
    let (plabel, days) = PERIODS[c.period];
    let hourly = days == 1;
    let n = if hourly { 24 } else { days };
    let series: Vec<Vec<f64>> = (0..3).map(|h| (0..n).map(|i| if harness_on(c, h) { value(h, i, hourly, c.tokens, c.env) } else { 0.0 }).collect()).collect();
    let costs: Vec<f64> = (0..3).map(|h| if harness_on(c, h) { (0..n).map(|i| value(h, i, hourly, false, c.env)).sum() } else { 0.0 }).collect();
    let tokens: Vec<f64> = (0..3).map(|h| if harness_on(c, h) { (0..n).map(|i| value(h, i, hourly, true, c.env)).sum() } else { 0.0 }).collect();
    let total_cost: f64 = costs.iter().sum();
    let total_tok: f64 = tokens.iter().sum();
    let sessions = [(days * 31).max(14), (days * 9).max(4), (days * 6).max(3)];

    let narrow = area.width < 100;
    let [filters, _, top, _, tiles, _, bytype, _, table] = Layout::vertical([Constraint::Length(1), Constraint::Length(1), Constraint::Length(if narrow { 20 } else { 12 }), Constraint::Length(1), Constraint::Length(2), Constraint::Length(1), Constraint::Length(3), Constraint::Length(1), Constraint::Fill(1)]).areas(area);

    // filters, T3's header: environment · provider · period · metric
    let chip = |s: String, on: bool| if on { s.fg(Color::Black).bg(Color::Cyan) } else { s.fg(Color::Gray).bg(Color::Rgb(40, 40, 48)) };
    let mut fl = vec![chip(format!(" e {} ", ENV_FILTERS[c.env]), c.env != 0), " ".into(), chip(format!(" f {} ", PROVIDER_FILTERS[c.provider]), c.provider != 0), "   ".into()];
    for (i, (l, _)) in PERIODS.iter().enumerate() {
        fl.push(chip(format!(" {l} "), i == c.period));
        fl.push(" ".into());
    }
    fl.push("  ".into());
    fl.push(chip(" Cost ".into(), !c.tokens));
    fl.push(chip(" Tokens ".into(), c.tokens));
    f.render_widget(Line::from(fl), filters);

    // left: the big total and the harness list; right: the timeline
    let (left, right) = if narrow {
        let [a, b] = Layout::vertical([Constraint::Length(8), Constraint::Fill(1)]).areas(top);
        (a, b)
    } else {
        let [a, b] = Layout::horizontal([Constraint::Length(40), Constraint::Fill(1)]).areas(top);
        (a, b)
    };
    let mut l = vec![if c.tokens { Line::from(vec![toks(total_tok).bold().fg(Color::White), " processed tokens".fg(DIM)]) } else { Line::from(vec![money(total_cost).bold().fg(Color::White), " · API estimate".fg(DIM)]) }];
    l.push(Line::from(format!("{} sessions · {plabel} · 3% unpriced", sessions.iter().enumerate().filter(|(h, _)| harness_on(c, *h)).map(|(_, s)| s).sum::<usize>())).fg(DIM));
    l.push(Line::from(""));
    let mut order: Vec<usize> = (0..3).filter(|h| harness_on(c, *h)).collect();
    order.sort_by(|a, b| (if c.tokens { tokens[*b] } else { costs[*b] }).partial_cmp(&(if c.tokens { tokens[*a] } else { costs[*a] })).unwrap());
    for h in order {
        let (name, col, ..) = HARNESSES[h];
        let look = &app.ui.looks[name];
        let share = if c.tokens { tokens[h] / total_tok } else { costs[h] / total_cost };
        l.push(Line::from(vec!["● ".fg(col), format!("{} ", look.icon).fg(look.color), format!("{name:<8}").fg(Color::White), format!("{:>4} sess ", sessions[h]).fg(DIM), if c.tokens { toks(tokens[h]) } else { money(costs[h]) }.fg(Color::White)]));
        l.push(Line::from(if c.tokens { format!("    {:.0}% of tokens · {}", share * 100.0, money(costs[h])) } else { format!("    {:.0}% of cost · {} tokens", share * 100.0, toks(tokens[h])) }).fg(DIM));
    }
    f.render_widget(Paragraph::new(l), left);

    let title = format!("{} {}", if hourly { "Hourly" } else { "Daily" }, if c.tokens { "processed tokens (M)" } else { "cost (USD)" });
    let ymax = series.iter().flatten().cloned().fold(0.0, f64::max).max(0.01) * 1.1;
    let data: Vec<Vec<(f64, f64)>> = series.iter().map(|s| s.iter().enumerate().map(|(i, v)| (i as f64, *v)).collect()).collect();
    let datasets: Vec<Dataset> = (0..3).filter(|h| harness_on(c, *h)).map(|h| Dataset::default().name(HARNESSES[h].0).marker(Marker::Braille).graph_type(GraphType::Line).style(Style::new().fg(HARNESSES[h].1)).data(&data[h])).collect();
    let xl = if hourly { ["13:00", "01:00", "12:00 now"] } else if days == 7 { ["Thu 10", "Sun 13", "Wed 16"] } else if days == 30 { ["Nov 17", "Dec 2", "Dec 16"] } else { ["Sep 18", "Nov 2", "Dec 16"] };
    let yfmt = |v: f64| if c.tokens { toks(v) } else { format!("${v:.0}") };
    let chart = Chart::new(datasets)
        .block(Block::new().borders(Borders::LEFT).border_style(Style::new().fg(RULE)).title(Line::from(format!(" {title}")).fg(Color::Gray).bold()))
        .x_axis(Axis::default().bounds([0.0, (n - 1) as f64]).labels(xl.iter().map(|s| Span::raw(*s).fg(DIM)).collect::<Vec<_>>()).style(Style::new().fg(RULE)))
        .y_axis(Axis::default().bounds([0.0, ymax]).labels(vec![Span::raw("0").fg(DIM), Span::raw(yfmt(ymax / 2.0)).fg(DIM), Span::raw(yfmt(ymax)).fg(DIM)]).style(Style::new().fg(RULE)))
        .legend_position(None);
    f.render_widget(chart, right);

    // totals tiles
    let cached = total_tok * 0.86;
    let tile = |k: &str, v: String| vec![Line::from(k.to_string()).fg(DIM), Line::from(v).bold().fg(Color::White)];
    let ts = [("Processed tokens", toks(total_tok)), ("Cached input", toks(cached)), ("Uncached input", toks(total_tok * 0.11)), ("Output", toks(total_tok * 0.03)), ("Cache savings", money(total_cost * 2.9))];
    let cols = Layout::horizontal(ts.iter().map(|_| Constraint::Fill(1))).split(tiles);
    for (r, (k, v)) in cols.iter().zip(ts) {
        f.render_widget(Paragraph::new(tile(k, v)), *r);
    }

    // "Cost by type" / "Tokens by type": one 100% share bar plus a legend
    let types = if c.tokens { TOKEN_TYPES } else { COST_TYPES };
    let total = if c.tokens { total_tok } else { total_cost };
    let w = bytype.width.saturating_sub(2) as usize;
    let mut bar = vec![];
    let mut used = 0;
    for (i, (_, col, share)) in types.iter().enumerate() {
        let cells = if i == types.len() - 1 { w - used } else { ((share * w as f64).round() as usize).max(1) };
        used += cells;
        bar.push(Span::raw("█".repeat(cells)).fg(*col));
    }
    let mut legend = vec![];
    for (name, col, share) in types {
        legend.push("■ ".fg(col));
        legend.push(format!("{name} ").fg(Color::Gray));
        legend.push(format!("{} ", if c.tokens { toks(total * share) } else { money(total * share) }).fg(Color::White));
        legend.push(format!("{:.0}%   ", share * 100.0).fg(DIM));
    }
    f.render_widget(Paragraph::new(vec![Line::from(if c.tokens { "TOKENS BY TYPE" } else { "COST BY TYPE" }).bold().fg(Color::Gray), Line::from(bar), Line::from(legend)]), bytype);

    // breakdown: by model (T3's default) or by day / hour
    let mut rows = vec![Line::from(vec![format!("BREAKDOWN BY {}", if c.by_day { if hourly { "HOUR" } else { "DAY" } } else { "MODEL" }).bold().fg(Color::Gray), "   b switches Model / Day".fg(DIM)])];
    if c.by_day {
        rows.push(Line::from(vec![format!("{:<12}", if hourly { "Hour" } else { "Day" }).fg(DIM), format!("{:>10}{:>10}{:>10}{:>11}{:>11}", "claude", "pi", "agy", "Total", "Tokens").fg(DIM)]));
        for i in (0..n).rev().take(table.height.saturating_sub(2) as usize) {
            let v: Vec<f64> = (0..3).map(|h| if harness_on(c, h) { value(h, i, hourly, false, c.env) } else { 0.0 }).collect();
            let t: f64 = (0..3).filter(|h| harness_on(c, *h)).map(|h| value(h, i, hourly, true, c.env)).sum();
            let label = if hourly { format!("{:02}:00", (i + 13) % 24) } else { format!("Dec {}", 16i64 - (n - 1 - i) as i64).replace("Dec -", "Nov ") };
            rows.push(Line::from(vec![format!("{label:<12}").fg(Color::Gray), format!("{:>10}{:>10}{:>10}", money(v[0]), money(v[1]), money(v[2])).fg(Color::Gray), format!("{:>11}", money(v.iter().sum())).fg(Color::White), format!("{:>11}", toks(t)).fg(DIM)]));
        }
    } else {
        rows.push(Line::from(format!("{:<3}{:<38}{:>10}{:>8}{:>10}", "#", "Model", "Cost", "Share", "Tokens")).fg(DIM));
        let mut ms: Vec<(usize, f64, f64)> = MODELS.iter().enumerate().filter(|(_, m)| harness_on(c, m.1)).map(|(i, m)| (i, costs[m.1] * m.2, tokens[m.1] * m.3)).collect();
        ms.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap());
        let top = ms.first().map(|m| m.1).unwrap_or(1.0);
        for (rank, (i, cost, tok)) in ms.into_iter().enumerate() {
            let (name, h, ..) = MODELS[i];
            let look = &app.ui.looks[HARNESSES[h].0];
            let bw = ((cost / top) * 14.0).round() as usize;
            rows.push(Line::from(vec![format!("{:<3}", rank + 1).fg(DIM), format!("{} ", look.icon).fg(look.color), format!("{name:<22}").fg(Color::White), Span::raw("▬".repeat(bw.max(1))).fg(HARNESSES[h].1), " ".repeat(14 - bw.min(14)).into(), format!("{:>10}", money(cost)).fg(Color::White), format!("{:>7.0}%", cost / total_cost * 100.0).fg(DIM), format!("{:>10}", toks(tok)).fg(DIM)]));
        }
        rows.push(Line::from(""));
        rows.push(Line::from(" API estimate: what pay-per-token pricing would charge. On Max, Ultra and Copilot plans you pay the flat fee; the Quota tab shows what's left.").fg(DIM));
    }
    f.render_widget(Paragraph::new(rows), table);
}
