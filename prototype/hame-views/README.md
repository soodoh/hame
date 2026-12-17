# PROTOTYPE: hame's views and navigation

Throwaway. Answers [hame's views and navigation](https://github.com/soodoh/hame/issues/37) and [hame's own terminals](https://github.com/soodoh/hame/issues/53). Fake Thread data; the Terminals are real local PTYs; nothing talks to a stead. Never merged to `main`.

```sh
bun run prototype:views                                   # vim keys (default)
bun run prototype:views -- --emacs
bun run prototype:views -- --ui prototype/hame-views/examples/ui.statusline.toml
bun run prototype:views -- --keys prototype/hame-views/keys.example.toml
```

Use a Nerd Font 3.5+ terminal: the harness and provider icons are `nf-cod-claude` and friends.

Prototype switches: **F5** vim/emacs, **F6** phone width, **F7** statusline preset, **F8** where the vim mode shows.

Round 1 (variants A, B, C) is at `fb418b7`; round 2 (A vs T) at `57fbe9b`.

## Round 5: hame's own terminals ([#53](https://github.com/soodoh/hame/issues/53))

Multiplexer integration is gone. hame draws each Thread's Terminals itself, in tabs and splits. The Terminals here are **real**: real PTYs running your `$SHELL` in the Thread's directory. `vt100` stands in for libghostty-vt, and nothing outlives the prototype (real hame's holder keeps them running).

**F2** cycles where the terminals live:

- **T · tabs:** Conversation is tab 1 and never splits. Each terminal tab has its own splits.
- **P · panes:** the Conversation is a split too, so `A-v` from the composer gives conversation | shell in one tab.
- **D · drawer:** the Conversation stays put, and a T3-style bottom drawer holds the terminal tabs and splits. `C-Space z` fills the screen with the drawer.

**F9** sets where Alt chords go inside a focused Terminal: hame's global layer (the default), or the program. Fish and readline use `A-b`, `A-s`, `A-v`, `A-h`, `A-l` and `A-t` themselves.

Try these (vim preset; emacs uses the `C-z` prefix):

|                       |                                                                                                                          |
| --------------------- | ------------------------------------------------------------------------------------------------------------------------ |
| `A-l` / `A-h`         | next / previous tab (thread 1 starts with one shell tab)                                                                 |
| `A-t`                 | new terminal tab, on the Thread's Environment and directory                                                              |
| `A-v` / `A-s` / `A-x` | split right / split down / close the focused split                                                                       |
| `C-Space h j k l`     | move between splits (in D, `k` from the drawer reaches the conversation)                                                 |
| `C-Space z`           | zoom the focused split                                                                                                   |
| `C-Space [`           | copy mode: `j/k C-u/C-d g/G`, `v`/`V` select, `y` copies over OSC 52, `q` leaves                                         |
| `C-Space C-Space`     | sends a literal `C-Space` to the program (`C-z C-z` in emacs)                                                            |
| `C-\ C-n`             | leave the Terminal for the composer                                                                                      |
| `Esc Space t`         | **Takeover:** the Thread's harness TUI (`claude`/`pi`, else nvim) in its own tab, which closes when the program exits    |
| mouse                 | click focuses a split; drag selects and copies; the wheel scrolls back, or goes to the program if it asked for the mouse |

Only the global layer reaches hame from inside a Terminal. Every other key, including `Esc`, `C-c`, `C-w` and `C-o`, goes to the program. Run `nvim`, `htop` or `claude` in a tab to try full-screen programs.

Tabs and splits persist in the state file (`layouts = …`) and come back on restart. The shells restart because there is no holder.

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
