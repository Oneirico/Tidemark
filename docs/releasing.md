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
     on the the self-hosted runners runners and waits for it. The run attaches the binary to a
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

CI builds both Linux targets on the self-hosted runners only, with no GitHub-hosted runners:
`aarch64-unknown-linux-gnu` natively, and `x86_64-unknown-linux-gnu` (#125)
cross-compiled with the x86_64 gcc and glibc in the runner image's runner image
(the runner image#34), since the grammars' C needs a C compiler for the target. Only the
aarch64 binary runs there: it alone says its `--version` and gates this
repository. The x86_64 one is checked to be an x86_64 executable, and the
run's summary gives both binaries' glibc floor; nothing in the cut runs it
unless the person cutting is on x86_64 Linux.

- `--local-mac` adds `aarch64-apple-darwin`, built on the person's Apple
  silicon Mac from the same commit's tree (not the working tree), `--locked`.
- Every other platform installs with `source: true`.
