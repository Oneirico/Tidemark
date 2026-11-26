# Tidemark — agent memory

A ratcheting quality gate other repositories run in their CI. Why and what:
[docs/arch/adr-0001-tidemark.md](docs/arch/adr-0001-tidemark.md). Usage: [README.md](README.md).
The work is the GitHub issues, viewed on the project board — there is no
roadmap file to keep in step with them.

## Commands

| Command | Purpose |
|---|---|
| `npm test` | `node --test` over `test/*.test.mjs` — the frozen JavaScript, until ADR-0003 step 5 deletes it |
| `cd rust && cargo test` | The Rust rebuild's tests; `cargo clippy --all-targets -- -D warnings` and `cargo fmt --check` as in CI |
| `npm run check` | The Rust binary gates Tidemark itself against `.tidemark/baseline.json` (the JavaScript under `src/` is excluded) |
| `npm run precommit:check` | All three — run before every push |
| `cargo run --manifest-path rust/Cargo.toml -q -- schema > schema/config.schema.json` | Regenerate the schema after changing a check's `settings` (a test fails when stale) |

## Layout

| Path | Role |
|---|---|
| `bin/tidemark.mjs` | Entry point; nothing else |
| `src/cli/` | Arguments, commands, exit codes — the shell |
| `src/report/` | text / JSON / SARIF |
| `src/engine/` | Files, comment blanking, config, baseline, the run |
| `src/sweep/` | The fleet sweep (#28), a JavaScript wrapper over the binary (ADR-0003 §2.3): the GitHub App, the shallow clone, then the binary's `report` once per repository with the credentials kept out of its environment. The only code that holds a credential or reaches the network; imports only `node:` and itself |
| `src/mutate/` | `tidemark mutate` (#42): plants bugs under pinned tests in a throwaway copy and runs the repository's own test command. With the sweep and `src/git/`, the only code that runs a process |
| `src/git/` | Read-only git for `--base`, `--changed` and hotspots (#51–#53): object reads only (`rev-parse`, `ls-tree`, `cat-file`, `log`, `ls-files`), never a working-tree diff, with the settings that could run a program switched off. Reached only from the CLI |
| `src/checks/` | One module per check: `{ id, title, practice, description, settings, run(ctx, settings) }` — `settings` is the JSON Schema of its config |
| `src/lang/` | One pack per language behind one interface (`index.mjs` names the capabilities): extensions, comment syntax, function finders, imports, tests, and what each check needs. The engine and every check ask `packOf(file)` and skip a language without the capability; nothing else compares `lang` with a literal or keys a table by it (#44, #45; the `calls` rule in `.tidemark/config.json` enforces it). The bottom layer: it imports nothing of Tidemark's |

The dependency points one way: cli → report → engine → checks → lang; the sweep
and mutate sit beside the CLI and nothing below it may import them. A check is a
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
- **The issue is the record.** Work comes from an issue (`#N` in the commit and
  PR, `Closes #N` in the PR body). Every issue is a sub-issue of exactly one
  `epic`, carries a `P1`–`P3` label for priority, and its phase (the release it
  ships in) as its milestone. The project board is a view of those; never
  restate them in a file.
- Releases are tags `vX.Y.Z` on the merge commit; adopters pin them.
  Procedure and what a version promises: [docs/releasing.md](docs/releasing.md).
  A change adopters must act on goes under **Adopters must** in `CHANGELOG.md`.
