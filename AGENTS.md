# Tidemark — agent memory

A ratcheting quality gate other repositories run in their CI. Why and what:
[docs/arch/adr-0001-tidemark.md](docs/arch/adr-0001-tidemark.md). Usage: [README.md](README.md).
The work is the GitHub issues, viewed on the project board — there is no
roadmap file to keep in step with them.

## Commands

| Command | Purpose |
|---|---|
| `cd rust && cargo test` | Tidemark's tests; `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check` and `sh licences.sh` as in CI |
| `npm test` | The sweep's tests (`node --test test/*.test.mjs`) |
| `npm run check` | The binary gates Tidemark itself against `.tidemark/baseline.json` |
| `npm run bench` | Times a full run over this repository's tree at a tag (`scripts/bench.mjs`) |
| `sh rust/fuzz/run.sh [seconds] [target…]` | The fuzz targets (nightly and `cargo-fuzz`; CONTRIBUTING.md) |
| `npm run precommit:check` | All three. `.claude/hooks/checked-before-push.mjs` stops an agent pushing a tree it has not passed on |
| `cargo run --manifest-path rust/Cargo.toml -q -- schema > schema/config.schema.json` | Regenerate the schema after changing a check's `settings` (a test fails when stale) |
| `npm run docs:languages` | Regenerate `docs/checks.md`'s table of languages after changing a check's `reads` or a pack's capabilities (a test fails when stale) |

## Layout

Tidemark is one Rust crate, `rust/` (ADR-0003): a library and the `tidemark`
binary. Paths below are under `rust/src/`.

| Path | Role |
|---|---|
| `main.rs` | Entry point; nothing else |
| `cli/` | Arguments, commands, exit codes — the shell; `base.rs` (`--base`, `--changed`, hotspots, change coupling), `impact.rs` (`tidemark impact`), `hook.rs` (Claude Code's hooks), `explain.rs`, `mutate.rs`, `schema.rs` |
| `report/` | text / JSON / SARIF |
| `engine/` | Files, config, baseline and floors, renames, waivers, imported SARIF, the run, the health score (`tidemark/health@1`), the change map (`impact.rs`, `tidemark/impact@1`, ADR-0006), the config schema |
| `checks/` | One module per check, a `Check` with `id`, `title`, `description`, `per_file`, `validate`, `settings` (the JSON Schema of its config) and `run` |
| `lang/` | One pack per language (JavaScript/TypeScript, Python, Julia, Bash, Rust): a tree-sitter grammar and its capabilities (`caps.rs` names them), one file per capability per pack. A check asks `file.pack.caps` and skips a language without the capability; nothing outside `lang/` compares a pack's id with a literal (#44, #45; the `calls` rule in `.tidemark/config.json` enforces it). The JavaScript pack also reads the scripts of `.astro`, `.svelte` and `.vue` files, which `component.rs` cuts out in place (ADR-0010). Beside the packs, two hand-written readers that are not packs: `markdown.rs` of documents (ADR-0003 §7) and `stylesheet.rs` of CSS, `<style>` blocks and the CSS in strings a pack finds (ADR-0009). The bottom layer: it imports nothing of Tidemark's |
| `git/` | Read-only git for `--base`, `--changed`, hotspots and change coupling (#51–#53, #147): object reads only, never a working-tree diff, with the settings that could run a program switched off. Reached only from the CLI |
| `mutate/` | `tidemark mutate` (#42): plants bugs under pinned tests in a throwaway copy and runs the repository's own test command, each in a process group of its own |
| `rust/fuzz/` | Fuzz targets for the readers (#38): a crate of its own, outside the binary and `licences.sh`; seeds in `seeds/` |
| `rust/vendor/` | Patched copies of the JavaScript, TypeScript, Go, Bash and Julia grammars; each `TIDEMARK.md` says what was patched and when to drop it |
| `src/sweep/` (repository root) | The fleet sweep (#28), a Node script around the binary (ADR-0003 §2.3): the GitHub App, the shallow clone, then the binary's `report` once per repository with the credentials kept out of its environment. The only code that holds a credential or reaches the network; imports only `node:` and itself |
| `src/registries/` (repository root) | The Action's opt-in `registries` step (#86, ADR-0007): asks npm, PyPI, crates.io and the Go proxy about the binary's `newDependencies` by name, and writes SARIF for `--import`. With the sweep, the only code that reaches the network; Node built-ins only, tested against recorded answers |
| `scripts/release-cut.mjs`, `release-candidate.mjs` (repository root) | The release command (#72, #128, ADR-0008). `X.Y.Z-rc.K` gates `main`, takes the binaries `release-build.yml` built on GitHub-hosted runners, commits their SHA-256 into `action.yml` on no branch, tags it and publishes a pre-release; `X.Y.Z` ships the newest candidate's binaries and builds nothing. A person releases; `.claude/hooks/no-releases.mjs` stops an agent tagging or releasing. Node built-ins only |

The dependency points one way: cli → report → engine → checks → lang; `git` and
`mutate` sit beside the CLI and nothing below it may reach them; only they run
a process, and nothing reaches the network. A check is a pure function of the
files it is given. `.tidemark/config.json` enforces this with Tidemark's own
`layers` check.

## Rules

- **Few, pinned, permissive dependencies** (ADR-0003 §2.4): what is compiled in
  is on the list in `rust/licences.sh`, locked in `Cargo.lock`, under MIT,
  Apache-2.0, BSD or BSL-1.0; anything more needs an ADR change. Tidemark runs
  in other repositories' CI; a dependency is a supply-chain grant to all of
  them. The sweep uses Node built-ins only (`node:`).
- **No `unsafe`; no `unwrap`, `expect`, `panic` or unchecked indexing outside
  tests** (the crate's lints): a gate that crashes has not answered.
- **Nothing names a repository.** No domain, path, product or environment name
  in `rust/src/` or `src/sweep/` — those belong in the scanned repository's
  `.tidemark/config.json`. Nowhere in this repository — docs, tests, changelog,
  workflows, issues — names another Oneirico product or its infrastructure: a
  pilot is "a pilot", the runners are "the self-hosted runners" (ADR-0005 §3.3).
  How Tidemark plugs into another product is written in that product's
  repository, not here.
- **Every rule ships with a test that plants the violation** and a test that the
  nearest false positive passes. A check that cannot fail is not a check.
- **A finding's `key` is line-independent** — it names what was found, never
  where. Changing a key's shape invalidates every adopter's baseline: bump
  `BASELINE_VERSION` and say so in the changelog.
- **False positives are bugs in Tidemark.** Fix the rule; don't teach adopters
  to waive. If a rule's waiver rate passes ~10 %, it is wrong (ADR-0001 §5).
- **Files ≤ 400 code lines, functions ≤ 80** — the limits Tidemark enforces.
- Comments explain *why*, not *what*. Match the surrounding density.
- Never weaken the baseline to land a change: `--accept-new` is a person's
  reviewed, stated decision. `.claude/hooks/no-accept-new.mjs` stops an agent
  passing it or editing the baseline by hand.

## Git

- Work on a branch; PRs open as **drafts**; a human merges.
  `.claude/hooks/checked-before-push.mjs` and `draft-prs.mjs` stop an agent
  pushing to `main`, opening a PR that is not a draft, or merging one.
- **The issue is the record.** Work comes from an issue (`#N` in the commit and
  PR, `Closes #N` in the PR body). Every issue is a sub-issue of exactly one
  `epic`, carries a `P1`–`P3` label for priority, and its phase (the release it
  ships in) as its milestone. The project board is a view of those; never
  restate them in a file.
- Releases are tags `vX.Y.Z`, each shipping its newest candidate `vX.Y.Z-rc.K`; adopters pin them.
  Procedure and what a version promises: [docs/releasing.md](docs/releasing.md).
  A change adopters must act on goes under **Adopters must** in `CHANGELOG.md`.
