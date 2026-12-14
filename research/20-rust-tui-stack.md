# 20 — Rust TUI stack for `hame` (facts, not decisions)

Gathered 2026-12-14 for [soodoh/hame#20](https://github.com/soodoh/hame/issues/20). It covers the framework choice (ratatui versus the alternatives) and each component: streaming Markdown, syntax highlighting, the composer, diffs, fuzzy pickers, images, the keyboard and mouse, and headless snapshot tests. It also covers the terminal emulator that produces the **Terminal** snapshot a **View** receives on attach. The decision belongs to the grilling ticket that depends on this one, so this file only records facts and trade-offs.

Earlier research this builds on: [07 Multiplexers and persistent terminals](https://github.com/soodoh/hame/blob/research/multiplexers-and-terminals/research/07-multiplexer-and-terminals.md) (#18), especially its §4.1 crate table.

## Sources

| Source                                                                                           | Revision / version                                                                                                  | Local path                                                                         |
| ------------------------------------------------------------------------------------------------ | ------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------- |
| OpenAI Codex (`codex-rs`)                                                                        | `main` at `9548fd7` (2026-12-14); latest release `rust-v0.177.4` (2026-12-12)                                       | `/tmp/tui-src/codex`                                                               |
| opencode (incl. `packages/cli-rs`, `packages/process-daemon`)                                    | `dev` at `ffec1497` (2026-12-15 UTC); latest release `v2.5.1` (2026-12-09). The repo moved to `anomalyco/opencode`. | `/tmp/tui-src/opencode`                                                            |
| OpenTUI (incl. `packages/rust`)                                                                  | `main` at `5cbcc05` (2026-12-08); latest release `v0.9.17` (2026-12-07)                                             | `/tmp/tui-src/opentui`                                                             |
| ratatui                                                                                          | `main` at `2fef8c3` (2026-12-14); latest release `ratatui-v0.30.2` (2026-06-19)                                     | `/tmp/tui-src/ratatui`                                                             |
| herdr, tmux, zellij docs                                                                         | as in research 07                                                                                                   | `/tmp/mux-src/…`                                                                   |
| Crate sources `libghostty-vt` 0.2.2, `libghostty-vt-sys` 0.2.2, `vt100` 0.18.1, `tui-term` 0.3.4 | from static.crates.io                                                                                               | `/tmp/tui-src/crates-dl/`                                                          |
| Experiment: libghostty-vt vs vt100 snapshots                                                     | built with Rust 1.100.1 and Zig 0.15.2 (checksum-verified from ziglang.org)                                         | `/tmp/hame-exp/vtsnap` (code in the [appendix](#appendix-the-snapshot-experiment)) |
| crates.io API                                                                                    | queried 2026-12-14                                                                                                  | `/tmp/tui-src/cratesio/*.json`                                                     |

Paths below that start with `codex-rs/`, `packages/` or `opentui/` are relative to those clones. Codex is Apache-2.0 (`codex/LICENSE`, `codex-rs/Cargo.toml:189`). opencode and OpenTUI are MIT.

---

## 1. Key facts for the grilling ticket

1. **Two serious Rust agent TUIs exist, and they took opposite framework routes.**
   - **Codex** is ratatui 0.30.2 plus a patched crossterm, with most widgets written in-house: its own textarea, Markdown streamer, diff renderer, and image encoders. That comes to about 637k lines of Rust, tests included, in `codex-rs/tui/src`.
   - **opencode-native** (`packages/cli-rs`, not shipped yet) is built on **OpenTUI's Rust crate**, a retained-mode framework over a Zig native library. The library supplies Textarea with atomic extmarks, Markdown, Code, Diff, TerminalView (Ghostty VT) and ImageView, plus a headless `TestApp`.
2. **ratatui is the ecosystem default.** It has about 31.7M recent crates.io downloads and is used by Codex and herdr. It is immediate-mode and gives you layout, a buffer and basic widgets. You add or write the rest yourself: the composer with mentions, streaming Markdown, diffs, and pickers. Version 0.31 is in progress on `main`; it removes the `scrolling-regions` feature that Codex uses. A `termina` backend already ships in the current release (`ratatui-termina` 0.1.0, published 2026-06-19 with ratatui 0.30.2, behind ratatui's `termina` feature), so it is not new in 0.31.
3. **OpenTUI Rust gives the most out of the box, but it is young and native.** Under the `opentui` name, crates.io has had real releases only since 2026-11-20: ten of them (0.9.6 to 0.9.17) in under three weeks, after a 0.0.0 name placeholder from 2025-08-26 and 0.9.4/0.9.5 published as `anomalyco-opentui` on 2026-11-19. You must ship a prebuilt native archive (`OPENTUI_LIB_DIR`) per platform or build it with Zig. Its handles are `!Send`, so all UI work stays on one thread. The default native library also bundles FFmpeg (LGPL-2.1-or-later) for `VideoView`, even if the app never uses video, so a static link has to ship FFmpeg's notices; building without it needs a checkout and `zig build -Dvideo=false` (`packages/web/src/content/docs/bindings/rust/install.mdx:127-151`).
4. **Streaming Markdown.** The proven pattern (Codex) is: accumulate the source, commit at newlines, re-render the whole accumulated source, then split it into a stable region (sent to scrollback) and a mutable tail. Tables and Mermaid blocks are held back until they are complete. `pulldown-cmark` is the parser everyone uses. `mdstream` 0.4.0 packages this pattern as a library, but it is tiny (10 stars).
5. **Highlighting.**
   - **syntect + two-face** (Codex, forgecode) covers about 250 languages with Sublime grammars. Its line-by-line state makes append-only highlighting of a streaming code fence cheap.
   - **tree-sitter** (OpenTUI, opencode) gives more accurate parses and incremental reparsing. But every grammar is a C crate you pin and link, and you also need highlight queries.
6. **Composer.** No published ratatui textarea has atomic inline elements (mention chips). Codex wrote a 5,031-line textarea with "elements". OpenTUI has `atomic` extmarks built in. For a plain editor, `ratatui-textarea` 0.9.5 (the ratatui org's fork of `tui-textarea`) and `tui-textarea-2` 0.14.1 are both maintained.
7. **Fuzzy matching.**
   - **nucleo** (MPL-2.0) is what Codex and forgecode use. Its last crates.io release was 2024-04, and Codex pins a git revision.
   - **frizbee** 0.13.0 (MIT, SIMD Smith-Waterman) is the main alternative.
   - `nucleo-picker` 0.14.0 is a ready-made picker.
8. **Images.** `ratatui-image` 12.0.0 (2026-12-04; 13.0.0-rc.1 is out) detects Kitty, Sixel and iTerm2 support and falls back to half-blocks. Codex writes its own Kitty and Sixel encoders. Inside multiplexers:
   - **herdr** and **zellij** support Kitty graphics, and zellij also supports Sixel.
   - **tmux** gets Kitty graphics only in the unreleased 3.9 (`CHANGES FROM 3.8a TO 3.9`). Released tmux needs `allow-passthrough`.
9. **Kitty keyboard protocol.** crossterm 0.29 supports it (`PushKeyboardEnhancementFlags`, `supports_keyboard_enhancement`). Codex pushes `DISAMBIGUATE_ESCAPE_CODES | REPORT_ALTERNATE_KEYS` and adds `REPORT_EVENT_TYPES` except in Ghostty and iTerm2 (they "can leak shortcut release events") and in tmux unless its `extended-keys-format` is `csi-u` (`keyboard_modes.rs:258-276`). Among the multiplexers:
   - **zellij** supports the protocol (`support_kitty_keyboard_protocol`, on by default when the terminal does).
   - **herdr** tracks Kitty keyboard state per pane.
   - **tmux** offers only `extended-keys` in `csi-u` or `xterm` format, not the Kitty protocol.
10. **Headless snapshot tests.**
    - ratatui's `TestBackend` implements `Display`. Its official recipe is `insta` snapshots.
    - Codex has 1,647 `.snap` files. It also has a `VT100Backend` that parses real crossterm output with `vt100`, so inline-scrollback escape sequences get tested too.
    - OpenTUI has `testing::TestApp`. opencode adds cell-by-cell fixtures and a WebSocket "drive" endpoint for a headless TUI.
11. **Terminal snapshot on attach: libghostty-vt versus vt100.** This session ran an experiment ([§10](#10-terminal-emulation-for-the-attach-snapshot-libghostty-vt-vs-vt100)). At the pinned versions:

    |                      | libghostty-vt 0.2.2 `Formatter` (VT)                                                                                           | vt100 0.18.1 `state_formatted`                                                |
    | -------------------- | ------------------------------------------------------------------------------------------------------------------------------ | ----------------------------------------------------------------------------- |
    | Scrollback           | Includes it (primary screen)                                                                                                   | Visible screen only                                                           |
    | Alternate screen     | Restores `?1049h`. Only the active screen is formatted, so primary scrollback is dropped while the alternate screen is active. | Does not emit `?1049h` (though `Screen::alternate_screen()` exposes the flag) |
    | Palette              | Emits all 256 OSC 4 colours as Ghostty's defaults, which would override the multiplexer pane's palette                         | None                                                                          |
    | Kitty keyboard flags | Emitted                                                                                                                        | None                                                                          |
    | Reflow on resize     | Yes                                                                                                                            | No: narrowing truncates rows                                                  |
    | Hyperlinks (OSC 8)   | Not emitted at the 0.2.2 pin; upstream `vt-1.0.0`+ emits them in VT output (source-read only, see Verification)                | Not emitted                                                                   |

    libghostty-vt costs a Zig toolchain at build time (or a preinstalled library), a 15.6 MB static archive, a non-thread-safe (`!Send`) API, and an "API not yet stable" warning. The published crate also lags upstream: 0.2.2 pins a Ghostty commit from 2026-07-11, while Ghostty tagged `vt-1.0.0` on 2026-11-06 and `vt-1.1.0` on 2026-12-10. Prior art: herdr, zmx and opencode-pty use libghostty-vt; shpool uses a vt100 fork.

---

## 2. Framework layer

### 2.1 Candidates (crates.io, 2026-12-14)

| Crate                    | Latest stable | Updated           | License           | Recent downloads                                                             | Model                                                                                                             | Notes                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  |
| ------------------------ | ------------- | ----------------- | ----------------- | ---------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `ratatui`                | 0.30.2        | 2026-06-19        | MIT               | 31.7M                                                                        | Immediate-mode: you redraw a `Buffer` each frame; diffed output                                                   | Split into `ratatui-core` 0.1.2, `ratatui-widgets` 0.3.2, and backends `ratatui-crossterm`, `-termion`, `-termwiz`, `-termina` (0.1.x). `main` is on 0.31.0 breaking changes (`BREAKING-CHANGES.md` "v0.31.0"): `scrolling-regions` is removed and `insert_before` requires `ScrollByRegion`. Calendar moves to `ratatui-calendar`, and `Backend` gains cursor save/restore. Default features: `all-widgets, crossterm, layout-cache, macros, underline-color` (`ratatui/Cargo.toml`). |
| `opentui`                | 0.9.17        | 2026-12-07        | MIT               | 68k (name reserved 2025-08 as 0.0.0; first real release 0.9.6 on 2026-11-20) | Retained scene graph in a native Zig library, Yoga layout (`opentui/packages/rust/crates/opentui/src/lib.rs:1-5`) | Widgets: View, Text, Input, Textarea, Select, TabSelect, Slider, ScrollBox, Table, TextTable, Code, LineNumbers, Diff, Markdown, TerminalView, ImageView, VideoView, FrameBuffer, Custom (`lib.rs:9-16`). Also `testing`, `pty`, `split` (a footer prompt that writes to scrollback), and `opentui-ssh`. Features: `static` (default), `tokio`, `log`, `tree-sitter` (`crates/opentui/Cargo.toml`).                                                                                    |
| `iocraft`                | 0.9.7         | 2026-12-08        | MIT OR Apache-2.0 | 83k                                                                          | Declarative, React-like                                                                                           | No agent-TUI prior art found                                                                                                                                                                                                                                                                                                                                                                                                                                                           |
| `tuirealm`               | 4.1.0         | 2026-05-02        | MIT               | 48k                                                                          | Component/message framework on ratatui                                                                            |                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        |
| `rat-salsa` / `rat-text` | 4.0.6 / 3.2.0 | 2026-12 / 2026-11 | MIT/Apache-2.0    | 3k / 105k                                                                    | Event-loop and widget set on ratatui; `rat-text` has text-input widgets                                           |                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        |
| `cursive`                | 0.21.1        | 2024-08-03        | MIT               | 350k                                                                         | Retained views                                                                                                    | No release since 2024-08                                                                                                                                                                                                                                                                                                                                                                                                                                                               |
| `r3bl_tui`               | 0.7.8         | 2026-01-23        | Apache-2.0        | 49k                                                                          | Own framework                                                                                                     |                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        |

Backends and terminal libraries:

| Crate       | Latest | Updated    | Notes                                                                                                                                                                                                                                                                                                                                                                                                                                                                                     |
| ----------- | ------ | ---------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `crossterm` | 0.29.0 | 2025-04-05 | No release in 20 months, though `master` is active: the last commits were on 2026-12-11. Codex patches it with `openai-oss-forks/crossterm@dba8a0c` (`codex-rs/Cargo.toml:709`), 21 commits ahead of upstream `master` and 45 behind it (diverged, GitHub compare API, 2026-12-14). The fork adds terminal colour queries and cell-size reports, decodes xterm modifyOtherKeys, keeps Kitty base-layout keys, and handles fragmented mouse reports and ConPTY fixes (GitHub compare API). |
| `termina`   | 0.4.0  | 2026-08-31 | helix-editor's VT library, "a cross between Crossterm and TermWiz" with "a lower level API which exposes escape codes", aimed at extensions such as the Kitty keyboard protocol (termina README). ratatui ships a `ratatui-termina` backend.                                                                                                                                                                                                                                              |
| `termwiz`   | 0.23.3 | 2025-03-20 | wezterm's toolkit                                                                                                                                                                                                                                                                                                                                                                                                                                                                         |
| `termion`   | 4.0.6  | 2025-11-21 | Unix only                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 |

### 2.2 Trade-offs of the two realistic routes

|                                       | ratatui (+ crossterm)                                                                       | OpenTUI Rust                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                              |
| ------------------------------------- | ------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Maturity                              | 0.30 has been stable since 2025-12; it is the de facto standard; Codex and herdr ship on it | First real crates.io release 2026-11-20; ten real releases in under three weeks (crates.io versions list; 0.9.4/0.9.5 were `anomalyco-opentui`); opencode pins `=0.9.15` exactly (`packages/cli-rs/Cargo.toml:47`)                                                                                                                                                                                                                                                                                                        |
| Build and distribution                | Pure Rust, plus C only for whatever you add (onig, tree-sitter grammars)                    | A prebuilt native archive must match the crate version exactly, set through `OPENTUI_LIB_DIR` or built from a checkout with Zig and Bun (`packages/web/src/content/docs/bindings/rust/install.mdx`). Releases ship archives for darwin arm64/x64, linux x64/arm64 (glibc and musl), and windows x64/arm64 (release assets). MSRV is 1.88, or 1.90 with `tree-sitter`. The default native library bundles FFmpeg (LGPL-2.1-or-later) and ships with notices for Yoga, Zig, LLVM libc++ and FFmpeg (`install.mdx:127-144`). |
| Threading                             | `Terminal`/`Buffer` are ordinary Rust types                                                 | "The UI thread owns every widget, because OpenTUI's handles are not `Send`" (`packages/cli-rs/docs/architecture.md:161`)                                                                                                                                                                                                                                                                                                                                                                                                  |
| Components you get                    | Layout, buffer, basic widgets, inline viewport                                              | Textarea with extmarks (`atomic` = "as for a mention or a file reference in a prompt", `crates/opentui/src/widget/extmarks.rs:15-19`), Markdown, Code, Diff, TerminalView ("ported from OpenTUI Core's `EmbeddedTerminalRenderable`", `widget/terminal.rs:1`), ImageView, keymap with layers and a leader key, theming                                                                                                                                                                                                    |
| Terminal emulation inside the TUI     | Add `tui-term` with `vt100`, or your own `Screen` impl                                      | Built in: the native library builds libghostty-vt (`packages/native/build.zig:29`, `GHOSTTY_VT_VERSION = "0.1.0-dev+b988efcf"`)                                                                                                                                                                                                                                                                                                                                                                                           |
| Testing                               | `TestBackend` + `insta` (official recipe)                                                   | `testing::TestApp`: "no terminal, a manual clock, and frame snapshots" (`crates/opentui/src/testing.rs:1`)                                                                                                                                                                                                                                                                                                                                                                                                                |
| Same stack as a future web/Tauri view | No                                                                                          | OpenTUI also has TypeScript/React/Solid front ends, but hame's Tauri plan is React + shadcn, so the overlap is small                                                                                                                                                                                                                                                                                                                                                                                                      |

---

## 3. Prior art: Rust agent TUIs

### 3.1 OpenAI Codex `codex-rs/tui`

Component choices (`codex-rs/tui/Cargo.toml`; versions from `codex-rs/Cargo.toml`):

| Concern               | Choice                                                                                                                                                                                                                                                                                              | Where                                                                     |
| --------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------- |
| Framework             | ratatui 0.30.2, features `crossterm, layout-cache, underline-color`, plus `scrolling-regions, unstable-backend-writer, unstable-rendered-line-info, unstable-widget-ref` in the TUI crate                                                                                                           | `codex-rs/Cargo.toml:482-486`; `tui/Cargo.toml:105-110`                   |
| Terminal              | crossterm 0.29 (patched fork), features `base-layout-key, bracketed-paste, event-stream`                                                                                                                                                                                                            | `tui/Cargo.toml:91`; `Cargo.toml:709`                                     |
| Own `Terminal`        | `custom_terminal.rs`, "derived from `ratatui::Terminal`" (MIT notice kept)                                                                                                                                                                                                                          | `tui/src/custom_terminal.rs:1-22`                                         |
| Screen mode           | `AltScreenMode::{Auto, Always, Never}`. `auto` (the default) uses the alternate screen "unless the SSH terminal needs native scrollback for text selection and copying". `never` runs inline and keeps the scrollback.                                                                              | `codex-rs/protocol/src/config_types.rs:660-682`                           |
| Finished history      | Written into the terminal's own scrollback: "inserting a history cell is an escape-sequence operation rather than a normal ratatui render"                                                                                                                                                          | `tui/src/insert_history.rs:1-5`                                           |
| Markdown              | `pulldown-cmark` 0.10 → styled ratatui `Line`s, with table layout, task lists, Mermaid previews and local file links                                                                                                                                                                                | `tui/src/markdown_render.rs:1-10`                                         |
| Streaming             | Newline-gated collector (`markdown_stream.rs:1-9`); "two-region" controllers with a stable region committed to scrollback and a mutable tail; table holdback; on resize, re-render at the new width (`streaming/controller.rs:1-40`); adaptive commit-tick chunking (`streaming/commit_tick.rs`)    |                                                                           |
| Highlighting          | `syntect` 5 (`regex-onig`) + `two-face` 0.5, "~250-language" bundles and themes, custom `.tmTheme`; inputs over 512 KB, 10,000 lines or 4 KiB per line fall back to plain text                                                                                                                      | `tui/Cargo.toml:139-140`; `tui/src/render/highlight.rs:1-27`              |
| Streaming code fences | "Append-only syntax highlighting for complete lines in an open code fence", keeping syntect's parser state                                                                                                                                                                                          | `tui/src/render/highlight_streaming.rs:1-8`                               |
| Diffs                 | `diffy` 0.4.2 parses unified diffs; rendered with line numbers, gutter signs and syntax highlighting; truecolor/256/16-colour palettes                                                                                                                                                              | `tui/src/diff_render.rs:1-20, 570`                                        |
| Composer              | Own `textarea.rs` (5,031 lines) with "placeholder elements" and "atomic ranges", a kill buffer, wrapping, mouse selection and Vim registers; `chat_composer.rs` (12,796 lines); `paste_burst.rs` for terminals without bracketed paste                                                              | `tui/src/bottom_pane/textarea.rs:1-27`; `bottom_pane/paste_burst.rs:1-15` |
| Mentions / slash      | `@` file search drives a `codex-file-search` session per keystroke (`file_search.rs:1-7`); a unified mention popup (`bottom_pane/mentions_v2/mod.rs`); `slash_command.rs`, `bottom_pane/command_popup.rs`, `chat_composer/slash_argument.rs`                                                        |                                                                           |
| Fuzzy                 | `nucleo` pinned to git `4253de9` (`Cargo.toml:464`), wrapped by `codex-utils-fuzzy-match` and `codex-file-search` (with `ignore`)                                                                                                                                                                   |                                                                           |
| Images                | Own detection: `ImageProtocol::{Kitty, KittyLocalFile, Sixel}` (`terminal_capabilities/images.rs:24-28`); own Sixel encoder (`pets/sixel.rs`); `image` 0.25 for decoding                                                                                                                            |                                                                           |
| Keyboard              | Pushes `DISAMBIGUATE_ESCAPE_CODES \| REPORT_ALTERNATE_KEYS`, plus `REPORT_EVENT_TYPES` except in Ghostty, iTerm2, or tmux without `csi-u`                                                                                                                                                           | `tui/src/terminal_capabilities/keyboard_modes.rs:258-276`                 |
| Mouse                 | `MouseCapture::{Inherit, Enabled, Disabled}`. `Inherit` captures "only when the TUI owns the screen". `Disabled` lets "the terminal handle gestures, including selection and opening links".                                                                                                        | `tui/src/tui.rs:703-722`                                                  |
| Multiplexers          | `terminal_capabilities/tmux.rs`, `tmux_clipboard.rs`; fullscreen Kitty virtual placements are off "in scrollback mode or a pane without Kitty passthrough" (`tui.rs:724`); pets (images) are disabled in zellij because images "don't stay pane-local" (`terminal_capabilities/images.rs:70`)       |                                                                           |
| Tests                 | `insta` 1.46.3 and `vt100` as dev-dependencies (`tui/Cargo.toml:205,212`); `VT100Backend` "wraps a CrosstermBackend and a vt100::Parser to mock a 'real' terminal" (`tui/src/test_backend.rs:13-21`); 1,647 `.snap` files and about 1,760 `assert_snapshot` lines (calls plus imports) under `tui/` |                                                                           |

### 3.2 opencode-native (`packages/cli-rs`) and opencode-pty (`packages/process-daemon`)

- **What it is:** "The OpenCode CLI and TUI in Rust, built on OpenTUI's Rust crates. It is a client of the TypeScript `opencode` server … does not ship yet" (`packages/cli-rs/README.md:1-5`).
- **Testing:** the TypeScript client is the source of truth, and every intended difference has a file in `parity/deviations/` (`docs/architecture.md:3-7`, `docs/testing.md`).
- **Crates:** `util`, `api-types`, `api`, `local`, `service`, `store`, `plugin-abi`, `ui`, `plugin`, `latex`, `mermaid`, `tui`, `mini` (an inline "interface in the terminal's scrollback"), `acp`, `drive`, `parity` and `cli` (`docs/architecture.md:11-28`). The `tui` crate is about 130k lines and `ui` about 18k.
- **UI kit:** themes; a keymap on `opentui::keymap` with layers, an input-mode stack and a leader key; dialogs, toasts and a command palette; Markdown, code and diff views and the prompt editor; and statically linked tree-sitter grammars with the TS client's highlight queries (`docs/architecture.md:141-152`). Its `ui/src/fuzzy.rs` is its own port of the TS ranking ("Preserve tie order as well as scores").
- **Store:** the store sends change sets, and views re-render only the widgets a change touches (`docs/architecture.md:125-139, 183-186`). This is a pattern for a hame View that follows a stead object.
- **Threading:** a single UI thread, and every queue between tasks and the UI is bounded (`docs/architecture.md:159-165`).
- **Grammars:** about 30 tree-sitter grammar crates, each pinned (`packages/cli-rs/Cargo.toml`, the `tree-sitter-*` entries).
- **opencode-pty:** a Rust persistent PTY daemon. It "uses `portable-pty` to own terminal child processes and `libghostty-vt` to maintain authoritative terminal state" (`packages/process-daemon/README.md:9-11`).
  - Each terminal runs an actor thread that owns the `libghostty-vt::Terminal` and a bounded raw replay with absolute offsets (`README.md:126-150`).
  - A snapshot holds plain text and a "VT checkpoint synthesized by libghostty formatter" (`SPEC.md:51-63`). Every resize publishes a post-resize VT checkpoint (`SPEC.md:21`).
  - There is one controller per terminal, and promotion happens on interaction (`SPEC.md:23-25`).
  - An owner handoff lets the daemon survive an upgrade of its owning server (`README.md:26-38`). That matches hame's "survive a stead upgrade" goal.
  - It uses **its own** generated bindings to a pinned official Ghostty revision (`ghostty-revision` = `ab0b9da9…`), "do not depend on a third-party Ghostty Rust crate", with `links = "ghostty-vt"` to keep a second copy out (`README.md:229-246`; `Cargo.toml`). It needs Zig 0.16.

### 3.3 Others

| Project                                   | Stack                                                                                                                                                                                                                                                                        | Relevance                                                             |
| ----------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------- |
| herdr 0.9.5 (Rust multiplexer)            | ratatui 0.30 (`unstable-rendered-line-info`), crossterm 0.29, its own `crates/ghostty-vt`, vendored `portable-pty` (`/tmp/mux-src/herdr/Cargo.toml:28-58`); Kitty graphics relay (`src/kitty_graphics.rs`); per-pane Kitty keyboard tracking (`src/pane/terminal.rs:34,211`) | The owner's multiplexer; proves ratatui + libghostty-vt in one binary |
| forgecode (`tailcallhq/forgecode`, 7.6k★) | Not a full-screen TUI: `rustyline`, `nucleo` + `nucleo-picker`, `syntect` + `two-face`, `termimad`, `similar`, `streamdown-*` 0.1.4 for streaming Markdown (crate manifests via GitHub API)                                                                                  | Line-mode agent CLI                                                   |
| goose (`aaif-goose/goose`, 57.7k★)        | CLI uses `cliclack`, `rustyline`, `bat`, `console` (`crates/goose-cli/Cargo.toml`); its TS ACP TUI is "deprecated and no longer maintained" (`ui/text/README.md`)                                                                                                            | Not a full-screen TUI                                                 |
| tenere, oatmeal                           | Small ratatui LLM chat TUIs; oatmeal last pushed 2024-06                                                                                                                                                                                                                     | Minor                                                                 |

---

## 4. Streaming Markdown rendering

| Crate                    | Latest              | License           | Notes                                                                                                                                                                                                                                                                                                                      |
| ------------------------ | ------------------- | ----------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `pulldown-cmark`         | 0.13.6 (2026-10-30) | MIT               | Pull parser with events and no AST. Codex is still on 0.10.                                                                                                                                                                                                                                                                |
| `comrak`                 | 1.4.0 (2026-12-09)  | BSD-2-Clause      | AST, GFM                                                                                                                                                                                                                                                                                                                   |
| `markdown` (markdown-rs) | 1.0.0 (2025-04-23)  | MIT               | mdast AST                                                                                                                                                                                                                                                                                                                  |
| `mdstream`               | 0.4.0 (2026-12-08)  | MIT OR Apache-2.0 | "streaming Markdown engine with stable node identity"; finalized output matches a one-shot `pulldown-cmark` parse across the CommonMark spec examples; explicit "scrollback & live tail split" via `newly_stabilized_roots` and `provisional_blocks()`; optional tail repair (README). 10 GitHub stars, single maintainer. |
| `tui-markdown`           | 0.3.15 (2026-12-10) | MIT OR Apache-2.0 | Markdown → ratatui `Text`, optional `highlight-code` feature; not streaming-aware                                                                                                                                                                                                                                          |
| `streamdown-*`           | 0.1.4 (2026-01)     | —                 | Used by forgecode for ANSI streaming                                                                                                                                                                                                                                                                                       |
| `termimad`               | 0.35.5              | MIT               | Skin-based Markdown for terminals (forgecode `forge_display`)                                                                                                                                                                                                                                                              |

**The pattern prior art converged on (Codex):**

1. Buffer deltas and commit only complete lines (`markdown_stream.rs:1-9`).
2. Re-render the whole accumulated source with `pulldown-cmark`.
3. Split the rendered lines into a stable region, written once to scrollback or the transcript, and a mutable tail.
4. Keep tables, Mermaid blocks and open fences in the tail until their block closes, because "adding a new row can change every column's width" (`streaming/controller.rs:12-25`, `streaming/table_holdback.rs`).
5. On resize, re-render at the new width (`controller.rs:27-32`).

OpenTUI's `Markdown` widget does this inside the framework. opencode adds LaTeX and Mermaid as plugins (`docs/architecture.md:250-262`).

Hame-specific fact: a Thread is a stead object and a View can attach mid-stream, so the renderer must start from the source accumulated so far. This works naturally when rendering is a pure function of `(source, width, theme)`, as in Codex.

## 5. Syntax highlighting: syntect versus tree-sitter

|              | `syntect` 5.3.0 (+ `two-face` 0.5.3+bat-0.27.0)                                                                                 | `tree-sitter` 0.27.3 (+ `tree-sitter-highlight` 0.27.3)                                                                                                                                                                                                                                  |
| ------------ | ------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Grammars     | Sublime `.sublime-syntax`; two-face bundles bat's set, "~250-language" (Codex `highlight.rs:3-5`); themes as `.tmTheme`         | One crate per language (C sources); you pin each one, and the language-crate versions must match the core ABI. opencode pins about 30 (`packages/cli-rs/Cargo.toml`). Highlight queries come from somewhere else: opencode generates them from its TS client (`script/gen/grammars.ts`). |
| Regex engine | `regex-onig` (C, Oniguruma, needs a C build; used by Codex and forgecode) or `regex-fancy` (pure Rust, slower) (crate features) | none                                                                                                                                                                                                                                                                                     |
| Streaming    | Line-oriented parse state, so you can resume after each new line (Codex `highlight_streaming.rs`)                               | Incremental reparse with edits; fast, but you re-query the highlights                                                                                                                                                                                                                    |
| Accuracy     | Regex-based, with occasional misparses                                                                                          | Real parse trees                                                                                                                                                                                                                                                                         |
| Bundles      | `two-face`                                                                                                                      | `arborium` 2.18.2 ("Tree-sitter syntax highlighting with HTML rendering and WASM support", MIT/Apache); `syntastica` 0.6.1 (MPL-2.0, last release 2025-06)                                                                                                                               |
| Used by      | Codex, forgecode, bat                                                                                                           | OpenTUI, opencode-native, Zed, helix                                                                                                                                                                                                                                                     |

## 6. Multi-line composer with mentions and slash completion

**What T3 users expect** (`/tmp/t3code-research/repo/docs/user/composer.md`):

- `/` for commands and `$` for skills (`:168-175`);
- `@` for threads, projects and models (`:191-193`);
- context chips that survive copy, paste and stash (`:188`);
- `Shift+Enter`, plus Tab and Shift+Tab indenting in lists (`:16`);
- a prompt stash, recalling sent prompts, editing earlier prompts, and queued messages (`:82-164`).

| Option                                                                    | Atomic inline elements?                                                                                                                           | Notes                                                                                                            |
| ------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------- |
| `ratatui-textarea` 0.9.5 (2026-11-28, ratatui org fork of `tui-textarea`) | No                                                                                                                                                | Undo/redo, Emacs keys, soft wrap, regex search, selection, mouse scroll, yank; works with every backend (README) |
| `tui-textarea-2` 0.14.1 (2026-12-10)                                      | No (UNVERIFIED in detail)                                                                                                                         | Another maintained fork                                                                                          |
| `tui-textarea` 0.7.0                                                      | No                                                                                                                                                | Last release 2024-10                                                                                             |
| `edtui` 0.11.11                                                           | No                                                                                                                                                | Vim-style editor widget                                                                                          |
| `tui-input` 0.15.6, `rat-text` 3.2.0                                      | No                                                                                                                                                | Single-line input and text widgets                                                                               |
| Codex's own `textarea.rs` (Apache-2.0)                                    | **Yes**: "placeholder elements … atomic ranges" plus a `mention_codec.rs` for history encoding                                                    | 5,031 lines and tightly coupled to Codex's composer; porting it means Apache-2.0 attribution                     |
| OpenTUI `Textarea` + `extmarks`                                           | **Yes**: `atomic` extmarks ("the cursor jumps over it, Backspace … removes all of it, and an edit inside it drops the mark", `extmarks.rs:15-19`) | opencode uses them for pastes and mentions (`crates/tui/src/prompt/paste.rs:84,255,278`)                         |
| `reedline` 0.53.0, `rustyline` 19.0.0                                     | n/a                                                                                                                                               | Line editors for non-full-screen CLIs (forgecode, goose); they don't fit inside a ratatui frame                  |

Other composer details prior art had to handle:

- **Pastes:** paste-burst detection on terminals without bracketed paste (Codex `paste_burst.rs`).
- **External editor:** Codex `external_editor.rs`; opencode `prompt_input/editor.rs` "realigns mentions to the edited text".
- **History search:** Codex `chat_composer/history_search.rs`.
- **Image paste:** Codex `chat_composer/image_paste.rs`; opencode `prompt_input/attach.rs`.

## 7. Diff rendering

| Crate        | Latest             | License           | Notes                                                                                         |
| ------------ | ------------------ | ----------------- | --------------------------------------------------------------------------------------------- |
| `similar`    | 3.3.0 (2026-12-12) | Apache-2.0        | Myers/Patience diff, inline (word) diffs; forgecode `forge_display`                           |
| `diffy`      | 0.5.2 (2026-08-31) | MIT OR Apache-2.0 | Parses and applies unified patches; Codex parses harness diffs with it (`diff_render.rs:570`) |
| `imara-diff` | 0.2.0 (2025-06-14) | Apache-2.0        | Fast histogram/Myers, used by gitoxide and helix                                              |

No published ratatui diff widget turned up in prior art. Codex renders its own: line numbers, gutter signs, syntax-highlighted content, and palettes that adapt to the background (`diff_render.rs:1-20`). OpenTUI has a `Diff` widget, and opencode renders "split or unified" diffs (`crates/ui/src/diff.rs:1`). T3 exposes `diffLayout` (`stacked|split`), `diffColorScheme` (`red-green|blue-orange`), `diffIgnoreWhitespace` and `diffFilesCollapsed` as client settings (research 03 `03-t3-settings-surface.md`, lines 360 and 386-388).

## 8. Fuzzy pickers

| Crate                       | Latest                                  | License           | Notes                                                                                                                     |
| --------------------------- | --------------------------------------- | ----------------- | ------------------------------------------------------------------------------------------------------------------------- |
| `nucleo` / `nucleo-matcher` | 0.5.0 (2024-04-02) / 0.3.1 (2024-02-20) | **MPL-2.0**       | Helix's matcher; repo last pushed 2026-06-24; Codex pins git `4253de9` (`codex-rs/Cargo.toml:464`); forgecode uses it too |
| `nucleo-picker`             | 0.14.0 (2026-11-23)                     | MIT OR Apache-2.0 | Ready-made fuzzy picker TUI on nucleo                                                                                     |
| `frizbee`                   | 0.13.0 (2026-08-13)                     | MIT               | "typo-resistant fuzzy matching via SIMD smith waterman, similar algorithm to FZF"                                         |
| `skim`                      | 5.9.0 (2026-10-27)                      | MIT               | fzf clone, usable as a library                                                                                            |
| `fuzzy-matcher`             | 0.3.7 (2020)                            | MIT               | Unmaintained                                                                                                              |

MPL-2.0 is a file-level copyleft. Using nucleo unmodified as a dependency is routine (helix and Codex do it), but modified nucleo files would have to stay MPL.

## 9. Images, keyboard and mouse

### 9.1 Images

- **`ratatui-image`** 12.0.0 (2026-12-04; 13.0.0-rc.1 published 2026-12-12), MIT.
  - It queries the terminal for its graphics protocol and font size in pixels.
  - It renders Sixel, Kitty or iTerm2, falling back to half-blocks.
  - It keeps the TUI from overdrawing the image area (README).
  - Its support table notes that Ghostty and Rio implement Kitty with Unicode placeholders, while WezTerm does not.
- **Other crates:** `icy_sixel` 0.7.0 (pure-Rust Sixel encoder), `viuer` 0.11.0, `kitty-image` 0.2.0 (LGPL-3.0).
- **Multiplexers:**
  - **herdr** relays Kitty graphics (`src/kitty_graphics.rs`).
  - **zellij** supports Kitty graphics, keeping placements per pane, and Sixel when the host supports it (zellij `compatibility.html`).
  - **tmux:** "tmux can receive and display images using the Kitty graphics protocol" is listed under **CHANGES FROM 3.8a TO 3.9**, and 3.8a is the latest tag. tmux has had Sixel since 3.4 (`CHANGES` "FROM 3.3a TO 3.4"; built only with the images configure flag), and passthrough needs `allow-passthrough` (default `off`) (`options-table.c:1448-1456`).
- **Codex** detects Kitty graphics by terminal name (Ghostty, Kitty, Rex, WezTerm) or by `TERM` (`terminal_capabilities/images.rs:185-192`). It disables its image "pets" in zellij and tells tmux users to "run Codex outside tmux" when no protocol is exposed (`images.rs:70-76`).

### 9.2 Kitty keyboard protocol

- **crossterm 0.29:** `PushKeyboardEnhancementFlags`, `KeyboardEnhancementFlags::REPORT_ALL_KEYS_AS_ESCAPE_CODES` and friends (`src/event.rs:305,493` at tag `0.29`), plus `supports_keyboard_enhancement()` (`src/terminal/sys/unix.rs:188`).
- **Codex flags:** see §3.1.
- **Inside multiplexers:**
  - **zellij:** `support_kitty_keyboard_protocol`, "Defaults to true if the terminal supports it" (zellij.dev options page).
  - **herdr:** tracks per-pane Kitty keyboard flags and can set "report all" on the host (`src/terminal_modes.rs:41-60`). Its docs warn that "Older versions of some terminals can emit the release of Enter, Tab, and Backspace as the same bytes as the press" when event reporting is on (`docs/…/troubleshooting.mdx:30`).
  - **tmux:** `extended-keys` (`off|on|always`) with `extended-keys-format` (`csi-u|xterm`). The 3.5 rewrite "always request[s] mode 2 from parent terminal" (`options-table.c:116-121, 492-507`; `CHANGES` "FROM 3.4 TO 3.5"). The Kitty progressive-enhancement protocol is not in tmux's option list, so inside tmux an app gets modifyOtherKeys/CSI-u keys at best.
- **Hame keybindings:** herdr's keyboard docs say `ctrl+alt` is "almost untouched everywhere" and "transmits even in terminals without a modern keyboard protocol" (`docs/…/keyboard.mdx:84`). That matters for the unspecified keybinding ticket.

### 9.3 Mouse

- crossterm has `EnableMouseCapture` (`event.rs:318`).
- Capturing the mouse takes native text selection and link clicking away from the terminal or multiplexer. That is why Codex captures only when it owns the screen (`tui.rs:703-722`) and why its `auto` alt-screen mode drops to inline over SSH (`config_types.rs:660-666`).
- In a multiplexer pane, mouse events reach the app only if the multiplexer forwards them. herdr, tmux (`mouse on`) and zellij all do when the app enables reporting; the exact behaviour per multiplexer is UNVERIFIED here.

## 10. Terminal emulation for the attach snapshot: libghostty-vt vs vt100

**Context:** stead owns every Terminal's PTY. A View attaches with a screen snapshot and then passes bytes straight through. ADR 0004: "the multiplexer's emulator and scrollback do the work". So the snapshot producer runs **in stead**, and its output is replayed by whatever emulator the pane has (herdr's libghostty, tmux's, zellij's, or the host terminal in fallback mode).

### 10.1 Crates (crates.io, 2026-12-14)

| Crate                                                | Latest               | License           | Notes                                                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| ---------------------------------------------------- | -------------------- | ----------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `libghostty-vt` (+ `-sys`)                           | 0.2.2 (2026-09-28)   | MIT OR Apache-2.0 | `rust-version = "1.90"`; `-sys` default feature `vendored` (needs Zig) pins Ghostty commit `a887df42` (2026-07-11), whose `build.zig.zon` needs Zig ≥ 0.15.2 (`libghostty-vt-sys-0.2.2/build.rs:7`). Default feature `kitty-graphics`. Docs: "the API is not yet stable"; all types are `!Send`/`!Sync` (`src/lib.rs`). Repo `Uzaaft/libghostty-rs` `main` (2026-12-11, "vt-sys: update to vt-1.1.0") is unreleased: MSRV 1.96, pkg-config by default, `vendored` needs Zig 0.17. |
| `vt100`                                              | 0.18.1 (2026-10-19)  | MIT               | Pure Rust; `contents_formatted`, `contents_diff`, `state_formatted`, `input_mode_formatted` (application keypad and cursor, bracketed paste, mouse mode and encoding, cursor style); 0.18 added `Callbacks::on_scroll` for streaming rows that scroll off (`CHANGELOG.md`)                                                                                                                                                                                                        |
| `tui-term`                                           | 0.3.4 (2026-04-07)   | MIT               | ratatui `PseudoTerminal` widget over a generic `Screen`/`Cell` trait (`src/widget.rs:23-61`). The trait isn't tied to vt100, which settles research 07's UNVERIFIED point: a libghostty-vt `Screen` impl is possible (not built here).                                                                                                                                                                                                                                            |
| `alacritty_terminal`, `avt`, `termwiz`, `ghostty-vt` | see research 07 §4.1 |                   | No VT serializer in `alacritty_terminal`                                                                                                                                                                                                                                                                                                                                                                                                                                          |

Ghostty now tags libghostty-vt releases separately: `vt-1.0.0` (2026-11-06), `vt-1.0.1`, `vt-1.0.2` and `vt-1.1.0` (2026-12-10) (GitHub tags API). The published Rust crate predates all of them.

### 10.2 Experiment (this session)

Setup: a 40×10 terminal with 10,000 lines of scrollback receives 30 lines, an OSC 8 hyperlink, `CSI > 1 u` (Kitty flags), `?2004h`, `?1000h`, `?1006h`, OSC 4 (palette), OSC 7, then either a prompt (scenario **P**, primary screen) or `?1049h` plus red text (scenario **A**, alternate screen). Each library produces its VT snapshot, and the snapshot is replayed into a fresh libghostty terminal. Source is in the [appendix](#appendix-the-snapshot-experiment); results are from `/tmp/hame-exp/vtsnap/target/release/vtsnap`.

| Property                     | libghostty-vt `Formatter` (`Format::Vt`, every `with_*` extra on)                                                                                                                                  | vt100 `Screen::state_formatted()`                                          |
| ---------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------- |
| Size                         | P: 5,862 B; A: 5,650 B                                                                                                                                                                             | P: 115 B; A: 64 B                                                          |
| Scrollback (`line 00`) in P  | **yes**: replaying gives back all 30 lines plus the prompt                                                                                                                                         | no, visible rows only                                                      |
| Alternate screen in A        | emits `?1049h` and the alt content; **primary scrollback is not included** (only the active screen is formatted, which matches the `-sys` doc "Create a formatter for a terminal's active screen") | alt content without `?1049h`, so the client draws it on its primary screen |
| Bracketed paste, mouse modes | yes                                                                                                                                                                                                | yes                                                                        |
| Kitty keyboard flags         | yes in P (`with_kitty_keyboard`); not in A (Kitty flags are per screen in the protocol; the alternate screen had none pushed)                                                                      | no                                                                         |
| Palette (OSC 4)              | **all 256 entries, including unchanged defaults from Ghostty's own palette** (for example `]4;0;rgb:1d/1f/21`)                                                                                     | no                                                                         |
| pwd (OSC 7)                  | yes in A; no in P (UNVERIFIED why)                                                                                                                                                                 | no                                                                         |
| OSC 8 hyperlinks on cells    | **no** (`with_hyperlink` covers only the "current hyperlink state")                                                                                                                                | no                                                                         |
| Reflow 20 → 10 → 20 columns  | `abcdefghijklmnopqrst` (reflowed)                                                                                                                                                                  | `abcdefghij` (truncated; `Row::resize` truncates, `src/row.rs:142-151`)    |
| Build cost                   | Zig toolchain; `libghostty-vt.a` is 15.6 MB; the first build compiles Ghostty                                                                                                                      | Pure Rust                                                                  |

What these observations mean for stead (facts, not a recommendation):

- **Palette:** with `with_palette(true)` the snapshot would overwrite the pane's colour scheme with Ghostty defaults. A producer would leave it off or emit only the colours the program actually changed.
- **Alternate screen:** while a full-screen program (an editor, `htop`, or a harness's own TUI) is running, a libghostty snapshot restores the alternate screen correctly but no history. vt100's `state_formatted` doesn't emit alternate-screen mode, but `Screen::alternate_screen()` (`src/screen.rs:683`) exposes it, so a producer can prepend `?1049h` itself; vt100 keeps no primary scrollback in that output either way.
- **Hyperlinks** are lost by both at these versions. Upstream Ghostty's formatter emits per-cell OSC 8 in VT output from `vt-1.0.0` on (`src/terminal/formatter.zig:1594` at `vt-1.0.0` and `vt-1.1.0`: "HTML emits hyperlinks as anchors and VT as OSC 8"); at the 0.2.2 pin it did so only for HTML (`formatter.zig:1247-1250` at `a887df42`). No released Rust crate carries `vt-1.x` yet, and this was read from source, not run.
- **Bounded raw replay:** opencode-pty keeps a raw replay with absolute offsets next to the libghostty state (§3.2), and T3 replays raw bytes (5,000 lines / 8 MiB, research 07 §1.1). Raw replay is the fallback that keeps hyperlinks and the exact bytes.
- **Threading:** `!Send` libghostty means one owning thread (an actor) per Terminal, as in opencode-pty (`SPEC.md` "libghostty state is created, accessed, and dropped on one actor thread").
- **Prior art in daemons:** herdr (own crate), zmx (Zig), opencode-pty (own bindings) and T3's web client (wasm) use libghostty-vt. shpool uses `shpool_vt100`.
- **Linking:** opencode-pty declares `links = "ghostty-vt"` so that Cargo rejects a second native Ghostty in one graph (`process-daemon/README.md:244-245`). OpenTUI's native library also builds libghostty-vt, so a single binary linking both OpenTUI and `libghostty-vt` could clash. That's UNVERIFIED, and it doesn't arise if only `stead` links libghostty-vt.

### 10.3 Where a View needs an emulator itself

- **In a multiplexer pane**, the pane's emulator renders the bytes, so the View doesn't need its own emulator. Pass-through is enough: write the snapshot, then stream the bytes.
- **In the no-multiplexer fallback** ("hame switches views in place"), a Terminal View can either:
  - hand the whole terminal over, as `tmux attach` does (no emulator in hame), or
  - draw the Terminal inside hame's own frame, which needs an emulator in the client: `tui-term` over vt100 or over a libghostty `Screen` impl, or OpenTUI's `TerminalView`.

## 11. Headless snapshot testing

| Approach                        | Facts                                                                                                                                                                                                                                                             |
| ------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| ratatui `TestBackend` + `insta` | `TestBackend` implements `Display` through `buffer_view` (`ratatui-core/src/backend/test.rs:264-269`); the official recipe "Testing with insta snapshots" (ratatui-website `recipes/testing/snapshots.md`); `insta` 1.49.0 (Apache-2.0) with `cargo-insta` review |
| Escape-level testing            | Codex `VT100Backend` parses the real crossterm byte stream into `vt100` (`tui/src/test_backend.rs:13-21`). It covers what `TestBackend` cannot: inline scrollback insertion, OSC 8, cursor.                                                                       |
| OpenTUI `TestApp`               | `TestApp::new(w, h)`, `type_text`, `render().row(n)`; manual clock (`crates/opentui/src/testing.rs:1-30, 246`)                                                                                                                                                    |
| Cell fixtures with styles       | opencode P-COMP/P-APP: JSON with a style table and `[style, count]` runs per row, compared cell by cell (`packages/cli-rs/docs/testing.md`)                                                                                                                       |
| Driving a headless binary       | opencode `drive`: a WebSocket server that sends keys and mouse events and captures the screen (`docs/architecture.md:270-271`); P-PTY runs the binary under a PTY                                                                                                 |
| End-to-end in a real PTY        | Run `hame` under `portable-pty`/`pty-process` and parse its output with vt100 or libghostty-vt, then assert on the screen. The stead Terminal code needs the same emulator anyway.                                                                                |
| `ratatui-testlib` 0.1.0         | Minor (1.7k recent downloads)                                                                                                                                                                                                                                     |

---

## 12. UNVERIFIED and open items

- Whether libghostty-vt `vt-1.x` behaves as its source reads once a Rust crate ships it. Source at `vt-1.1.0` shows OSC 8 cell hyperlinks are emitted in VT output, the formatter still covers only the active screen (`formatter.zig:239`), and `with_palette` still writes all 256 current palette entries (`formatter.zig:360-372`). None of this was run.
- Why OSC 7 appeared only in the alternate-screen scenario.
- Whether OpenTUI's static library and `libghostty-vt` conflict when linked into one binary.
- How `tui-textarea-2` differs from `ratatui-textarea`.
- What a `CSI > 1 u` in a replayed snapshot does inside a tmux pane (tmux has no Kitty keyboard support; it is presumably ignored).
- Each multiplexer's mouse-forwarding details.
- Codex's TUI line count (about 637k) includes tests and snapshots inline; the split was not measured.

## Appendix: the snapshot experiment

`/tmp/hame-exp/vtsnap/Cargo.toml` depends on `libghostty-vt = "=0.2.2"` and `vt100 = "=0.18.1"`. It was built with `PATH=/tmp/tui-src/zig/zig-x86_64-linux-0.15.2:$PATH cargo build --release`. The core of `src/main.rs`:

```rust
fn feed_primary() -> Vec<u8> {            // scenario P
    let mut s = Vec::new();
    for i in 0..30 { s.extend_from_slice(format!("line {i:02}\r\n").as_bytes()); }
    s.extend_from_slice(b"\x1b]8;;https://example.com\x1b\\link\x1b]8;;\x1b\\ tail\r\n");
    s.extend_from_slice(b"\x1b[>1u\x1b[?2004h\x1b]4;1;rgb:12/34/56\x1b\\$ ");
    s
}
// scenario A = same 30 lines + hyperlink, then
//   \x1b[>1u \x1b[?2004h\x1b[?1000h\x1b[?1006h \x1b]4;1;rgb:12/34/56\x1b\\
//   \x1b]7;file://host/tmp/proj\x1b\\ \x1b[?1049h\x1b[H\x1b[2J\x1b[31mALT SCREEN\x1b[0m

fn ghostty_snapshot(input: &[u8], cols: u16, rows: u16) -> Vec<u8> {
    let mut t = Terminal::new(TerminalOptions { cols, rows, max_scrollback: 10_000 }).unwrap();
    t.vt_write(input);
    let opts = FormatterOptions::new().with_format(Format::Vt)
        .with_palette(true).with_modes(true).with_scrolling_region(true).with_tabstops(true)
        .with_pwd(true).with_keyboard(true).with_cursor(true).with_style(true)
        .with_hyperlink(true).with_protection(true).with_kitty_keyboard(true).with_charsets(true);
    Formatter::new(&t, opts).unwrap().format_alloc(None).unwrap().to_vec()
}

// vt100: Parser::new(nz(10), nz(40), 10_000); p.process(input); p.screen().state_formatted()
// Reflow: write "abcdefghijklmnopqrst\r\n" at 20 cols; resize to 10, then back to 20; dump plain text.
```

## Verification

An adversarial pass on 2026-12-14 re-checked 24 claims against primary sources: the crates.io API, GitHub's API, crate sources from static.crates.io, upstream repos at the pinned revisions, and the tmux and zellij docs.

### Confirmed

- **Versions, dates and licences on crates.io:**
  - `ratatui` 0.30.2 (2026-06-19, MIT, MSRV 1.88)
  - `crossterm` 0.29.0 (2025-04-05; upstream `master` commits on 2026-12-11)
  - `opentui` 0.9.17 (2026-12-07, MIT)
  - `libghostty-vt`/`-sys` 0.2.2 (2026-09-28, MIT OR Apache-2.0, MSRV 1.90)
  - `vt100` 0.18.1 (2026-10-19, MIT)
  - `nucleo` 0.5.0 (2024-04-02, MPL-2.0) and `nucleo-matcher` 0.3.1 (2024-02-20)
  - `frizbee` 0.13.0 (MIT)
  - `ratatui-image` 12.0.0 (MIT)
  - `syntect` 5.3.0, `two-face` 0.5.3+bat-0.27.0, `tree-sitter` 0.27.3 (2026-12-14)
  - `tui-term` 0.3.4, `ratatui-textarea` 0.9.5, `tui-textarea-2` 0.14.1, `insta` 1.49.0, `similar` 3.3.0, `diffy` 0.5.2, `cursive` 0.21.1 (2024-08-03)
- **ratatui 0.31 on `main`:** `BREAKING-CHANGES.md` at `2fef8c3` lists the removal of `scrolling-regions` and the new `ScrollByRegion` requirement for `insert_before`.
- **Codex pins:**
  - ratatui `0.30.2` (`codex-rs/Cargo.toml:482-486`)
  - the crossterm fork at `dba8a0c` (`:709`)
  - nucleo at git `4253de9` (`:464`)
- **Codex internals:**
  - `textarea.rs` has 5,031 lines.
  - There are 1,647 `.snap` files.
  - `tui/src/**/*.rs` totals 637,393 lines.
  - `VT100Backend` "wraps a CrosstermBackend and a vt100::Parser" (`test_backend.rs:13-21`).
- **OpenTUI:**
  - `atomic` extmarks are documented at `extmarks.rs:15-19`.
  - Handles are `Rc`/`RefCell`-based, which makes them `!Send`, and opencode's `architecture.md:161` says so.
  - opencode pins `opentui = "=0.9.15"` (`packages/cli-rs/Cargo.toml:47`).
  - The v0.9.17 release ships `opentui-native` archives for darwin arm64/x64, linux x64/arm64 (glibc and musl) and windows x64/arm64.
  - `OPENTUI_LIB_DIR` is required (crate README).
  - `GHOSTTY_VT_VERSION = "0.1.0-dev+b988efcf"` (`packages/native/build.zig:29`).
- **libghostty-vt 0.2.2:**
  - It pins Ghostty `a887df42`, committed 2026-07-11 (`-sys` `build.rs:7`).
  - `vendored` and `kitty-graphics` are default features.
  - Its docs say "API is not yet stable" and all types are `!Send`/`!Sync` (`lib.rs:13,58-62`).
  - Ghostty tags `vt-1.0.0` (2026-11-06), `vt-1.0.1`, `vt-1.0.2` and `vt-1.1.0` (2026-12-10) exist. Uzaaft/libghostty-rs `main` has "vt-sys: update to vt-1.1.0" (2026-12-11), unreleased.
- **vt100 0.18.1:** `Row::resize` truncates (`src/row.rs:142-151`). `state_formatted`, `contents_diff` and `input_mode_formatted` exist, and `Callbacks::on_scroll` is in the CHANGELOG.
- **tui-term 0.3.4:** the `Screen` and `Cell` traits are generic (`src/widget.rs`), and `vt100` is only a default feature.
- **tmux:**
  - The latest release is 3.8a (2026-12-09).
  - Kitty graphics appear under "CHANGES FROM 3.8a TO 3.9" on `master`.
  - The keyboard options are only `extended-keys` and `extended-keys-format` (`options-table.c:492-507`), and the 3.9 changes add no Kitty keyboard protocol.
  - `allow-passthrough` is at `options-table.c:1448`.
- **zellij:**
  - `support_kitty_keyboard_protocol` "Defaults to true if the terminal supports it" (options page).
  - Kitty graphics are tracked per pane, and Sixel is advertised only when the host supports it (compatibility page).
- **crossterm 0.29:** `PushKeyboardEnhancementFlags` (`event.rs:493`), `REPORT_ALL_KEYS_AS_ESCAPE_CODES` (`:305`), `EnableMouseCapture` (`:318`) and `supports_keyboard_enhancement` (`terminal/sys/unix.rs:188`) all exist.
- **herdr:** it depends on ratatui 0.30 and crossterm 0.29 and pushes Kitty flags to the host (`src/terminal_modes.rs:41-57`).
- **ratatui `TestBackend`:** it implements `Display` through `buffer_view` (`ratatui-core/src/backend/test.rs:264-269`).

### Corrections made in this file

1. **The termina backend is not new in 0.31.** `ratatui-termina` 0.1.0 was published on 2026-06-19 alongside ratatui 0.30.2. The published `ratatui-0.30.2/Cargo.toml` already has a `termina = ["dep:ratatui-termina", "std"]` feature. The original §1 item 2 and the posted answer said 0.31 "adds a `termina` backend".
2. **OpenTUI release history.** There were ten real `opentui` releases (0.9.6 to 0.9.17) since 2026-11-20, not eleven. The eleventh crates.io version is a 0.0.0 name placeholder from 2025-08-26. 0.9.4 and 0.9.5 were published as `anomalyco-opentui` on 2026-11-19.
3. **OpenTUI bundles FFmpeg (LGPL-2.1-or-later), which was missing.** The default native library includes it even if `VideoView` is never used, so static linking has to ship its notices. Building without it needs `zig build -Dvideo=false` from a checkout (`install.mdx:127-151`). The posted answer called OpenTUI simply "(MIT)".
4. **Codex's `REPORT_EVENT_TYPES` rule.** It is not "when supported". It is omitted for Ghostty and iTerm2 and inside tmux unless `extended-keys-format` is `csi-u` (`keyboard_modes.rs:258-276`).
5. **OSC 8 in `vt-1.x` is no longer simply unverified.** At the 0.2.2 pin, Ghostty's formatter emits per-cell hyperlinks only for HTML (`formatter.zig:1247-1250` at `a887df42`). From `vt-1.0.0` it emits OSC 8 in VT output too (`formatter.zig:1594` at `vt-1.0.0` and `vt-1.1.0`). This comes from reading the source; it was not run. At `vt-1.1.0` the formatter still covers only the active screen (`:239`), and `with_palette` still writes all 256 current entries (`:360-372`).
6. **vt100 and the alternate screen.** `state_formatted` doesn't emit `?1049h`, but `Screen::alternate_screen()` exposes the flag (`src/screen.rs:683`). A producer can therefore restore the mode itself, so "can't restore at all" was too strong.
7. **Minor fixes:**
   - The `ratatui-image` 12.0.0 date is 2026-12-04, not 2026-12-12; 13.0.0-rc.1 is the one from 2026-12-12.
   - The missing licences are filled in: `mdstream` and `nucleo-picker` are both MIT OR Apache-2.0.
   - The Codex crossterm fork is 21 commits ahead of upstream `master` and also 45 behind it.
   - The `assert_snapshot` count is about 1,760 lines, which include imports, so "1,752 calls" was not exact.

### Residual doubts

- The libghostty-vt experiment results are taken as reported. `/tmp/hame-exp/vtsnap` was not re-run in this pass.
- The OSC 8 behaviour of `vt-1.x` comes from reading the source only. No Rust crate exposes `vt-1.x` yet, and the `main` of Uzaaft/libghostty-rs was not built.
- Whether OpenTUI's static library and `libghostty-vt` clash in one binary is still UNVERIFIED. They pin different Ghostty revisions (`b988efcf` versus `a887df42`).
- The `termina` crate is licensed MIT OR MPL-2.0 (crates.io), which the file did not record. Its "recent downloads" figure of 14.4M suggests it is pulled in transitively, which was not checked.
- The mouse-forwarding details of each multiplexer and herdr's Kitty graphics relay were not re-checked.
