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

1. In the release PR: set `version` in `rust/Cargo.toml`, move the
   changelog's `unreleased` heading to the date, update the pins in
   `README.md` and `action.yml`, and fill the install step's
   `TIDEMARK_VERSION` and `TIDEMARK_SHA256` in `action.yml` with the version
   and each binary's SHA-256 (`tidemark-<target>`, one line each). How the
   binaries are built is not this repository's; the Action refuses any binary
   whose SHA-256 is not the one committed here, so build them before this PR
   and publish those same files on the tag's release.
2. Merge.
3. Tag the **merge commit** — never a commit on the branch — and push the tag:
   ```bash
   git checkout main && git pull
   git tag -a vX.Y.Z -m "Tidemark vX.Y.Z" && git push origin vX.Y.Z
   ```
4. Publish a GitHub release from the tag with the changelog section as its
   notes, and the binaries named in step 1 as its assets.

`tidemark --version` on the tagged commit must print `X.Y.Z`.
