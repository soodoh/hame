//! PROTOTYPE UI config: harness appearance, the declarative statusline, and the vim mode
//! indicator. Read from `ui.toml` (`--ui <file>` or ~/.config/stead/ui.toml); F7 / F8 cycle
//! built-in presets so they can be compared without editing files.

use ratatui::style::Color;
use std::collections::HashMap;

#[derive(Clone)]
pub struct HarnessLook {
    pub icon: String,
    pub label: String,
    pub color: Color,
}

pub fn default_looks() -> HashMap<&'static str, HarnessLook> {
    let mut m = HashMap::new();
    // nf-cod-claude, Anthropic's coral
    m.insert("claude", HarnessLook { icon: "\u{EC82}".into(), label: String::new(), color: hex("#D97757") });
    // no Nerd Font glyph for pi; π in its blue
    m.insert("pi", HarnessLook { icon: "π".into(), label: String::new(), color: hex("#7AA2F7") });
    // nf-fa-google for Antigravity, Google blue
    m.insert("agy", HarnessLook { icon: "\u{F1A0}".into(), label: String::new(), color: hex("#4285F4") });
    m
}

pub fn hex(s: &str) -> Color {
    let h = s.trim_start_matches('#');
    if h.len() == 6 {
        if let (Ok(r), Ok(g), Ok(b)) = (u8::from_str_radix(&h[0..2], 16), u8::from_str_radix(&h[2..4], 16), u8::from_str_radix(&h[4..6], 16)) {
            return Color::Rgb(r, g, b);
        }
    }
    match s {
        "dim" => Color::DarkGray,
        "success" | "green" => Color::Green,
        "warning" | "yellow" => Color::Yellow,
        "error" | "red" => Color::Red,
        "magenta" => Color::Magenta,
        "cyan" => Color::Cyan,
        "blue" => Color::Blue,
        "white" => Color::White,
        "black" => Color::Black,
        _ => Color::Gray,
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Style {
    /// Rounded chips with a background, T3-like.
    Chips,
    /// Text segments split by a powerline separator glyph.
    Powerline,
    /// Plain text split by " · ".
    Plain,
}

#[derive(Clone)]
pub struct Segment {
    pub kind: String,
    /// `{icon}` `{model}` `{usage}` `{effort}` `{branch}` `{staged}` `{unstaged}` `{pct}` `{window}` `{env}` `{workspace}` `{mode}`
    pub format: Option<String>,
    pub color: Option<Color>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Where {
    /// One cell in the statusline.
    Statusline,
    /// In the composer's border title.
    ComposerBorder,
    /// A glyph inside the composer, before the text.
    ComposerPrefix,
    Hidden,
}

#[derive(Clone)]
pub struct ModeLook {
    pub text: String,
    pub color: Color,
}

#[derive(Clone)]
pub struct UiConfig {
    pub name: String,
    pub source: String,
    pub style: Style,
    pub separator: String,
    /// Lines below the composer; each a list of segments. Empty = nothing below the composer.
    pub lines: Vec<Vec<Segment>>,
    pub right: Vec<Segment>,
    pub mode_where: Where,
    pub modes: HashMap<&'static str, ModeLook>,
    pub looks: HashMap<&'static str, HarnessLook>,
}

fn seg(kind: &str) -> Segment {
    Segment { kind: kind.into(), format: None, color: None }
}

fn segf(kind: &str, f: &str, c: Option<&str>) -> Segment {
    Segment { kind: kind.into(), format: Some(f.into()), color: c.map(hex) }
}

fn modes_text() -> HashMap<&'static str, ModeLook> {
    HashMap::from([
        ("NORMAL", ModeLook { text: "NORMAL".into(), color: Color::Blue }),
        ("INSERT", ModeLook { text: "INSERT".into(), color: Color::Green }),
        ("VISUAL", ModeLook { text: "VISUAL".into(), color: hex("#9776e5") }),
    ])
}

fn modes_glyph() -> HashMap<&'static str, ModeLook> {
    // the owner's statusline: vim logo for NORMAL, pencil for INSERT
    HashMap::from([
        ("NORMAL", ModeLook { text: "\u{E62B}".into(), color: Color::Green }),
        ("INSERT", ModeLook { text: "\u{F03EB}".into(), color: Color::DarkGray }),
        ("VISUAL", ModeLook { text: "\u{F0489}".into(), color: hex("#9776e5") }),
    ])
}

/// Built-in presets, cycled with F7.
pub fn presets() -> Vec<UiConfig> {
    let looks = default_looks();
    vec![
        UiConfig {
            name: "chips (default)".into(),
            source: "built-in".into(),
            style: Style::Chips,
            separator: " ".into(),
            lines: vec![vec![seg("model"), seg("effort"), seg("mode")], vec![seg("env"), seg("workspace")]],
            right: vec![seg("usage"), seg("context")],
            mode_where: Where::ComposerBorder,
            modes: modes_text(),
            looks: looks.clone(),
        },
        UiConfig {
            name: "powerline (the owner's statusline)".into(),
            source: "built-in · same as examples/ui.statusline.toml".into(),
            style: Style::Powerline,
            separator: "\u{E0B1}".into(),
            lines: vec![vec![seg("vim"), segf("model", "{icon} {model} {usage}", Some("#d787af")), seg("effort"), segf("git", "\u{F126} {branch} {staged}{unstaged}", None), segf("context", "\u{E70F} {pct}/{window}", None), seg("mode")]],
            right: vec![],
            mode_where: Where::Statusline,
            modes: modes_glyph(),
            looks: looks.clone(),
        },
        UiConfig {
            name: "compact (icon-only mode)".into(),
            source: "built-in".into(),
            style: Style::Plain,
            separator: " · ".into(),
            lines: vec![vec![seg("model"), segf("mode", "{icon}", None)]],
            right: vec![],
            mode_where: Where::ComposerPrefix,
            modes: modes_glyph(),
            looks: looks.clone(),
        },
        UiConfig {
            name: "hidden (everything in the options popup)".into(),
            source: "built-in".into(),
            style: Style::Plain,
            separator: " ".into(),
            lines: vec![],
            right: vec![],
            mode_where: Where::Hidden,
            modes: modes_text(),
            looks,
        },
    ]
}

/// Parse a ui.toml on top of the default preset.
pub fn from_toml(path: &str, text: &str) -> Result<UiConfig, String> {
    let t: toml::Table = text.parse().map_err(|e: toml::de::Error| e.to_string())?;
    let mut c = presets().remove(0);
    c.name = "custom".into();
    c.source = path.into();
    if let Some(s) = t.get("statusline").and_then(|v| v.as_table()) {
        if let Some(st) = s.get("style").and_then(|v| v.as_str()) {
            c.style = match st {
                "powerline" => Style::Powerline,
                "plain" => Style::Plain,
                _ => Style::Chips,
            };
        }
        if let Some(sep) = s.get("separator").and_then(|v| v.as_str()) {
            c.separator = sep.into();
        }
        let segs = s.get("segments").and_then(|v| v.as_table());
        let make = |name: &str| -> Segment {
            let mut sg = seg(name);
            if let Some(d) = segs.and_then(|t| t.get(name)).and_then(|v| v.as_table()) {
                sg.format = d.get("format").and_then(|v| v.as_str()).map(String::from);
                sg.color = d.get("color").and_then(|v| v.as_str()).map(hex);
            }
            sg
        };
        if let Some(lines) = s.get("lines").and_then(|v| v.as_array()) {
            c.right.clear();
            c.lines = lines.iter().filter_map(|l| l.as_array()).map(|l| l.iter().filter_map(|x| x.as_str()).map(make).collect()).collect();
        }
        if let Some(r) = s.get("right").and_then(|v| v.as_array()) {
            c.right = r.iter().filter_map(|x| x.as_str()).map(make).collect();
        }
    }
    if let Some(m) = t.get("mode_indicator").and_then(|v| v.as_table()) {
        if let Some(w) = m.get("position").and_then(|v| v.as_str()) {
            c.mode_where = match w {
                "statusline" => Where::Statusline,
                "composer-prefix" => Where::ComposerPrefix,
                "hidden" => Where::Hidden,
                _ => Where::ComposerBorder,
            };
        }
        for (k, key) in [("normal", "NORMAL"), ("insert", "INSERT"), ("visual", "VISUAL")] {
            if let Some(d) = m.get(k).and_then(|v| v.as_table()) {
                let e = c.modes.get_mut(key).unwrap();
                if let Some(tx) = d.get("text").and_then(|v| v.as_str()) {
                    e.text = tx.into();
                }
                if let Some(col) = d.get("color").and_then(|v| v.as_str()) {
                    e.color = hex(col);
                }
            }
        }
    }
    if let Some(h) = t.get("harness").and_then(|v| v.as_table()) {
        for (name, d) in h {
            let Some(d) = d.as_table() else { continue };
            let key: &'static str = match name.as_str() {
                "claude" => "claude",
                "pi" => "pi",
                "agy" => "agy",
                _ => continue,
            };
            let e = c.looks.get_mut(key).unwrap();
            if let Some(i) = d.get("icon").and_then(|v| v.as_str()) {
                e.icon = i.into();
            }
            if let Some(l) = d.get("label").and_then(|v| v.as_str()) {
                e.label = l.into();
            }
            if let Some(col) = d.get("color").and_then(|v| v.as_str()) {
                e.color = hex(col);
            }
        }
    }
    Ok(c)
}

pub fn mode_where_cycle(w: Where) -> Where {
    match w {
        Where::ComposerBorder => Where::Statusline,
        Where::Statusline => Where::ComposerPrefix,
        Where::ComposerPrefix => Where::Hidden,
        Where::Hidden => Where::ComposerBorder,
    }
}
