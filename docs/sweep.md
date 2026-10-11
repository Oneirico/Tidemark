# The fleet sweep

`tidemark sweep --org <org>` scans every repository a GitHub App can read and
writes one JSON report per repository, plus `index.json` summarising them.
It is mode 2 of [ADR-0001](arch/adr-0001-tidemark.md) §2.3: a scheduled view
of the whole organisation, not a gate. It never fails anyone's pull request.

## What it may do, and how that is held

| Holds | How |
|---|---|
| The App reads and does nothing else | Its installation and the token it mints are checked on every run: any permission beyond `contents: read` and `metadata: read` stops the sweep before the first clone. The token is minted asking for exactly those two, and revoked at the end |
| Nothing from a scanned repository runs | `git clone --depth 1` of the default branch, no submodules, no LFS filter, no user or system git config. Tidemark reads files. No install, build or test, ever |
| The key is reachable from `main` only | It is a secret of the `sweep` environment, whose deployment branches are `main`. A branch or a pull request cannot reach it, even by editing the workflow |
| The token leaves no trace | It reaches git through `GIT_CONFIG_*` in the environment, never the command line or the URL. No report carries it (a test checks) |
| One repository cannot stop the rest | Each is scanned in its own process; a failure is that repository's entry and makes the run exit 1 |

## Set up (once)

1. A GitHub App with **Contents: Read-only** and **Metadata: Read-only**,
   nothing else, webhook off, installed on the organisation.
2. In this repository, the environment `sweep`: deployment branches `main`,
   secret `TIDEMARK_APP_PRIVATE_KEY` (the App's PEM), variable
   `TIDEMARK_APP_ID`.
3. `docs/sweep-workflow.yml` copied to `.github/workflows/sweep.yml`.

It runs nightly; *Actions → sweep → Run workflow* runs it now, optionally for
named repositories. The reports are the run's `sweep-<run id>` artifact, kept
90 days.

## Running it elsewhere

```bash
TIDEMARK_APP_ID=… TIDEMARK_APP_PRIVATE_KEY="$(cat app.pem)" \
GITHUB_API_URL=https://api.github.com \
  node bin/tidemark.mjs sweep --org Oneirico --out sweep-out --repos the infrastructure repository
```

Exit codes: `0` every repository scanned · `1` some failed (their entries
say why) · `2` usage, credentials, or an App holding more than read-only.
