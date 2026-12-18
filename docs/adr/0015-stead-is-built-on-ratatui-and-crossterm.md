# Stead is built on ratatui and crossterm

`stead`'s TUI uses ratatui with the crossterm backend, and we write the agent-specific widgets ourselves: the vim-modal composer, the streaming Markdown, diffs and pickers. This is the stack Codex and herdr ship on, it is pure Rust apart from what we add, and its `TestBackend` gives headless `insta` snapshot tests of every view without a terminal.

## Considered Options

- **OpenTUI's Rust crate**, which ships a textarea with extmarks, Markdown, diffs, a Ghostty-backed terminal view and a headless test app. We rejected it because its first real crates.io release was three weeks old, it needs a prebuilt native archive that matches the crate exactly, or Zig to build one, it bundles FFmpeg (LGPL) by default, and its handles are `!Send`, which ties all UI work to one thread. The widgets it would save us are the ones Stead most needs to shape itself.

## Consequences

- ratatui 0.31 removes the `scrolling-regions` feature that Codex's inline scrollback relies on, so Stead's views should not depend on it.
- crossterm's last release is from 2025-04. If we need its unreleased fixes (colour queries, modifyOtherKeys, Kitty base-layout keys), we patch it the way Codex does rather than switch backends.
