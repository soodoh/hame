# Standalone pure Client; herdr out of scope

t3-tui is a standalone terminal **Client**. T3's server (an **Environment**) is the only agent runtime and the only persistent process: scheduled tasks, workflows, webhooks, agent processes, and terminal PTYs already run inside `t3 serve` / `t3 service`, so t3-tui runs no daemon and holds no state that must outlive it. It assumes a local server is already running (pointing at `t3 service install` when none is found) rather than supervising one.

We considered shipping as a herdr plugin (standalone core plus herdr extras). We rejected it because herdr and T3 each want to own agents, sessions, and SSH: herdr runs each agent's own TUI in a pane, while T3 runs agents headless and Clients render structured turns. Combining them forces an ownership decision nothing in our goal requires. herdr integration is out of scope, not on the roadmap; a herdr plugin would be its own future effort.

## Consequences

- t3-tui must render T3's server-side terminals itself (embed or attach), since no host multiplexer does it.
- Starting the local server on demand, SSH-managed Environments, and T3 Connect are roadmap items, not v1.
