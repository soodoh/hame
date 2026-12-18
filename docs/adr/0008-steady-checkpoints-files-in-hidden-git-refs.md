# Steady checkpoints files in hidden git refs

**Steady** snapshots a **Thread**'s working tree at the start and end of every turn, independently of the **Harness**. It stages tracked and untracked files into a scratch index and keeps each snapshot as a commit under hidden refs (`refs/stead/checkpoints/…`), so nothing appears on the user's branches. **Rewind** offers "conversation only" or "files too", and file restore uses these refs. The same refs are what turn diffs are built from. The design follows T3 Code's, though none of its code is copied.

## Considered Options

- **The harness's own file restore.** We rejected it because no two harnesses agree. Claude restores only files its own edit tools touched, only with checkpointing turned on (it is off by default in stream-json), and not across a fork. pi has no file restore at all. Antigravity restores only from its own TUI, and ACP's `session/rewind` explicitly restores no files.
- **No file rewind in v1**, conversation only. We rejected it because turn diffs need the same snapshots, so file restore costs little extra.

## Consequences

- Each turn costs a `git add` over the worktree into a scratch index. Ignored files are never captured, so restoring never touches them (such as `.env.local`). Outside a git repository there are no checkpoints and no file restore.
- File restore is refused unless the **Thread** has a worktree that no other live **Thread** shares, because restoring would overwrite someone else's work.
- Before restoring, Steady takes a `pre-rewind` ref, and on any failure it puts every folder back from it.
- Steady deletes a **Thread**'s refs when the Thread is deleted, unless a live **Fork** still needs them. T3 does the same in its storage sweep. Removing a **Worktree** keeps the refs, because they live in the **Project**'s repository.
