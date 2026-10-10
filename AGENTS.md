# Tidemark — agent memory

A ratcheting quality gate other repositories run in their CI. Why and what:
[docs/arch/adr-0001-tidemark.md](docs/arch/adr-0001-tidemark.md). Usage: [README.md](README.md).

## Commands

| Command | Purpose |
|---|---|
| `npm test` | `node --test` over `test/*.test.mjs` |
| `npm run check` | Tidemark gates itself against `.tidemark/baseline.json` |
| `npm run precommit:check` | Both — run before every push |

## Layout

| Path | Role |
|---|---|
| `bin/tidemark.mjs` | Entry point; nothing else |
| `src/cli/` | Arguments, commands, exit codes — the shell |
| `src/report/` | text / JSON / SARIF |
| `src/engine/` | Files, comment blanking, config, baseline, the run |
| `src/checks/` | One module per check: `{ id, title, practice, description, run(ctx, settings) }` |

The dependency points one way: cli → report → engine → checks. A check is a
pure function of the files it is given. `.tidemark/config.json` enforces this
with Tidemark's own `layers` check.

## Rules

- **No runtime dependencies.** Node built-ins only (`node:`). Tidemark runs in
  other repositories' CI; a dependency is a supply-chain grant to all of them.
- **Nothing names a repository.** No domain, path, product or environment name
  in `src/` — those belong in the scanned repository's `.tidemark/config.json`.
- **Every rule ships with a test that plants the violation** and a test that the
  nearest false positive passes. A check that cannot fail is not a check.
- **A finding's `key` is line-independent** — it names what was found, never
  where. Changing a key's shape invalidates every adopter's baseline: bump
  `BASELINE_VERSION` and say so in the changelog.
- **False positives are bugs in Tidemark.** Fix the rule; don't teach adopters
  to waive. If a rule's waiver rate passes ~10 %, it is wrong (ADR-0001 §5).
- **Files ≤ 400 code lines, functions ≤ 80** — the limits Tidemark enforces.
- Comments explain *why*, not *what*. Match the surrounding density.
- Never weaken the baseline to land a change: `--accept-new` is for a
  reviewed, stated decision, not a way past red.

## Git

- Work on a branch; PRs open as **drafts**; a human merges.
- Releases are tags `vX.Y.Z`; adopters pin them.
