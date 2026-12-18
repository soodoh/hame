//! PROTOTYPE — tab titles (soodoh/stead#52 round 9). A Terminal's foreground process, its icon
//! and cwd, and the `[tabs] format` presets from ui.toml. The icon table starts from the owner's
//! herdr `process-icons` plugin (dotfiles/common/herdr/process-icons/icons.py) and adds common
//! tools. All code points are Nerd Fonts 3.5 (checked against nerd-fonts-glyphnames.json).

use std::sync::Mutex;
use std::time::{Duration, Instant};

/// (kind, icon, executables). Order matters only for readability; names are unique.
pub const ICONS: &[(&str, &str, &[&str])] = &[
    // the owner's herdr set
    ("neovim", "\u{f36f}", &["nvim", "vim", "vi", "view", "vimdiff"]),
    ("pi", "\u{f03ff}", &["pi"]),
    ("claude", "\u{ec82}", &["claude"]),
    ("codex", "\u{ec81}", &["codex"]),
    ("antigravity", "\u{f02ad}", &["agy", "gemini"]),
    ("browser", "\u{f059f}", &["terminal-browser", "w3m", "lynx", "carbonyl"]),
    ("git", "\u{f02a2}", &["git", "lazygit", "tig", "gitui"]),
    ("ssh", "\u{f08c0}", &["ssh", "mosh", "mosh-client", "autossh", "et"]),
    ("docker", "\u{f0868}", &["docker", "docker-compose", "colima", "lima", "limactl", "podman", "lazydocker"]),
    ("azure", "\u{f0805}", &["az"]),
    ("kubernetes", "\u{f10fe}", &["kubectl", "k9s", "helm", "kubectx", "stern"]),
    ("monitor", "\u{f0a07}", &["btop", "htop", "top", "btm", "gotop", "glances", "nvtop"]),
    ("python", "\u{f0320}", &["python", "python3", "ipython", "uv", "uvx", "pip", "pip3", "poetry"]),
    ("bun", "\u{e76f}", &["bun", "bunx"]),
    ("node", "\u{f0399}", &["node", "npm", "npx", "yarn", "pnpm", "corepack", "tsx"]),
    ("shell", "\u{ea85}", &["fish", "bash", "zsh", "sh", "dash", "ksh", "tcsh", "nu", "elvish", "xonsh"]),
    // added for other people's common tools
    ("copilot", "\u{ec1e}", &["copilot"]),
    ("rust", "\u{e7a8}", &["cargo", "rustc", "rustup", "bacon", "cargo-nextest", "cargo-watch"]),
    ("go", "\u{f07d3}", &["go", "gopls", "air"]),
    ("ruby", "\u{f0d2d}", &["ruby", "irb", "bundle", "rails", "rake"]),
    ("lua", "\u{f08b1}", &["lua", "luajit"]),
    ("java", "\u{f0b37}", &["java", "gradle", "mvn", "kotlin"]),
    ("deno", "\u{f06e6}", &["deno", "tsc"]),
    ("tests", "\u{f0668}", &["pytest", "jest", "vitest", "playwright"]),
    ("build", "\u{f08ea}", &["make", "just", "cmake", "ninja", "mise", "task"]),
    ("watch", "\u{f04e6}", &["watchexec", "entr", "watchman"]),
    ("database", "\u{f01bc}", &["psql", "pgcli", "mysql", "mycli", "sqlite3", "litecli", "redis-cli", "mongosh", "usql", "duckdb"]),
    ("files", "\u{f0770}", &["yazi", "ranger", "lf", "nnn", "broot", "mc"]),
    ("pager", "\u{f0dca}", &["less", "more", "bat", "man", "tail", "journalctl", "delta"]),
    ("editor", "\u{f0219}", &["hx", "helix", "emacs", "nano", "micro", "kak"]),
    ("terraform", "\u{f1062}", &["terraform", "tofu", "terragrunt"]),
    ("cloud", "\u{f015f}", &["aws", "gcloud", "doctl", "flyctl", "fly"]),
    ("github", "\u{f02a4}", &["gh"]),
    ("nix", "\u{f1105}", &["nix", "nix-shell", "nix-build", "home-manager", "darwin-rebuild", "nixos-rebuild"]),
];
pub const OTHER: &str = "\u{f070e}"; // nf-md-run

/// Candidates for the Conversation tab: (name, glyph).
pub const CONV_ICONS: &[(&str, &str)] = &[
    ("nf-md-message_text_outline", "\u{f036a}"),
    ("nf-md-chat", "\u{f0b79}"),
    ("nf-md-chat_outline", "\u{f0ede}"),
    ("nf-cod-comment_discussion", "\u{eac7}"),
    ("nf-fa-comments", "\u{f086}"),
    ("nf-oct-comment_discussion", "\u{f442}"),
];

/// `[tabs] format` presets: (name, format). Tokens: {index} {icon} {process} {cwd}.
pub const FORMATS: &[(&str, &str)] = &[("default", "{index} {process}"), ("compact", "{icon}"), ("icon + name", "{index} {icon} {process}"), ("full", "{index} {icon} {process} · {cwd}")];

pub fn icon_for(name: &str) -> &'static str {
    let n = name.trim_start_matches('-').to_lowercase();
    let n = if n.starts_with("python") { "python".to_string() } else { n };
    ICONS.iter().find(|(_, _, exes)| exes.contains(&n.as_str())).map(|(_, i, _)| *i).unwrap_or(OTHER)
}

/// Foreground process (argv0 basename, as herdr prefers) and its cwd, cached for a second.
#[derive(Default)]
pub struct Fg {
    cache: Mutex<Option<(Instant, String, String)>>,
}

impl Fg {
    pub fn get(&self, pgid: Option<i32>, fallback_cwd: &str) -> (String, String) {
        let mut c = self.cache.lock().unwrap();
        if let Some((at, p, d)) = c.as_ref() {
            if at.elapsed() < Duration::from_millis(1000) {
                return (p.clone(), d.clone());
            }
        }
        let (p, d) = match pgid {
            Some(pid) => (proc_name(pid), proc_cwd(pid).unwrap_or_else(|| fallback_cwd.to_string())),
            None => (String::new(), fallback_cwd.to_string()),
        };
        *c = Some((Instant::now(), p.clone(), d.clone()));
        (p, d)
    }
}

fn base(s: &str) -> String {
    s.rsplit('/').next().unwrap_or(s).trim_start_matches('-').to_string()
}

fn proc_name(pid: i32) -> String {
    // Linux: argv0 first (pi runs under node), then the image name
    if let Ok(cmd) = std::fs::read(format!("/proc/{pid}/cmdline")) {
        let argv: Vec<&[u8]> = cmd.split(|b| *b == 0).collect();
        let a0 = argv.first().map(|a| base(&String::from_utf8_lossy(a))).unwrap_or_default();
        // interpreters: show the script they run when it's a known tool (e.g. `node …/pi`)
        if matches!(a0.as_str(), "node" | "bun" | "python" | "python3") {
            if let Some(script) = argv.get(1).map(|a| base(&String::from_utf8_lossy(a))) {
                if icon_for(&script) != OTHER {
                    return script;
                }
            }
        }
        if !a0.is_empty() {
            return a0;
        }
    }
    // macOS and others
    std::process::Command::new("ps").args(["-o", "comm=", "-p", &pid.to_string()]).output().ok().map(|o| base(String::from_utf8_lossy(&o.stdout).trim())).unwrap_or_default()
}

fn proc_cwd(pid: i32) -> Option<String> {
    let p = std::fs::read_link(format!("/proc/{pid}/cwd")).ok()?;
    let s = p.display().to_string();
    let home = std::env::var("HOME").unwrap_or_default();
    Some(if !home.is_empty() && s.starts_with(&home) { s.replacen(&home, "~", 1) } else { s })
}

/// Last path component(s), short enough for a tab.
pub fn short_cwd(d: &str) -> String {
    let parts: Vec<&str> = d.split('/').filter(|p| !p.is_empty()).collect();
    match parts.len() {
        0 => d.to_string(),
        1 => parts[0].to_string(),
        n => format!("{}/{}", parts[n - 2], parts[n - 1]),
    }
}
