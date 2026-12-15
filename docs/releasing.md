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

A release ships the binaries of a candidate that was tried first
([ADR-0008](arch/adr-0008-release-candidates.md)). A person releases; an agent
never does (`.claude/hooks/no-releases.mjs`).

1. **The release PR.** It sets `version` in `rust/Cargo.toml`, moves the
   changelog's `unreleased` entries under the version and its date, and updates
   the pins in `README.md`. It leaves `action.yml`'s `TIDEMARK_VERSION` and
   `TIDEMARK_SHA256` empty: on `main` they always are. Merge it.
2. **The candidate**, from a checkout with `gh` signed in:
   ```bash
   node scripts/release-cut.mjs X.Y.Z-rc.1
   ```
   It gates `main`'s tip, reading only. The checks:
   - the version is `rust/Cargo.toml`'s;
   - the changelog has its section, and nothing under `Unreleased`;
   - `action.yml` names no release;
   - the number is the next one, and `vX.Y.Z` is not released;
   - `ci` passed on the commit (a run still going is waited for).

   Then it builds, commits and publishes:
   - **Build.** It dispatches `release-build` (`.github/workflows/release-build.yml`)
     on GitHub's hosted runners and waits for it. `main` may move on from here.
     A job that got no runner is asked for again; one that failed stops the
     cut. The run attaches the binaries to a **draft** release, replacing any
     earlier draft: it makes no tag, and only people with write access see it.
     The cut downloads them and refuses one unless its SHA-256 matches the one
     the run wrote and, where it can run here, it says it is `X.Y.Z`.
   - **Commit.** It makes one commit on top of the built commit with git
     plumbing. Only `action.yml` changes: `TIDEMARK_VERSION` and one
     `TIDEMARK_SHA256` line per binary are filled in. `main` does not move.
     That commit's only name is the tag.
   - **Publish.** It tags the commit `vX.Y.Z-rc.1` (annotated), pushes only the
     tag, and publishes the draft as a **pre-release**, with `SHA256SUMS`.

   If it stops while it waits, take the same build up again with the
   `--run <id>` it printed.
3. **The trial.** A pilot pins `Oneirico/tidemark@vX.Y.Z-rc.1`, or installs it
   with `install.sh --version X.Y.Z-rc.1`, and runs its CI. Its binary reports
   `X.Y.Z`: it is the release's. A fix goes to `main` with its changelog line
   under `X.Y.Z`, then into `-rc.2`.
4. **The release**, by a person:
   ```bash
   node scripts/release-cut.mjs X.Y.Z
   ```
   It takes the newest candidate and builds nothing. It repeats the gate on the
   candidate's commit, holds each binary to the SHA-256 committed at the
   candidate's tag, and says how many later merges on `main` are not in it.
   It asks you to type the version, then tags and publishes as above.

`--dry-run` stops either command before the tag, so nothing is pushed or
published. It prints the commit and a folder holding the binaries and notes. A
candidate's dry run still builds, and leaves its draft; `--run <id>` reuses it.

`tidemark --version` from each asset must print `X.Y.Z`, a candidate's too, and the Action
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
