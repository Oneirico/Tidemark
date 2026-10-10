# ADR-0001 — Tidemark: quality gates as their own work

**Status:** Proposed
**Date:** 2026-10-10
**Deciders:** Lead Architect (Oneirico)
**Context records:** the infrastructure repository ADR-0001 (the baseline), the infrastructure repository ADR-0002 (shape rules, §3.2 copy-not-link, §3.6 the runner image),
the first pilot #283/#284 (the code-size ratchet), the first pilot ADR-0048 (platform blocks; the second-consumer rule)

## 1. Context

A scout of the first pilot, the first pilot's core library and the infrastructure repository (October 2026) measured how far the
code keeps to practices the organisation already holds — 12-factor's
*Config*, pragmint's *separate config from code*, layering, failing loudly:

- `SOLVE_URL` silently falls back to `http://127.0.0.1:8390` in 13 places in
  one module, and one copy uses a port only the pilot uses;
- an unset `APP_ENV` means *dev*, which relaxes strict start-up — a deploy
  that forgets a variable runs fail-open;
- 51 of 90 files under one service's `routes/` call the ORM directly;
- one Python handler factory is a single 1,700-line closure; the 400-line limit
  applies to TS/JS only, so Python and Julia have none;
- hundreds of `# noqa`, `type: ignore` and skipped tests, none counted.

Where a gate exists, the code is disciplined; where none does, it drifts.
Agent-written code drifts faster: each change is locally reasonable, and
nobody carries the design between tasks. Review catches a mistake once; a
gate catches it every time.

Most of the checks wanted exist as tools (gitleaks, osv-scanner, Semgrep,
OpenSSF Scorecard). What none of them does: configuration in code beyond
secrets, an inventory of escape hatches, declared layers for a polyglot repo,
and — above all — the **ratchet**: a gate that passes inherited debt and fails
anything new, so a repository can adopt it on the day it has 1,000 findings.

## 2. Decision

### 2.1 Tidemark is its own repository

Not a directory of the infrastructure repository. the infrastructure repository is the ground the products stand on —
infrastructure, fleet configuration, rulings. the runner image, the CI runners, is
already a separate *work* (the infrastructure repository ADR-0002 §3.6); Tidemark is another one.

It is **software, not configuration**, so the copy-not-link rule (the infrastructure repository
ADR-0002 §3.2) does not fit it: a copied tool drifts by the second fix.
Repositories **pin a released version** (a tag) and are updated by
Dependabot, as `a shared container image` is consumed.

### 2.2 What lives where

| Thing | Lives in |
|---|---|
| The engine, the checks, the GitHub Action | this repository |
| A repository's settings — its domains, its layers, waivers, **its baseline** | that repository, under `.tidemark/` |
| The ruling: which gates every product runs | the infrastructure repository `kb/org/` |
| Infrastructure-specific checks (`check:fleet-no-values`, …) | stay in the infrastructure repository |

The baseline lives with the code it governs, so lowering the mark — or, rarely,
raising it — is a diff a reviewer sees in the same pull request.

### 2.3 Two modes

1. **Gate** — each repository's own CI runs `tidemark check` on every pull
   request: findings above the mark fail. This is the mode that matters.
2. **Fleet scorecard** — a scheduled run, owned by this repository, reads every
   repository and reports trends. **Read-only and static**: its identity is a
   GitHub App with `contents: read`, no write anywhere; it **never executes the
   code it reads** — no install (install scripts run code), no build, no test.
   Checks that need execution (coverage, mutation testing, test counts) run in
   the repository's own CI, on its own runners, and publish a result the
   scorecard reads. *Not built yet — §4.*

the infrastructure repository does not run the sweep: the infrastructure repository's CI identity holds the realm and the
cloud, and is the last identity that should gain read on every repository.

### 2.4 How the tool is built

- **The ratchet is the core.** A finding's key is line-independent (check,
  rule, file, *what* was found). The baseline stores a count and, for measured
  findings, the size. New or grown fails; the mark may only fall, unless
  `--accept-new` raises it in a reviewed diff.
- **Waivers carry a reason.** `tidemark: allow <check> <reason>`; a bare one is
  itself a finding. Linters' own suppressions (`# noqa`) do not waive Tidemark.
- **Nothing names a repository.** Domains, layers, boundaries come from
  `.tidemark/config.json`. This is the rule Tidemark enforces, applied to itself.
- **No runtime dependencies.** It runs in other repositories' CI; each
  dependency would be a supply-chain grant to all of them. Enforced by its own
  `layers` check.
- **Wrap, don't rewrite** (later): where a maintained tool does a job —
  osv-scanner, gitleaks, Semgrep, OpenSSF Scorecard — Tidemark runs it and
  ratchets its findings rather than reimplementing it.
- **Outputs:** text, JSON (the scorecard), SARIF 2.1.0 (findings inline on the PR).

### 2.5 Open source

Written to be publishable — no Oneirico vocabulary, no private dependency — but
not published. Criteria, all three: it has gated at least two products for a
quarter; fewer than ~10 % of its findings were waived as false positives; there
is outside interest. Publishing is then a licence choice and a visibility
change, recorded as its own ADR.

## 3. Options considered

| Option | Outcome |
|---|---|
| A. A directory of the infrastructure repository | Rejected — the infrastructure repository is infrastructure; a tool released on its own pace churns the infrastructure repository's history, and a central sweep from the infrastructure repository widens the infrastructure repository's identity |
| B. Copy the scripts into each product (as `kb/org` is copied) | Rejected — a tool that is copied drifts; fixes do not flow |
| C. Adopt existing tools only | Partly — they are adopted (§2.4, wrap), but none ratchets, none checks config-in-code or declared layers across TS, Python and Julia |
| **D. Own repository, pinned by version, ratchet-first, settings in each repo** | **Accepted** |

## 4. What this first version does — and does not

**Does:** the gate mode; six checks — `config-in-code`, `env`,
`escape-hatches`, `size`, `error-handling`, `layers` — over TS/JS, Python,
Julia and shell; the ratchet; text/JSON/SARIF; a composite GitHub Action.

**Does not yet:** the fleet scorecard (§2.3.2) and its GitHub App; wrapping
osv-scanner, gitleaks, Semgrep, Scorecard; coverage and mutation ratchets;
change coupling from git history; function length for TS (ESLint's
`max-lines-per-function` covers it where configured) and Julia. Each is an issue.

## 5. Consequences

- A repository can adopt Tidemark the day it has 1,000 findings, and from that
  day nothing gets worse unnoticed.
- The numbers it prints are a line scanner's, not a parser's: it errs toward
  reporting, and a false positive costs one reasoned waiver. If the waiver rate
  passes ~10 %, the rule is wrong, not the code.
- A baseline is a list of debt in plain sight. It will be long at first; that
  is the point.
