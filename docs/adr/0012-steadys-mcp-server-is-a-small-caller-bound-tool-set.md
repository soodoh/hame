# Steady's MCP server is a small, caller-bound tool set, and the `stead` CLI is the agent control plane

T3 makes MCP its whole agent-facing control surface: about 100 tools, served over HTTP to its own agents with per-Thread bearer tokens and to outside agents through OAuth. That many tools forces a `tool_search` proxy for harnesses that can't defer tools. Our agents call only a handful of these tools, so Steady's MCP server, registered as `stead`, holds only two kinds of tool:

- tools that need the calling **Thread**: returning workflow output, linking issues and PRs, delegating, and reading a **Thread log**;
- later, the forge API, which gives agents one interface across GitHub, GitLab and Forgejo.

Agents operate Stead itself the same way the user does, through the `stead` CLI. Steady sets `STEAD_THREAD` in everything it launches, so a command can name the Thread it came from.

## Trust

The server reaches each **Harness** as a stdio shim (`steady mcp`) that talks to that harness's own holder ([ADR 0007](0007-one-holder-process-per-terminal-and-harness-process.md)). The holder already knows the calling Thread, so there are no tokens, no OAuth, and no endpoint for agents Steady didn't launch. Every tool is still declared as one of three kinds: acting on the caller's own records, a read, or a write. Each call is checked:

- The caller must be live, not archived.
- Writes are capped at the Thread's approval level, so `delegate_task` can never start a Thread with broader approvals than its caller. Otherwise a plan-mode agent could escalate without the user's approval, which it can't do through the CLI because every shell command needs approval.
- Tools that touch only the caller's own records work at every level, including plan mode.

## Considered Options

- **T3's per-Thread bearer tokens and an OAuth server for outside agents.** Tokens exist only because T3 serves agents over HTTP outside its normal auth. The holder makes them unnecessary, and Steady as an OAuth server is ruled out. A static-bearer HTTP endpoint for outside agents may come later.
- **Forge tools as `stead pr …` / `stead issue …` commands.** As MCP tools, harness permission rules can allow `pull_request_read` and deny `pull_request_merge`, and a PR created through a tool links itself to its Thread.
- **Native structured output** (Claude `--json-schema`, Codex `outputSchema`) instead of a `submit_output` tool. ACP harnesses such as agy, which run most workflow steps, need the tool anyway, and the engine checks every result regardless. Codex's native output is an optimisation for later.

## Consequences

- Harnesses that can't defer tools (ACP, notably agy, which truncates tool lists around 10 KB) will need a `tool_search` + `tool_call` proxy once the forge tools land. A test of the directly listed tools' serialized size decides when, and the core tools always stay listed directly.
