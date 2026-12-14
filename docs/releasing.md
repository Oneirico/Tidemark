# Releasing

Adopters pin `Oneirico/tidemark@vX.Y.Z`. A tag is a contract: the code at it
reports its own version, and the changelog says what moving to it costs.

## What a version number promises

| Change | Version | Why |
|---|---|---|
| A fix that removes false positives; docs | patch | Counts can only fall; nothing goes red |
| A new check, a new finding kind, a stricter rule | **minor** | New findings appear; an adopter's CI goes red until they fix or baseline them |
| A changed finding key, `BASELINE_VERSION`, a removed setting | **major** (or minor while 0.x, with a loud "Adopters must") | Every baseline, or every config, is invalid |

Anything that makes an adopter act goes under **Adopters must** in its
changelog entry.

A new check needs no hurried re-baseline. Its **Adopters must** entry offers
the way in: put the check in report-only mode with an end date
(`"mode": "report-only", "until": "YYYY-MM-DD"`,
[configuration](configuration.md#report-only-checks)), read what it finds,
fix or waive it, and let the date turn it on — rather than `baseline
--accept-new` in a hurry, or not upgrading.

## Steps

A person releases; an agent never does (`.claude/hooks/no-releases.mjs`).

1. **The release PR.** It sets `version` in `rust/Cargo.toml`, moves the
   changelog's `unreleased` heading to the date, and updates the pins in
   `README.md`. It leaves `action.yml`'s `TIDEMARK_VERSION` and
   `TIDEMARK_SHA256` empty: on `main` they always are. Merge it, and wait for
   `ci` to pass on the merge commit.
2. **The cut**, from a clean checkout with `gh` signed in:
   ```bash
   node scripts/release-cut.mjs X.Y.Z --dry-run
   ```
   ```bash
   node scripts/release-cut.mjs X.Y.Z
   ```
   It gates `origin/main`, reading only. The checks:
   - the version is `rust/Cargo.toml`'s;
   - the changelog has its section;
   - `action.yml` names no release;
   - no tag `vX.Y.Z` exists;
   - `ci` passed on the commit.

   Then it builds, commits, and asks before it publishes:
   - **Build.** It dispatches `release-build` (`.github/workflows/release-build.yml`)
     on GitHub's hosted runners and waits for it. The run attaches the binaries to a
     **draft** release of `vX.Y.Z`, replacing any earlier draft. A draft makes
     no tag, only people with write access can see it, and its assets do not
     count against the Actions storage quota that every private repository
     shares. The cut downloads the binary from the draft. It refuses a binary
     unless its SHA-256 matches the one the run wrote and it says it is
     `X.Y.Z`.
   - **Commit.** It makes one commit on top of `origin/main` with git
     plumbing. Only `action.yml` changes: `TIDEMARK_VERSION` and one
     `TIDEMARK_SHA256` line per binary are filled in. `main` does not move.
     That commit's only name is the tag.
   - **Confirm.** It asks you to type the version.
   - **Publish.** It tags the commit (annotated) and pushes only the tag.
     Then it publishes the draft, with the changelog section as its notes and
     the other binaries and `SHA256SUMS` added.

   `--dry-run` stops before the tag, so nothing is pushed or published; the
   draft stays. It prints the commit and a folder holding the binaries and
   notes. `--run <id>` uses the draft an earlier `release-build` run of the
   same commit wrote, instead of dispatching a new one.

`tidemark --version` from each asset must print `X.Y.Z`, and the Action
refuses any asset whose SHA-256 is not the one committed at the tag.

## Platforms

`release-build` builds each target natively on a GitHub-hosted runner, free
for a public repository (#3): `aarch64-unknown-linux-gnu` on
`ubuntu-24.04-arm`, `x86_64-unknown-linux-gnu` on `ubuntu-24.04`,
`aarch64-apple-darwin` on `macos-15`, and `x86_64-pc-windows-msvc` on
`windows-2025` (#45), whose asset alone is named `….exe`. Every binary says its `--version` and
gates this repository on the runner that built it, and the run's summary gives
each Linux binary's glibc floor. Nothing is built on the person's machine.

Each build remaps its source paths (`--remap-path-prefix`, and
`-ffile-prefix-map` for the grammars' C; on Windows `/d1trimfile:` and
`/PDBALTPATH`), and a binary that still names a home folder (`/home/…`,
`/Users/…`, `C:\Users\…`) is refused (#7). It is all in
`.github/scripts/build-release.sh`, which `ci` also runs on Windows for every
pull request, so the Windows build is tried before a release depends on it. Each one gets a
build-provenance attestation; `gh attestation verify <file> --repo
Oneirico/Tidemark` checks which commit and workflow made it.

Every other platform installs with `source: true`.
