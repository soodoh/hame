# PROTOTYPE: hame's views and navigation

Throwaway. Answers [hame's views and navigation](https://github.com/soodoh/hame/issues/37): how should `hame` look and move? Fake data only; nothing talks to a stead. Never merged to `main`.

```sh
bun run prototype:views                 # vim keys (default)
bun run prototype:views -- --emacs      # emacs preset
bun run prototype:views -- --keys prototype/hame-views/keys.example.toml
```

Prototype switches (not part of the design):

| Key    | Switches                                                        |
| ------ | --------------------------------------------------------------- |
| **F2** | Layout: **A** (one object per View) or **T** (a TUI take on T3) |
| **F3** | Multiplexer: none, herdr, tmux                                  |
| **F5** | Keymap preset: vim or emacs                                     |
| **F6** | Phone width: draws hame in a 46-column frame                    |

Round 1 (variants B and C, retired) is at commit `fb418b7`.

## Keys

- **`?`** (vim) or **`F1`** / **`C-h`** (emacs) shows every binding for where you are, grouped by context, read from the live keymap.
- **vim:** Threads open in NORMAL mode (`j`/`k`, `C-d`/`C-u`, `gg`/`G`, `y`/`Y`/`n` for approvals, `1`–`3` for answers). `i` writes and `Esc` leaves the composer. `Space` is the leader (`Space d` diff, `Space t` Takeover, `Space i` Needs you), `C-w w`/`C-w q` move between or close panes, and `[t`/`]t` go to the previous or next thread.
- **emacs:** no modes, so the composer is always live. Lists use `C-n`/`C-p`, `C-v`/`A-v`, `A-<`/`A->`; thread commands live under `C-c`; panes are `C-x o`/`C-x 0`; `C-c C-c` and `C-c C-k` allow or deny.
- **Overrides:** `~/.config/hame/keys.toml` (or `--keys`) sets `preset` and rebinds any `[context] action = "key"`. Sequences are space-separated (`"C-x o"`), and `[]` unbinds.

## Layouts

- **A: one object per View.** Home is a sectioned list; `Enter` opens an object (in a new pane when multiplexed), `Esc` goes back.
- **T: like T3.** A sidebar with Search, New thread and Needs you, then Pinned / Active / Working / Settled thread cards (three lines each, not grouped by Project), and Settings / PRs / Issues / Usage at the bottom. The thread column is centred:
  - right-aligned user bubbles;
  - finished tool runs folded to "Worked for Ns";
  - plan, PR and approval cards;
  - the question docked above the composer;
  - model, permissions and plan chips, plus the branch toolbar.

  `Space d` toggles the diff panel, `Space j` the terminal drawer and `Space D` the thread details. `C-b` toggles the sidebar; `C-w h` focuses it.

## Narrow and phone

Below 80 columns (a narrow multiplexer pane, or F6):

- **A** stacks each list row onto two lines, compresses the thread header, and turns the breadcrumb into `‹ title`.
- **T** shows one surface at a time: the sidebar and diff become full-screen sheets, and the composer chips collapse.

`hame-views --snap "keys #label …" [--size 150x42]` replays keys on a test backend and prints the labelled frames. That's how this was checked headless.
