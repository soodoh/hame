# PROTOTYPE: hame's views and navigation

Throwaway. Answers [hame's views and navigation](https://github.com/soodoh/hame/issues/37). Fake data only; nothing talks to a stead. Never merged to `main`.

```sh
bun run prototype:views                                   # vim keys (default)
bun run prototype:views -- --emacs
bun run prototype:views -- --ui prototype/hame-views/examples/ui.statusline.toml
bun run prototype:views -- --keys prototype/hame-views/keys.example.toml
```

Use a Nerd Font 3.5+ terminal: the harness and provider icons are `nf-cod-claude` and friends.

Prototype switches: **F3** multiplexer (none, herdr, tmux), **F5** vim/emacs, **F6** phone width, **F7** statusline preset, **F8** where the vim mode shows.

Round 1 (variants A, B, C) is at `fb418b7`; round 2 (A vs T) at `57fbe9b`.

## Focus

Keys go to one region at a time: **threads** (sidebar), **conversation**, **composer**, or a **page**. A badge at the bottom left always says which.

- While you type, every plain key is text. Only chords (Ctrl/Alt), Enter, Tab, Shift-Tab, Esc and F-keys act.
- **vim:** INSERT → `Esc` → NORMAL, where the composer edits text with `h l w b e 0 $ x dw cw dd cc D C i a I A` and `k`/`j` walk sent-message history.
  - A second `Esc` focuses the conversation: `j`/`k`, `gg`/`G`, `y`/`Y`/`n` for approvals, `o` expands tool calls. `i` returns to the composer.
  - `C-b` toggles the thread list from anywhere, even mid-sentence; `C-w h/j/k` moves between regions.
  - `C-c` stops the turn.
- **emacs:** the composer is modeless (`C-a C-e C-f C-b A-f A-b C-k`). `C-x o` cycles regions and `C-x C-b` opens the thread list.
- **Mouse:** click a thread, the composer, the conversation, a chip under the composer, a header toggle, or a popup row.
- Opening a thread lands in the composer, ready to type.

## Sidebar and projects

- The project pill at the top switches projects across Environments.
- hame starts in the project containing the directory you launch it from. Anywhere else, it opens the last-used project.
- Pinned / Working / Active / Settled each fold with Enter or a click, and the folds stick across restarts. Settled starts folded and opens as quiet one-line rows.
- This prototype keeps that state in `~/.local/state/hame-prototype/state.toml`. Delete it freely.

## Thread settings

- `C-o` (or a click on any chip) opens **Thread options**: harness profile, model, effort and mode.
- A **new** thread also picks its project and, optionally, a branch or worktree; the default is the project's main checkout.
- A **running** thread shows where it is working (branch, worktree, other repos it touched) as plain status that follows the agent.
- `Shift-Tab` cycles supervised → accept edits → plan.
- `Space m` picks the model and `Space e` cycles effort (vim NORMAL or the conversation).
- The mode shows under the composer only when it isn't supervised.

## Appearance (`ui.toml`)

- **`[harness.<name>]`**: `icon` (any glyph or text), `color`, `label`. The defaults are icon-only:
  - claude: `nf-cod-claude` in coral;
  - pi: `π` in blue;
  - agy: the Google glyph in blue.
- **`[statusline]`**: `style` (chips, powerline or plain), `separator`, and `lines` (rows of segments).
  - Segments: `model`, `effort`, `mode`, `usage`, `context`, `git`, `env`, `workspace`, `vim`.
  - Each segment can set its own `format` and `color`.
  - `lines = []` hides everything under the composer; the options popup still has it all.
- **`[mode_indicator]`**: `position` (composer-border, composer-prefix, statusline or hidden), plus `text` and `color` for each mode.
- Usage belongs to whoever bills the model. The model chip shows the harness icon; the usage figure shows the billing provider's icon (GitHub for Copilot).

`examples/ui.statusline.toml` rebuilds the owner's pi/claude statusline without a script.

`hame-views --snap "keys #label @x,y …" [--size WxH]` replays keys and clicks headless and prints the labelled frames.
