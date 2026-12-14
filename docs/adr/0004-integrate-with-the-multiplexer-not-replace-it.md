# Integrate with the user's multiplexer instead of being one

Ownership is split three ways:

- **Stead owns the objects**: **Threads**, **Terminals**, **Projects** and their **open items**.
- **The user's Multiplexer** (herdr, tmux, zellij, WezTerm, Rex) **owns windows, panes and layout**.
- **A hame process in a pane is only a View.** It attaches to a stead object and can close at any time without stopping that object.

To reach a remote **Environment**, the local `hame` talks to that Environment's stead, so the remote machine needs no multiplexer.

## Considered Options

- **Our own herdr-like multiplexer**: one window for every project and environment, with tabs synced across devices the way T3 Code works. We rejected it because people who already live in herdr, tmux, Rex or WezTerm won't change their whole setup for one tool. Cross-device sync comes from stead owning the objects, not from stead owning a layout.
- **Delegating terminals to the multiplexer.** We rejected this because a multiplexer's panes cannot be synced to the planned desktop and mobile apps, and they die when the multiplexer restarts. Plain multiplexer shells stay available as the user's own; hame doesn't manage them.

## Consequences

- Hame needs a per-multiplexer adapter that detects the multiplexer, opens, focuses and lists panes, and reports status (OSC 7501, or herdr's socket).
- A View comes back through the multiplexer's own session restore, using OSC 7577 or herdr's resume hooks.
- When a Terminal is shown in a pane, hame sends a snapshot of the screen and then passes bytes straight through, so the multiplexer's emulator and scrollback do the work.
- Layout is per multiplexer and is never synced. Open items are synced.
