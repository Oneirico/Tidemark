# ADR-0007 — The Action asks the registries about new dependencies, in Node, when asked

**Status:** Proposed
**Date:** 2026-12-13
**Deciders:** Lead Architect (Oneirico)
**Amends:** [ADR-0003](adr-0003-rust.md) §2.5 (the Action needs no Node): one
opt-in step does
**Work:** #86


## 1. Context

`dependencies` flags a new direct dependency, but whether the name exists,
and how old its first release is, only its registry knows. Agents invent
plausible names and attackers register them; osv-scanner knows only
*known*-vulnerable versions, so a package malicious from its first release
passes. ADR-0003 §2.4 keeps the binary off the network, and §2.5 says the
Action needs no Node.

## 2. Decision

- **The binary stays offline.** It lists the direct dependencies above the
  mark, with manifest and ecosystem, as the JSON report's `newDependencies`,
  and flags offline two dependencies one slip apart (`near-miss`). It reads
  `go.mod` for those two only; imports still do not resolve through it
  (ADR-0003 §8.2).
- **An opt-in step of the Action asks the registries** (`registries: true`):
  npm, PyPI, crates.io and the Go proxy, for the new dependencies only, by
  name, with no token. It writes SARIF that `--import` ratchets like any
  wrapped tool's. Its code is `src/registries/`, Node built-ins only, as the
  sweep's is (ADR-0003 §2.3), and like the sweep it decides nothing the binary would.
- **That step needs Node on the runner.** ADR-0003 §2.5's "no Node" holds for every
  run that does not ask for it, as `semgrep: true` needs a semgrep the
  adopter installs. GitHub's hosted runners carry Node; a self-hosted one
  without it is refused with a message.

## 3. Options considered

| Option | Outcome |
|---|---|
| A. An HTTP client in the binary | Rejected. ADR-0003 §2.4: a TLS stack compiled into what every adopter runs, and a gate whose answer depends on the network. |
| B. The step in shell, `curl` and `jq` | Rejected. `jq` is not on every runner (Git Bash on Windows), four JSON shapes parsed in shell are untestable against recorded answers, and private sources (`.npmrc` scopes, `GOPRIVATE`) are worse read in shell. |
| **C. An opt-in Node step, built-ins only** | **Proposed.** Tested against recorded registry answers with no network; Node only for those who ask for it. |

## 4. When to stop

If adopters on self-hosted runners without Node want the step, or the
registries' answers need more than four small readers, the step becomes a
subcommand of a separate pinned tool rather than more Node in the Action.
