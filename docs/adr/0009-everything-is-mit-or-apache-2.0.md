# Everything is `MIT OR Apache-2.0`

Every part of Stead, including **Steady**, the `stead` client, and the holder, is dual-licensed `MIT OR Apache-2.0`, the usual pair for Rust crates. Stead is its owner's own tool first, and the aim is to let anyone use, embed, fork, or host any part of it without friction. Apache-2.0 adds an explicit patent grant. Contributions come in under the same licence ("inbound = outbound"), with no CLA.

## Considered Options

- **A permissive harness core and client protocol, AGPL-3.0-only everywhere else.** This was the first plan, to stop a closed, hosted fork of Steady from competing with it. We dropped it because that risk matters little for a personal tool, while AGPL puts off contributors whose employers ban it, and two licences need per-crate licence checks in CI.
- **Everything AGPL.** Rejected because nobody else would build on the harness adapters.

## Consequences

- Anyone may run a closed, modified Steady as a hosted service. This is accepted.
- Moving to a copyleft licence later only covers new code: every version released before then stays available under `MIT OR Apache-2.0`.
- Stead takes T3 Code's features and designs as inspiration only and copies none of its code, so it owes T3 no attribution. If code is ever copied or closely translated, that file carries T3's MIT notice.
