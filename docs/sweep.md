# The fleet sweep

`node src/sweep/main.mjs --org <org>` scans every repository a GitHub App can
read and writes one JSON report per repository, plus `index.json` summarising
them: per repository its totals, the findings it waives (`waived`) and the
rules it waives past 10 % (`overWaived`, ADR-0001 §5). It is a Node script in this repository around the `tidemark` binary,
not a command of the binary (ADR-0003 §2.3): the script holds the App's key
and does the GitHub and git work; the binary scans each clone
(`tidemark report --format json`) and sees none of the credentials.
It is mode 2 of [ADR-0001](arch/adr-0001-tidemark.md) §2.3: a scheduled view
of the whole organisation, not a gate. It never fails anyone's pull request.

## What it may do, and how that is held

| Holds | How |
|---|---|
| The App reads and does nothing else | Its installation and the token it mints are checked on every run: any permission beyond `contents: read` and `metadata: read` stops the sweep before the first clone. The token is minted asking for exactly those two, and revoked at the end |
| Nothing from a scanned repository runs | `git clone --depth 1` of the default branch, no submodules, no LFS filter, no user or system git config. Tidemark reads files. No install, build or test, ever |
| The scan sees no credential | The binary is run with an argument vector (no shell), a time limit per repository (`--timeout`, 600 s by default) and an environment of `PATH`, locale, `TZ` and `TMPDIR` only |
| The key is reachable from `main` only | It is a secret of the `sweep` environment, whose deployment branches are `main`. A branch or a pull request cannot reach it, even by editing the workflow |
| The token leaves no trace | It reaches git through `GIT_CONFIG_*` in the environment, never the command line or the URL. No report carries it (a test checks) |
| One repository cannot stop the rest | Each is scanned in its own process; a failure is that repository's entry and makes the run exit 1 |

## Set up (once)

1. A GitHub App with **Contents: Read-only** and **Metadata: Read-only**,
   nothing else, webhook off, installed on the organisation.
2. In this repository, the environment `sweep`: deployment branches `main`,
   secret `TIDEMARK_APP_PRIVATE_KEY` (the App's PEM), variable
   `TIDEMARK_APP_ID`.
3. `docs/sweep-workflow.yml` copied to `.github/workflows/sweep.yml`. It
   runs in this repository, so the script is the checkout's; the binary is
   the release the workflow pins (`uses: Oneirico/tidemark@vX.Y.Z` with
   `install: true`, v0.5.0 or later), passed as `--tidemark`.

It runs nightly; *Actions → sweep → Run workflow* runs it now, optionally for
named repositories. The reports are the run's `sweep-<run id>` artifact, kept
90 days.

## Running it elsewhere

From a checkout of this repository, with Node 20+ and a `tidemark` binary
(a release, or `cargo build --locked --release` in `rust/`):

```bash
TIDEMARK_APP_ID=… TIDEMARK_APP_PRIVATE_KEY="$(cat app.pem)" \
GITHUB_API_URL=https://api.github.com \
  node src/sweep/main.mjs --org Oneirico --out sweep-out --repos my-repo \
    --tidemark "$(command -v tidemark)"
```

| Option | Is |
|---|---|
| `--org <org>` | The organisation the App is installed on (required) |
| `--out <dir>` | Where the reports go (default `tidemark-sweep`) |
| `--repos a,b` | Only these repositories |
| `--tidemark <path>` | The binary that scans; else `TIDEMARK_BIN`, else `tidemark` on PATH. It must answer `--version`, which the index records, or the sweep does not start |
| `--timeout <seconds>` | Per repository (default 600) |

Exit codes: `0` every repository scanned · `1` some failed (their entries
say why) · `2` usage, credentials, no working binary, or an App holding more
than read-only.
