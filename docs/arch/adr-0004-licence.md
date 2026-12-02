# ADR-0004 — Tidemark is licensed Apache-2.0

**Status:** Accepted
**Date:** 2026-12-02
**Deciders:** Owner (Oneirico)
**Amends:** [ADR-0001](adr-0001-tidemark.md) §2.5 (the licence choice it defers
to its own record)
**Work:** #168

## 1. Context

Tidemark had no licence: no `LICENSE` file, and `license = "UNLICENSED"` in
`rust/Cargo.toml`. That means all rights reserved. ADR-0001 §2.5 wrote it to be
publishable and said publishing would be "a licence choice and a visibility
change", each recorded. This record is the first; the repository stays private.

Tidemark runs in other repositories' CI, so its licence is read by whoever
adopts it, and by their legal review, before it runs.

## 2. Decision

Tidemark is licensed under the Apache License, Version 2.0, copyright Oneirico.

- `LICENSE` holds the licence text unchanged; `NOTICE` the copyright line.
- `rust/Cargo.toml` and `package.json` say `Apache-2.0`.
- The patched tree-sitter grammars vendored into the crate keep their own
  licences, each in its folder's `LICENSE`; `NOTICE` says so.

## 3. Options considered

| Option | Outcome |
|---|---|
| Stay unlicensed | Rejected: no one outside Oneirico may run it, which ADR-0001 §2.5 was written to make possible |
| MIT | Permissive and short, but grants no patent licence |
| MIT OR Apache-2.0, the Rust convention | Two licences to state and check, and nothing Apache-2.0 alone does not give an adopter |
| **Apache-2.0** | Chosen: permissive, with an explicit patent grant and a `NOTICE` for attribution |
| A copyleft or source-available licence | Not considered: no part of ADR-0001's case depends on restricting reuse |

## 4. Consequences

- An adopter may run, change and redistribute Tidemark, keeping `LICENSE` and
  `NOTICE`.
- What is compiled in must stay compatible: `rust/licences.sh` already admits
  only MIT, Apache-2.0, BSD and BSL-1.0 (ADR-0003 §2.4), all of which are.
- A contribution from outside Oneirico comes in under Apache-2.0 (its §5); no
  separate contributor agreement is set up by this record.
- Publishing remains its own decision, under ADR-0001 §2.5's criteria.
