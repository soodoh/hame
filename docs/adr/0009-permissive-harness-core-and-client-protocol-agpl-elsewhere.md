# A permissive harness core and client protocol, AGPL everywhere else

Hame has two licences. The crates other tools would want to embed are `MIT OR Apache-2.0`: the harness core (the **Harness** adapters, the common event model, and session search and conversion) and the client protocol that `hame` and future clients use to talk to **stead**. Everything else stays AGPL-3.0-only: stead, `hame`, the holder and its protocol, and the **Multiplexer** adapters. An AGPL library mostly pushes other agent UIs to write their own, while stead is where the product's value is and network copyleft protects it there. A permissive protocol crate lets anyone write a stead client without taking on the AGPL.

## Considered Options

- **Everything AGPL.** Rejected because nobody else would build on the harness adapters.
- **Everything permissive.** Rejected because it would let a closed, hosted fork of stead compete with it.
- **A CLA on the AGPL crates**, keeping the option to sell commercial licences later. Rejected because Hame is its owner's own tool first. A CLA would put contributors off for a commercial future that is unlikely. Contributions come in under each crate's own licence ("inbound = outbound").

## Consequences

- A permissive crate must never depend on an AGPL crate. CI enforces this with per-crate licence checks.
- With no CLA, once outside contributors land code in an AGPL crate, that crate can't be relicensed without their consent.
- Hame takes T3 Code's features and designs as inspiration only and copies none of its code, so it owes T3 no attribution. If code is ever copied or closely translated, that file carries T3's MIT notice.
