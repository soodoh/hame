# hame

hame drives every coding-agent **Harness** through one interface. Its daemon, **stead**, keeps **Threads** and **Terminals** running independently of anything that shows them, on your machine or on your own server.

## Language

### Product

**Hame**:
The product: the `hame` terminal client (TUI and CLI) together with its daemon, **stead**. It is pronounced "haym".
_Avoid_: the wrapper, the TUI (when you mean the whole product)

**Stead**:
Hame's headless daemon, one per **Environment**. It owns **Threads**, **Terminals**, **Projects**, workflows, and settings, and has no UI of its own.
_Avoid_: server (ambiguous with the machine), backend, the runtime

**Environment**:
One running **stead** together with the machine, credentials, and state it owns.
_Avoid_: host, remote, server

### Agents

**Harness**:
A third-party coding-agent program that hame drives, such as Claude Code, Codex, Antigravity, pi, or FreeHand.
_Avoid_: provider, agent (when you mean the program), CLI

**Harness profile**:
A named configuration for launching one **Harness**, with its own binary, arguments, environment, credentials, and model preferences. Every **Thread** runs under exactly one profile, and one harness can have several.
_Avoid_: provider instance, instance, account

**Harness session**:
A **Harness**'s own record of one conversation, kept in that harness's own storage.
_Avoid_: chat, transcript (when you mean the record itself)

**Thread**:
A conversation with an agent that **stead** runs through a **Harness profile**.
_Avoid_: session (that is the **Harness session**), chat

**Takeover**:
The state of a **Thread** while its **Harness session** is open in the **Harness**'s own interface instead of under **stead**'s control. It ends when that interface exits.
_Avoid_: escape hatch, native mode, detach

**Fresh session**:
Starting a new **Harness session** for a **Thread** without carrying any context into it. Earlier conversation stays visible in the **Thread** but never reaches the new session.
_Avoid_: clear, reset, new chat

### Thread lifecycle

**Pin**:
Keeping a **Thread** at the top of its list until it is unpinned. A pinned **Thread** never **settles** on its own.
_Avoid_: favourite, star

**Settle**:
Marking a **Thread** as done, either by hand or automatically once it goes quiet or its work ends. A settled **Thread** leaves the active list but stays searchable, and a new message makes it active again.
_Avoid_: close, complete, resolve

**Archive**:
Putting a **Thread** away. An archived **Thread** is hidden from every list and refuses new messages until it is unarchived, but it stays searchable.
_Avoid_: hide, delete (deleting removes the **Thread** for good)

### Workspace

**Project**:
A repository on one **Environment** that **Threads** and **Terminals** belong to.
_Avoid_: workspace (the **Multiplexer**'s term), repo (when you mean the hame object)

**Terminal**:
A shell or other program in a PTY that **stead** owns. It keeps running when every **View** of it closes.
_Avoid_: pane, tab

**Open items**:
The **Threads** and **Terminals** a **Project** currently has open. **Stead** keeps this list and shares it with every device.
_Avoid_: tabs, layout

**View**:
A `hame` process in a **Pane** that shows one **stead** object: a **Thread**, a **Terminal**, or a **Project**'s home. Closing it never stops the object.
_Avoid_: client, tab, window

**Multiplexer**:
The user's own terminal workspace manager, such as herdr, tmux, zellij, WezTerm, or Rex. It owns windows, tabs, **Panes**, and layout. Hame integrates with it and never replaces it.
_Avoid_: host, terminal (when you mean the multiplexer)

**Pane**:
A region of the **Multiplexer** that runs one process. Hame puts **Views** in panes.
_Avoid_: window, split
