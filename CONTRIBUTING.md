# Contributing

Thank you for helping. Tidemark is a gate other repositories trust, so every
change is held to the rules it enforces on them.

## Issue numbers in the code

Tidemark was developed in a private repository before this one. A number such
as `(#114)` in a comment, a decision record or the changelog, from before
v0.8.0, names an issue there, not here.

## Before you write code

Open an issue first, and say what you saw: the repository shape, the finding,
and why it is wrong or missing. A false positive is a bug in Tidemark, and the
most useful report there is. A pull request without an agreed issue may be
closed so the discussion happens where it is recorded.

## The rules

[AGENTS.md](AGENTS.md) holds them, for people and coding agents alike. In short:

- every rule ships with a test that plants the violation and a test that the
  nearest false positive passes;
- a finding's key names what was found, never where;
- no new dependency without a decision record; no `unsafe`, `unwrap`,
  `expect` or `panic` outside tests;
- files at most 400 code lines, functions at most 80;
- `npm run precommit:check` passes before you push: formatting, lints, the
  licence list, the tests, and Tidemark gating itself.

## How closely a change is read

By what it can break, not by its size. A pull request takes the highest tier
of any file it touches, deleted and moved files included.

| Tier | A mistake here | How a person reads it |
|---|---|---|
| High | reaches every adopter at once, or cannot be taken back | Every line, before merging; the pull request says what was tried by hand |
| Medium | ships wrong findings or wrong output, and the next release fixes it | The tests first (the planted violation, the nearest false positive), then the change |
| Low | reaches nobody's CI | Skimmed; CI is the review |

A file takes the first row that matches it, and is low when none does. `*`
stops at a `/`, `**` does not.

| Tier | Paths | What goes wrong |
|---|---|---|
| High | `action.yml`, `.pre-commit-hooks.yaml`, `scripts/install.*` | What an adopter's CI or commit runs: a checksum not checked lets a replaced binary in |
| High | `.github/**`, `scripts/release-*.mjs` | What builds, attests, tags and publishes a release, and what each workflow is permitted |
| High | `rust/Cargo.toml`, `rust/Cargo.lock`, `rust/licences.sh`, `rust/rust-toolchain.toml`, `rust/vendor/**` | What is compiled into every adopter's binary, and the lints that keep it from crashing |
| High | `rust/src/git/**`, `rust/src/mutate/**` | The only code that runs a process, on a repository it does not trust |
| High | `src/sweep/**`, `src/registries/**` | The only code that holds a credential or reaches the network |
| High | `rust/src/checks/finding.rs`, `rust/src/engine/baseline.rs`, `rust/src/engine/baseline/**`, `rust/src/engine/renames.rs`, `rust/src/engine/renames/**`, `rust/src/engine/waivers.rs` | The ratchet: the baseline key, `BASELINE_VERSION`, and what passes as debt already recorded. Wrong, every baseline is invalid or new debt passes |
| High | `.tidemark/**` | This repository's own mark and layer rules: a raised mark or a dropped rule lets everything after it through |
| High | `.claude/**`, `AGENTS.md`, `CLAUDE.md`, `CONTRIBUTING.md` | The rules and guards every later change is made under, and this table |
| High | `LICENSE`, `NOTICE`, `SECURITY.md` | The terms adopters take Tidemark on |
| Medium | `rust/**` | Checks, language packs, engine, formats, CLI and their tests: a false positive or a missed finding, in one release |
| Medium | `rules/**` | The Semgrep pack the Action runs |
| Medium | `schema/**` | The config and the change map as adopters write and read them; most changes add a setting, which breaks nobody |
| Medium | `test/**`, `package.json` | The tests of the high-tier scripts, and what `precommit:check` runs |
| Medium | `CHANGELOG.md`, `docs/arch/**`, `docs/releasing.md`, `docs/*.yml` | What adopters are told to do and copy, and the decisions the code is held to |

The `review-tier` workflow reads this table, the only list there is, and
names the tier among the pull request's checks (`review tier: high`). It tells
the reader how to read; it never fails.

Paths do not show everything. These are high wherever they are made, and the
pull request says so:

- **A finding's key, a check's id or a rule's name changes**, in any check or
  in what is read from imported SARIF: every adopter's entries for it are
  stale. Each check's tests pin its own key; no one test pins them all.
- **A new check or kind, a stricter rule, a raised severity, a changed
  default**: adopters go red at their next pin
  ([what a version promises](docs/releasing.md#what-a-version-number-promises)).
- **The JSON or SARIF output, an exit code, or a versioned format**
  (`tidemark/health@N`, `tidemark/impact@N`) changes: whatever reads it breaks.
- **A setting is removed or renamed**: every config that names it is an error.
  It shows as lines taken out of `schema/config.schema.json`, which a test
  keeps in step with the checks.
- **A test is weakened** without being removed.

Two others reach a high path by themselves. A test removed lowers a floor in
`.tidemark/baseline.json`. A process run or the network reached from anywhere
else fails a layer rule in `.tidemark/config.json`.

## Fuzzing and the benchmark

A gate that crashes has not answered, and Tidemark reads whatever a repository
holds. The readers are fuzzed (#38) from `rust/fuzz/`, a crate of its own:
nothing of it is compiled into `tidemark`, so its dependency
(`libfuzzer-sys`) is outside the list `rust/licences.sh` keeps. It needs a
nightly compiler and `cargo-fuzz`:

```sh
rustup toolchain install nightly --profile minimal
cargo +nightly install cargo-fuzz --locked
sh rust/fuzz/run.sh 300                 # every target, 5 minutes each
sh rust/fuzz/run.sh 60 markdown packs   # only these
```

The targets are `markdown`, `stylesheets`, `config`, `baseline`, `sarif`, `waivers`,
`packs` (each language pack, through every check) and `manifests` (the
`package.json`, `pyproject.toml` and `tsconfig.json` readers the change map
resolves imports through). Seeds are kept in
`rust/fuzz/seeds/<target>/`; what a run adds goes to `rust/fuzz/corpus/`,
which is not committed. A crash is written to `rust/fuzz/artifacts/<target>/`;
reproduce it with `cd rust/fuzz && cargo +nightly fuzz run <target> <file>`,
then fix it with a regression test in the normal test suite, and add the input
to the seeds when it reaches something new.

`npm run bench` builds the release binary and times `tidemark report` over
this repository's tree at a tag (`v0.8.0` by default, `--ref` for another),
one warm-up and five timed runs; `--per-check` times each check alone, and
`--json` prints the numbers for a script. Compare medians on one machine, a
branch against `main`: the numbers mean nothing across machines.

The `fuzz` workflow runs both weekly and when dispatched by hand.

## Licence

Contributions are accepted under the Apache License 2.0, as section 5 of
[LICENSE](LICENSE) says: what you submit is licensed on the same terms as
Tidemark. There is no separate agreement to sign.

## Security

Don't report a vulnerability in an issue; see [SECURITY.md](SECURITY.md).
