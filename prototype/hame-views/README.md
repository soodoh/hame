# PROTOTYPE: hame's views and navigation

Throwaway. Answers [hame's views and navigation](https://github.com/soodoh/hame/issues/37): how should `hame` look and move? Fake data only; nothing talks to a stead. Never merged to `main`.

```sh
bun run prototype:views          # or: cargo run --manifest-path prototype/hame-views/Cargo.toml
```

Run it at least 120×35. **F2** cycles three navigation variants and **F3** cycles the multiplexer: none (in place), herdr, then tmux.

| Variant                    | Shape                                                                                                                                                                                                                                 |
| -------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **A: one object per View** | Every View shows exactly one object full-width. Home is a sectioned list. Navigation is `Enter` / `Esc` and `Ctrl-P`. Closest to the glossary's View.                                                                                 |
| **B: rail + object**       | A persistent left rail (Needs you, Open items, Pinned/Active/Settled), with the object beside it. Home becomes a dashboard of what the rail doesn't hold. `Ctrl-B` focuses the rail. `Enter` retargets in place; `o` asks for a pane. |
| **C: table + command bar** | k9s-style: an info header, one table per resource, `:threads` / `:runs` / `:prs` and so on, `/` filters, plus a breadcrumb trail.                                                                                                     |

What to try:

- **Thread view:** `Ctrl-P` → "work" opens _Worktree cleanup races holder exit_. It has a session chain, fork lineage, rewound / during-Takeover / external marks, a Fresh session divider, a plan card (`^Y` Implement), subagents (`^S`), a PR card and a linked issue, and a queue (`↑`, `e`, `x`, `Shift-↑↓`). `Enter` steers, `Tab` queues, `Alt-Enter` interrupts. `/` opens the menu and `$` opens skills. `^F` cycles all / hide successful / Zen, `^D` opens the diff, `^E` opens files and `^T` starts Takeover.
- **_Pick a libghostty-vt build strategy_:** a pending question. The composer becomes the answer box and steering is disabled.
- **_Migrate settings schema to stead.toml_:** an agy Thread (it can't steer) with a migrated origin and the usage-limit banner (`^R` / `^A`).
- **Needs you (`i`):** answer approvals, questions and run asks in place.
- **Settings (`,`):** Environment, Project overrides (`o` / `x`), Harness profiles, and a **This Device** tab where Space marks each display preference keep or drop.
- **New thread (`Ctrl-N`):** Environment → Project → Harness profile.
- **Multiplexer:** with F3 on herdr or tmux, opening an object splits a fake pane and the toast shows the adapter call. Opening an object that's already shown focuses its existing pane. F4 cycles panes; F8 closes a View and the object keeps running.

`hame-views --snap "C-p w o r k Enter #label …"` replays keys on a 150×42 test backend and prints each frame. That's how this was checked headless.
