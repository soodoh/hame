# t3-tui

t3-tui is a terminal **Client** for T3 Code. It connects to one or more **Environments** and drives their agents. It reuses T3 Code's own vocabulary (see T3's `docs/internals/00_glossary.md`); terms there, such as Project, Thread, Turn, and Provider, carry the same meaning here unless redefined below.

## Language

**Environment**:
One running T3 server (`t3 serve` / `t3 service`) and the machine, credentials, and state it owns. It is the only agent runtime and the only persistent process: **t3-tui** holds no state that must outlive it.
_Avoid_: backend, daemon, host (when you mean the server)

**Client**:
A UI connected to one or more **Environments**. **t3-tui** is a Client, alongside T3's web, desktop, and mobile apps.
_Avoid_: frontend, app (ambiguous with the Electron app)

**t3-tui**:
This project: a standalone terminal **Client** for T3 Code.
_Avoid_: t3-herdr, the TUI plugin

**Pairing**:
Exchanging a one-time credential from an **Environment** (`t3 pair`) for a session that lets a **Client** connect to it.
_Avoid_: login, sign-in (those mean T3 Connect accounts)

**GUI**:
T3 Code's web and Electron apps together: the reference feature set **t3-tui** is measured against.
_Avoid_: the Electron app (when the web app has the feature too)
