# PROTOTYPE: stead's views and navigation

Throwaway. Answers [stead's views and navigation](https://github.com/soodoh/stead/issues/37) and [stead's own terminals](https://github.com/soodoh/stead/issues/53). Fake Thread data; the Terminals are real local PTYs; nothing talks to a steady. Never merged to `main`.

```sh
bun run prototype:views                                   # vim keys (default)
bun run prototype:views -- --emacs
bun run prototype:views -- --ui prototype/stead-views/examples/ui.statusline.toml
bun run prototype:views -- --keys prototype/stead-views/keys.example.toml
```

Use a Nerd Font 3.5+ terminal: the harness and provider icons are `nf-cod-claude` and friends.

Prototype switches: **F5** vim/emacs, **F6** phone width, **F7** statusline preset, **F8** where the vim mode shows.

Round 1 (variants A, B, C) is at `fb418b7`; round 2 (A vs T) at `57fbe9b`.

## Round 5: stead's own terminals ([#53](https://github.com/soodoh/stead/issues/53))

Multiplexer integration is gone, and stead draws each Thread's Terminals itself. The Terminals here are **real**: PTYs running your `$SHELL` in the Thread's directory. `vt100` stands in for libghostty-vt, and nothing outlives the prototype (real stead's holder keeps them running). Round 2 (`after the owner's notes`) replaced the T/P/D layouts with this:

- **Conversation tab:** the Conversation plus a terminal pane you toggle with `C-Space t`. **F2** cycles `terminal.panel`:
  - `bottom` (default, herdr/vim's "horizontal");
  - `right`;
  - `full`: the pane takes the whole tab like a zoom, and the toggle flips between it and the Conversation. Narrow and phone widths (F6) always use this.

  `A-s` / `A-v` from the composer open the pane below / beside it.
- **Terminal tabs** (`A-t`): tmux-style splits with `A-v` (right), `A-s` (down) and `A-x` (close). `C-Space z` zooms.
- **Moving:** `A-h/j/k/l` move to the pane in that direction. **F9** cycles `terminal.edge`:
  - `tab` (default): `A-h`/`A-l` at the left/right edge go to the previous/next tab, landing on the nearest pane, so with one pane they behave like herdr's tab keys;
  - `wrap`: `A-h`/`A-l` wrap inside the tab, and `C-Space p`/`C-Space n` switch tabs.

  Up and down only ever move between panes. `C-Space p/n` work in both modes.
- **Threads** take herdr's agent keys, `A-J`/`A-K`. Projects stay on `A-H`/`A-L` (herdr's workspaces), and the next/previous thread that needs you moves to `A-a`/`A-A`.
- **Alt chords are stead's** inside a Terminal, as in herdr. Every other key, including `Esc`, `C-c` and `C-w`, goes to the program. `C-Space C-Space` sends a literal `C-Space`.

Copy mode takes the best-loved parts of tmux, zellij/herdr and WezTerm/kitty:

|                                |                                                                                                                                            |
| ------------------------------ | ------------------------------------------------------------------------------------------------------------------------------------------ |
| `C-Space [` or `C-Space Enter` | copy mode (herdr's keys): `h j k l w b e W B E 0 ^ $ gg G H M L C-u C-d C-b C-f`                                                           |
| `v` / `V` / `C-v`              | character / line / block selection; `o` swaps ends; `y` or `Enter` copies (OSC 52) and leaves                                              |
| `/` `?` then `n` `N`           | search, with every match highlighted and a match count; smart case                                                                         |
| `[` / `]`                      | previous / next shell prompt (OSC 133 marks; fish 4 emits them)                                                                            |
| `Y`                            | copy the output of the last command at or above the cursor (kitty's "last command output")                                                 |
| mouse wheel                    | scroll mode (tmux): scrolling back to the bottom leaves it, and typing goes straight to the program                                        |
| drag, double-, triple-click    | select and copy; word; line. Shift bypasses programs that grab the mouse                                                                   |
| `C-Space f`                    | **quick select** (WezTerm/kitty hints): labels on URLs, paths, `file:line`, hashes and IPs; the label copies, the label in capitals pastes |
| `C-Space E`                    | the scrollback in `$EDITOR`, in a tab that closes when the editor quits (herdr/zellij)                                                     |

Also: `Esc Space t` is **Takeover**, which runs the harness TUI in its own tab. `C-\ C-n` goes back to the composer. Tabs and panes, including a hidden Conversation pane, persist in the state file and come back on restart; the shells restart because there is no holder.

## Global keys

A global layer works everywhere, even mid-sentence, like herdr's or tmux's own keys around nvim. Inside the thread view, the conversation and composer keep their own modes.

- **vim preset:** Alt chords (herdr/zellij style) plus a `C-Space` prefix (tmux style).
  - Threads: `A-j`/`A-k` next/previous, `A-J`/`A-K` next/previous that needs you, `A-1..9` jump.
  - Also `C-Space l` last thread, `A-w` picker, `A-n` new.
  - Projects: `A-H`/`A-L`, or `C-Space s` to pick.
  - Reserved for terminal tabs: `A-h`/`A-l`, `A-t`, `A-v`/`A-s`/`A-x`, `C-Space z`, `C-Space [`.
- **emacs preset:** Meta is for editing, so the prefix is `C-z` (`C-z n/p/b/c/s`, and `C-z 2/3/0` for splits).
- Unsent text is kept per thread, so switching mid-sentence loses nothing.
- The bottom bar is the global bar: project, this thread's place and tabs, a PREFIX badge, the Needs you count, and the help key.

## Focus

Keys go to one region at a time: **threads** (sidebar), **conversation**, **composer**, or a **page**. Focus shows where it lives: the composer border, a gutter beside the conversation, the sidebar's border.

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
- stead starts in the project containing the directory you launch it from. Anywhere else, it opens the last-used project.
- Pinned / Working / Active / Settled each fold with Enter or a click, and the folds stick across restarts. Settled starts folded and opens as quiet one-line rows.
- This prototype keeps that state in `~/.local/state/stead-prototype/state.toml`. Delete it freely.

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

`stead-views --snap "keys #label @x,y …" [--size WxH]` replays keys and clicks headless and prints the labelled frames.
