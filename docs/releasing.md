# Releasing

Adopters pin `Oneirico/tidemark@vX.Y.Z`. A tag is a contract: the code at it
reports its own version, the action at it runs the binary built from it, and
the changelog says what moving to it costs.

## What a version number promises

| Change | Version | Why |
|---|---|---|
| A fix that removes false positives; docs | patch | Counts can only fall; nothing goes red |
| A new check, a new finding kind, a stricter rule | **minor** | New findings appear; an adopter's CI goes red until they fix or baseline them |
| A changed finding key, `BASELINE_VERSION`, a removed setting | **major** (or minor while 0.x, with a loud "Adopters must") | Every baseline, or every config, is invalid |

Anything that makes an adopter act goes under **Adopters must** in its
changelog entry.

## What a release is

The product is the `tidemark` binary (ADR-0003 §2.5), for four platforms, each
built natively on a runner of its own OS and architecture, `--locked
--release`, with the toolchain `rust/rust-toolchain.toml` pins and rustup
fetched by version and refused unless its checksum matches:

| Asset on the release `vX.Y.Z` | Built on |
|---|---|
| `tidemark-x86_64-unknown-linux-gnu` | `ubuntu-24.04` |
| `tidemark-aarch64-unknown-linux-gnu` | `ubuntu-24.04-arm` |
| `tidemark-aarch64-apple-darwin` | `macos-15` |
| `tidemark-x86_64-apple-darwin` | `macos-15-intel` |

Each comes with `<asset>.sha256`, and `SHA256SUMS` holds all four. The Linux
binaries link the glibc of Ubuntu 24.04 (2.39) and need it or later.

### Where the action's checksums come from

The action does **not** trust the checksums published on the release: whoever
can replace an asset can replace its `.sha256` beside it. The SHA-256 of each
binary is committed in `action.yml` (`TIDEMARK_VERSION`, `TIDEMARK_SHA256`), at
the commit the tag names, and reviewed in a pull request like any change. An
adopter who pins `@vX.Y.Z` (or its commit) runs exactly the bytes that commit
names; a replaced asset is refused with "checksum mismatch", and so is a binary
whose `--version` is not the version named. A commit that is not a release
names no binary, and the action refuses to run there (except with `source:
true`, below).

### The order of tag and checksums

The checksums must be in the commit the tag names, but the binaries are only
built from a commit. So the release is built twice, from the same code:

1. a **candidate** build of the release commit, whose checksums are committed;
2. the **tag** build of the commit that holds them, which differs from the
   candidate only in `action.yml` (not an input to the build). It must
   reproduce the candidate's bytes exactly, or nothing is published.

The second build is the check that the first one was honest: the bytes adopters
run were built twice, on two runs, from the tagged source. The build is
reproducible when nothing in it varies between the runs: the toolchain and
every crate are pinned (`Cargo.lock`), and the paths are fixed (`RUSTUP_HOME`,
`CARGO_HOME`, the checkout). The runner image is not pinned — its C compiler
builds the grammars — so tag within hours of the candidate, not days.

## Steps

1. **Release PR:** set `version` in `rust/Cargo.toml` (and `package.json` while
   the JavaScript remains: `npm test` fails if its version has no changelog
   heading), move the changelog's `unreleased` heading to `## [X.Y.Z] — date`,
   update the pins in `README.md` and `action.yml`'s usage comment. Merge.
2. **Candidate:** run the `release` workflow on `main` (Actions → release →
   Run workflow, or `gh workflow run release.yml --ref main`). It builds the
   four binaries, checks each prints `X.Y.Z`, and writes the block to commit in
   its job summary (also the `SHA256SUMS` artifact). It publishes nothing.
3. **Checksum PR:** in `action.yml`'s install step, set
   ```yaml
           TIDEMARK_VERSION: "X.Y.Z"
           TIDEMARK_SHA256: |
             <sha256>  tidemark-aarch64-apple-darwin
             <sha256>  tidemark-aarch64-unknown-linux-gnu
             <sha256>  tidemark-x86_64-apple-darwin
             <sha256>  tidemark-x86_64-unknown-linux-gnu
   ```
   from the summary, and nothing else. The reviewer compares the four lines with
   the candidate run's summary. Merge.
4. **Tag the checksum PR's merge commit** — never a commit on a branch — and
   push the tag:
   ```bash
   git checkout main && git pull
   git tag -a vX.Y.Z -m "Tidemark vX.Y.Z" && git push origin vX.Y.Z
   ```
5. The tag runs the `release` workflow again. Each build checks that the tag is
   `rust/Cargo.toml`'s version and `action.yml`'s `TIDEMARK_VERSION`, that the
   binary prints it, and that its SHA-256 is the one `action.yml` names; then
   the binaries, their `.sha256` files and `SHA256SUMS` are published on the
   tag's release, with the changelog's section as its notes.

`tidemark --version` on the tagged commit prints `X.Y.Z`, and the action at the
tag runs that binary.

**If the tag build does not reproduce** a checksum, nothing is published and no
adopter can be using the tag (the action at it has no binary to download).
Delete the tag (`git push origin :refs/tags/vX.Y.Z`), find what varied (a
changed runner image is the likely cause), and start again at step 2. Never
edit a published release's assets: the action pinned at its tag would refuse
them, which is the point.

## Testing the action before a release

`source: true` builds `tidemark` from the action's own checkout (its `rust/`,
`--locked`, rustup pinned by checksum) instead of downloading the release.
`ci.yml`'s `action` job uses it to run the action from the pull request, and
tests the download path with `.github/scripts/test-install.sh`, which serves a
binary built from the checkout through a stand-in `curl`: the named binary is
taken; a changed one, another platform's, another version's, or one with no
recorded checksum is refused.

`source: true` is not a way around the checksum: it builds the source of the
ref the caller pinned, which is the same code the checksums name, and the
caller already trusts that ref to run `action.yml` itself. It only costs a
build (a C compiler on the runner, a few minutes). There is no input that
points the action at another binary or another URL.
