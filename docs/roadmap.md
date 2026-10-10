# Roadmap

The issues are the record; this page is their order. Each phase is a release
adopters can pin. Priority is the issue's `P1`–`P3` label; area is its epic.

| Epic | Area |
|---|---|
| [#3](https://github.com/Oneirico/Tidemark/issues/3) | Engine & ratchet — files, comments, baseline, reports |
| [#4](https://github.com/Oneirico/Tidemark/issues/4) | Checks — fitness functions |
| [#5](https://github.com/Oneirico/Tidemark/issues/5) | Wrapped tools — any SARIF ratcheted; osv-scanner, gitleaks, Semgrep, Scorecard |
| [#6](https://github.com/Oneirico/Tidemark/issues/6) | Fleet scorecard — every repository, read-only, over time |
| [#7](https://github.com/Oneirico/Tidemark/issues/7) | Adoption — onboarding, docs, releases |

## v0.2 — adoption-ready

Make the gate trustworthy enough for the first real adopter (the first pilot).

| Issue | | P |
|---|---|---|
| [#8](https://github.com/Oneirico/Tidemark/issues/8) | `tidemark init` — starter config and first baseline | P1 |
| [#10](https://github.com/Oneirico/Tidemark/issues/10) | Adoption guide | P1 |
| [#11](https://github.com/Oneirico/Tidemark/issues/11) | Waiver rate per rule | P1 |
| [#15](https://github.com/Oneirico/Tidemark/issues/15) | Pilot: the first pilot gates on Tidemark | P1 |
| [#9](https://github.com/Oneirico/Tidemark/issues/9) | Code patterns match inside strings | P2 |
| [#12](https://github.com/Oneirico/Tidemark/issues/12) | Strings spanning lines not tracked | P2 |
| [#13](https://github.com/Oneirico/Tidemark/issues/13) | Full config validation + JSON Schema | P2 |
| [#14](https://github.com/Oneirico/Tidemark/issues/14) | CHANGELOG and release procedure | P2 |

## v0.3 — more fitness functions

The checks a reviewer of agent-written code would otherwise do by eye.

| Issue | | P |
|---|---|---|
| [#17](https://github.com/Oneirico/Tidemark/issues/17) | Call boundaries (`fetch`, `prisma.`, `os.environ` only where named) | P1 |
| [#18](https://github.com/Oneirico/Tidemark/issues/18) | Weakened tests — a file's test count must not fall | P1 |
| [#19](https://github.com/Oneirico/Tidemark/issues/19) | Hidden Unicode in code and agent instruction files | P1 |
| [#20](https://github.com/Oneirico/Tidemark/issues/20) | Import cycles | P2 |
| [#21](https://github.com/Oneirico/Tidemark/issues/21) | Function length for TS/JS and Julia | P2 |
| [#22](https://github.com/Oneirico/Tidemark/issues/22) | Tests that assert nothing | P2 |
| [#16](https://github.com/Oneirico/Tidemark/issues/16) | Stubs and markers in runtime code | P3 |

## v0.4 — wrapped tools

Wrap, don't rewrite (ADR-0001 §2.4): adopt a maintained tool the day it has 400 findings.

| Issue | | P |
|---|---|---|
| [#23](https://github.com/Oneirico/Tidemark/issues/23) | Ratchet any SARIF (`--import`) | P1 |
| [#24](https://github.com/Oneirico/Tidemark/issues/24) | osv-scanner — vulnerable dependencies | P1 |
| [#25](https://github.com/Oneirico/Tidemark/issues/25) | gitleaks — secrets | P2 |
| [#26](https://github.com/Oneirico/Tidemark/issues/26) | Semgrep rule pack | P2 |
| [#27](https://github.com/Oneirico/Tidemark/issues/27) | OpenSSF Scorecard | P3 |

## v1.0 — fleet scorecard

The second mode (ADR-0001 §2.3): every repository, read-only, over time.

| Issue | | P |
|---|---|---|
| [#28](https://github.com/Oneirico/Tidemark/issues/28) | Fleet sweep — scheduled, read-only GitHub App, static only | P2 |
| [#29](https://github.com/Oneirico/Tidemark/issues/29) | Scorecard report and trends | P2 |
| [#30](https://github.com/Oneirico/Tidemark/issues/30) | Coverage and mutation results, ratcheted | P3 |
| [#31](https://github.com/Oneirico/Tidemark/issues/31) | Hotspots and change coupling | P3 |

## After v1.0

| Issue | | P |
|---|---|---|
| [#32](https://github.com/Oneirico/Tidemark/issues/32) | Open-source decision (ADR-0001 §2.5) | P3 |
