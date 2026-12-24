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
