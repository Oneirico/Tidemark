# Adopting Tidemark

From "never heard of it" to a CI job that fails a pull request which makes
the code worse — without a week of noise. Budget an afternoon for a
repository the size of a few thousand files.

The order matters: tune first, baseline second. A baseline recorded before the
config is right preserves noise forever.

Every command below is the `tidemark` binary. This guide is for v0.5.0, the
first release of the binary, and later; the releases up to v0.4.0 were the
JavaScript version, run with `npx github:Oneirico/tidemark#v0.4.0`, and that
install no longer applies.

## 0. Install it

Each release carries `tidemark-aarch64-apple-darwin` (Apple silicon),
`tidemark-aarch64-unknown-linux-gnu` and, from the first release after v0.6.0,
`tidemark-x86_64-unknown-linux-gnu` (Oneirico/tidemark#125). v0.6.0 and
earlier have no x86_64 Linux binary. There is none for an Intel Mac; build it
there (below).

Download it and check it against the SHA-256 that `action.yml` records *at
that tag*, not the one beside it on the release. While Tidemark is private
the plain download URL answers 404, so go through `gh`, signed in as someone
who can read the repository:

```bash
V=X.Y.Z T=aarch64-apple-darwin          # or aarch64-unknown-linux-gnu, x86_64-unknown-linux-gnu
gh release download "v$V" -R Oneirico/tidemark -p "tidemark-$T"
gh api "repos/Oneirico/tidemark/contents/action.yml?ref=v$V" -H 'Accept: application/vnd.github.raw' |
  grep -Eo "[0-9a-f]{64}  tidemark-$T\$" | shasum -a 256 -c
chmod +x "tidemark-$T" && mkdir -p ~/.local/bin && mv "tidemark-$T" ~/.local/bin/tidemark
tidemark --version
```

`shasum -c` prints `tidemark-…: OK`; anything else, and the binary is not the
one the release names: delete it. `~/.local/bin` must be on your `PATH`.

Or build it from a checkout of the tag: `cargo build --locked --release` in
`rust/` (the toolchain is pinned in `rust/rust-toolchain.toml`; a C compiler
is needed for the grammars), then copy `rust/target/release/tidemark` onto
your `PATH`.

**What a run reads.** In a git repository, only what git tracks or would
track: a file `.gitignore` or `.git/info/exclude` ignores is not read, so your
checkout and CI's clone see the same files; a tracked file under an ignored
folder still is (from v0.6.0; up to v0.5.1, every file on disk). A folder
with a `.git` of its own — an agent's worktree under `.claude/worktrees/`, a
submodule, a nested clone — is another repository and never read. So agent
worktrees and scratch folders need nothing in Tidemark's config: ignore them
in git (`.claude/worktrees/`, `.agentsroom/`, …), as you would anyway. Keep
`exclude` for files git tracks but Tidemark should not judge, such as
generated code.

## 1. Look before you record

```bash
tidemark report > tidemark-report.txt
```

`report` never fails and writes nothing. Read it by check, highest severity
first, and ask of each block: *is this something we would act on?*

- **Mostly noise from one path** (generated code, vendored code, a fixtures
  tree) → `exclude` it.
- **Dev scripts reported as runtime** → add their paths to `tooling` (findings
  there drop one severity; `dev/`, `scripts/`, `infra/`, `bin/`, `tools/` are
  already tooling).
- **A check you will not act on in the next quarter** → switch it off
  (`"error-handling": false`) rather than baseline hundreds of findings nobody
  will lower. Turn it on when you will.
- **A finding that is simply wrong** → that is a Tidemark bug. Open an issue
  with the line; don't plan to waive it.

## 2. Tell it what only you know

Three checks need the repository's own knowledge, and are most valuable for it:

| Setting | What it does | Example |
|---|---|---|
| `ownDomains` | A literal URL under one of these in code is a deploy's address baked in — **high** instead of low | `["example.com"]` |
| `checks.env.boundary` | Env reads outside these files are findings — configuration enters in one place | `["src/config.ts", "**/settings.py"]` |
| `checks.layers.rules` | Imports that cross a boundary you declare | routes may not import the ORM |

Start with one layer rule — the one whose violation you most often catch in
review. A rule nobody believes in becomes a waiver habit.

## 3. Record the mark

```bash
tidemark init --own-domain example.com
```

`init` writes `.tidemark/config.json` (every check listed, `$schema` for your
editor) and `.tidemark/baseline.json`, and suggests domains that look like
yours. If you tuned a config in step 1–2, write it first and run `baseline`
instead — `init` refuses to overwrite a config without `--force`.

**Commit `.tidemark/` in a pull request of its own.** The baseline is a list
of the repository's debt; reviewing it once, as a list, is the point. Nothing
else should hide in that diff.

## 4. Gate in CI

```yaml
# .github/workflows/tidemark.yml
name: tidemark
on: [pull_request]
permissions:
  contents: read
jobs:
  gate:
    runs-on: ubuntu-latest                # x86_64 or aarch64 (ubuntu-24.04-arm)
    steps:
      - uses: actions/checkout@v4
      - uses: Oneirico/tidemark@vX.Y.Z    # v0.5.0 or later; needs no Node, no Rust
```

- **The runner**: Linux on x86_64 or aarch64, or Apple-silicon macOS. The
  x86_64 Linux binary arrives in the first release after v0.6.0
  (Oneirico/tidemark#125); on `ubuntu-latest` with v0.6.0 or earlier the
  install step stops with "names no released binary". Pin a later release,
  or add `source: true`, and the Action builds the binary from its own
  checkout (a few minutes, `--locked`). Both Linux binaries need glibc 2.39
  or newer (Ubuntu 24.04): on `ubuntu-22.04`, use `source: true`.
- **The token.** The Action downloads the binary through the GitHub API with
  its `token` input, the job's own `github.token` by default, and still
  refuses it unless its SHA-256 is the one in `action.yml` at the tag. The
  token needs **Contents: read on Tidemark's repository** — nothing else, and
  nothing on yours beyond what `actions/checkout` needs. The job's own token
  reads a public repository, but only *its own* private one.
- **While Tidemark is private**, two settings are needed:
  1. Tidemark allows the Action to be used: *Settings → Actions → General →
     Access → "Accessible from repositories in the Oneirico organization"*.
     This lets the runner check out the Action; it does not let the job's
     token read Tidemark's releases.
  2. A token that can read Tidemark, passed as `token`: a GitHub App
     installed on Tidemark with Contents read is the one to prefer (no
     person's account behind it, an hour's lifetime), or a fine-grained
     personal access token with only Tidemark and Contents read, kept as a
     secret.

  ```yaml
      steps:
        - uses: actions/checkout@v4
        - uses: actions/create-github-app-token@v2
          id: tidemark-token
          with:
            app-id: ${{ vars.TIDEMARK_APP_ID }}
            private-key: ${{ secrets.TIDEMARK_APP_KEY }}
            owner: Oneirico
            repositories: tidemark
            permission-contents: read
        - uses: Oneirico/tidemark@vX.Y.Z  # v0.6.0 or later: the token input
          with:
            token: ${{ steps.tidemark-token.outputs.token }}
  ```

  Without such a token, `source: true` still works: it builds from the
  Action's checkout, which the Access setting allows.
- **Pin a tag**, and let Dependabot move it (`package-ecosystem:
  github-actions`). Read the changelog's *Adopters must* before merging its PR.
- **SARIF** (`with: { sarif: true }`) puts findings inline on the pull request,
  but needs GitHub code scanning — on a private repository that means GitHub
  Advanced Security. Without it, the text output in the job log is the report.
- Add `tidemark check` to the local gate too (your `precommit:check` or
  equivalent), so the failure is found before the push.

## 5. Living with it

| Situation | Do |
|---|---|
| A PR fails with a new finding | Fix it. The message names the practice it breaks. |
| The finding is right but this line is the exception | `// tidemark: allow <check> <reason>` on the line or alone on the line above. The reason is required and will be read. |
| The finding is wrong | A Tidemark bug: open an issue. Waive with a reason that says "false positive, Oneirico/tidemark#N". |
| You cleaned something up | `tidemark baseline` lowers the mark — commit it with the cleanup. `check` reminds you when entries fell. |
| A deliberate, reviewed decision to take on new debt | `tidemark baseline --accept-new`. It shows in the baseline's diff; the reviewer decides. Never to get past red. |
| A rule's waiver rate passes 10 % | The text report warns. That rule is probably wrong for you — tell us, and switch it off until it is fixed. |

## 6. Reading the numbers

`report --format json` carries, per rule, `findings`, `waived` and
`waiverRate`. Two numbers tell you whether adoption is working:

- **the baseline's size over time** — it should only fall;
- **the waiver rate per rule** — above ~10 % means the rule, not the code, is
  wrong (ADR-0001 §5).

## 7. The code-health loop: an agent, a story, a feature

Agents break hard-to-read code about twice as often as healthy code, and they
fix most of what they are shown while they are still working. So Tidemark
gives the feedback at three points: after each edit, before the agent says it
is done, and on the pull request. The pull request is judged twice when it is
one story of a larger feature: against where it left main, and against where
the feature began. The second catches drift that no single story shows, such
as a file growing a little in every story, a helper copied twice, or a cycle
closed by the last story.

### In the agent: Claude Code hooks

```bash
tidemark init --agent-hooks
```

writes, or merges into, `.claude/settings.json`. Other hooks and settings are
kept, and running it again changes nothing:

```json
{
  "hooks": {
    "PreToolUse": [
      { "matcher": "Write",
        "hooks": [{ "type": "command", "command": "tidemark hook write", "timeout": 10 }] }
    ],
    "PostToolUse": [
      { "matcher": "Edit|MultiEdit|Write|NotebookEdit",
        "hooks": [{ "type": "command", "command": "tidemark hook edit", "timeout": 60 }] }
    ],
    "Stop": [
      { "hooks": [{ "type": "command", "command": "tidemark hook stop", "timeout": 300 }] }
    ]
  }
}
```

| Hook | Runs | When something is above the mark |
|---|---|---|
| `hook edit` (after every edit) | `check --changed`: the files that differ from `HEAD`, with the checks that read one file at a time — a third of a second on a 300-file repository | Exits 2. Claude Code hands stderr to the agent: one line per thing to fix, with what to do |
| `hook write` (before a Write) | With `documents.homes` set: whether the file is new Markdown outside the homes — the same list `doc-homes` reads | Exits 2 and the file is not written; the agent is told where Markdown lives. A file already there, or outside the repository, is let through |
| `hook stop` (before the agent finishes) | The full `check`, and `check --base $TIDEMARK_BASE` when that is set (the feature's start commit) | Exits 2 once: the agent goes back and fixes it. A second stop is let through, with the findings left for you to decide |

If Tidemark itself cannot run (a broken config, not a git repository), the
hook exits 1. Claude Code shows that to you, not to the agent, so the agent
is not stuck in a loop over something it cannot fix.

**The binary must be on the PATH where Claude Code runs.** The hooks name
`tidemark`, not a path, because a path is one machine's: whoever runs a
session in the repository installs the release (see the
[README](../README.md#use-it)) somewhere on their PATH, and a cloud or CI
session installs it in its setup (in Actions, the Action's `install: true`).
Without it each hook fails with the shell's "command not found", a
non-blocking error in Claude Code: you see it, the agent gets no feedback.
Commit `.claude/settings.json` so every session in the repository gets the
hooks.

### In CI: the story and the feature, reported to the delivery portal

For a product built through the delivery portal (its recipe:
`portal/docs/ci-code-health.md` in the the delivery portal repository). Each pull
request posts two results to the portal's `POST /api/evidence`: `code health
(story)` on the story and `code health (feature)` on the need. When the need's
last story merges, the portal dispatches the same workflow for the final
feature check. The pull request's text names the story, the need and the
feature's start commit (`codeHealth.baseCommit` in the work package), one per
line:

```text
Story: S-123
Need: N-45
Feature-Base: 3f2a9c1e…
```

```yaml
# .github/workflows/code-health.yml
name: Code health (the delivery portal)
on:
  pull_request:
  workflow_dispatch:        # the portal's final feature check
    inputs:
      base: { description: "Commit the feature started from", required: true }
      head: { description: "Commit to check (main after the last merge)", required: true }
      need: { description: "The portal's need id", required: true }
permissions:
  contents: read
jobs:
  health:
    runs-on: ubuntu-latest
    env:
      # Untrusted text: only read through the patterns below, never run.
      PR_BODY: ${{ github.event.pull_request.body }}
      BASE_REF: ${{ github.base_ref }}
    steps:
      - uses: actions/checkout@v4
        with:
          fetch-depth: 0    # --base reads the commits it compares
          ref: ${{ inputs.head || github.event.pull_request.head.sha }}
      - uses: Oneirico/tidemark@vX.Y.Z    # v0.5.0 or later: --base
        with:
          install: true                   # tidemark on the PATH; no gate here
      - name: Who this is about
        env:
          IN_NEED: ${{ inputs.need }}
          IN_BASE: ${{ inputs.base }}
        run: |
          # Every value is checked against its shape before it reaches GITHUB_ENV.
          ident() { printf '%s\n' "$1" | grep -xE '[A-Za-z0-9_-]{1,64}' | head -1; }
          sha() { printf '%s\n' "$1" | grep -xE '[0-9a-f]{7,64}' | head -1; }
          field() { printf '%s\n' "$PR_BODY" | tr -d '\r' | sed -nE "s/^$1: *([^ ]+) *$/\\1/p" | head -1; }
          echo "STORY=$(ident "$(field Story)")" >> "$GITHUB_ENV"
          echo "NEED=$(ident "${IN_NEED:-$(field Need)}")" >> "$GITHUB_ENV"
          echo "FEATURE_BASE=$(sha "${IN_BASE:-$(field Feature-Base)}")" >> "$GITHUB_ENV"
      - name: Story — what this pull request adds, against where it left main
        if: github.event_name == 'pull_request'
        run: |
          # The merge base, not origin/main: what main fixed since is not this story's debt.
          base=$(git merge-base "origin/$BASE_REF" HEAD)
          rc=0; tidemark check --base "$base" --format json --output story.json || rc=$?
          [ "$rc" -le 1 ]   # 1 = findings (reported below); 2 = Tidemark could not run
      - name: Feature — against where the feature began
        if: env.FEATURE_BASE != ''
        run: |
          rc=0; tidemark check --base "$FEATURE_BASE" --format json --output feature.json || rc=$?
          [ "$rc" -le 1 ]
      - uses: actions/upload-artifact@v4
        with: { name: code-health, path: "*.json", if-no-files-found: ignore }
      - name: Report to the portal
        env:
          PORTAL_URL: ${{ secrets.PORTAL_URL }}
          PORTAL_TOKEN: ${{ secrets.PORTAL_TOKEN }}   # scope read+drafts+evidence
          RUN_URL: ${{ github.server_url }}/${{ github.repository }}/actions/runs/${{ github.run_id }}
        run: |
          at=$(date -u +%Y-%m-%dT%H:%M:%SZ)
          item() {  # target-key target-id check-name report.json
            jq -c --arg k "$1" --arg id "$2" --arg check "$3" --arg link "$RUN_URL" --arg at "$at" '{
              ($k): $id, kind: "quality", source: "tidemark", check: $check,
              result: (if .totals.new == 0 then "PASS" else "FAIL" end),
              summary: .summary[0:500], link: $link, at: $at }' "$4"
          }
          items=()
          [ -n "$STORY" ] && [ -f story.json ] && items+=("$(item storyId "$STORY" "code health (story)" story.json)")
          [ -n "$NEED" ] && [ -f feature.json ] && items+=("$(item needId "$NEED" "code health (feature)" feature.json)")
          [ ${#items[@]} -eq 0 ] && exit 0
          printf '%s\n' "${items[@]}" | jq -s '{ items: . }' |
            curl -fsS -X POST "$PORTAL_URL/api/evidence" -H "authorization: Bearer $PORTAL_TOKEN" \
              -H "content-type: application/json" --data-binary @-
      - name: The gate
        run: |
          for f in story.json feature.json; do
            [ -f "$f" ] && ! jq -e '.totals.new == 0' "$f" >/dev/null && { echo "::error::$f: $(jq -r .summary "$f")"; exit 1; }
          done; true
```

What the JSON gives the portal:

| Field | Is |
|---|---|
| `totals.new` | The findings above the mark: 0 is PASS |
| `summary` | One sentence of at most 500 characters: how many, and the worst by name (`complexity/cyclomatic whatsNext in server/…`) |
| `mark` | What the run was judged against: `{ "kind": "commit", "commit", "ref" }` |
| `hotspots` | With `--base`: the files changed in most commits since, with their size and complexity, for whoever plans the cleanup |
| `testFollowsCode` | With `--base`: each test file whose assertion literals changed in ≥ 90 % of its subject's commits since (3 or more): `test`, `subject`, `commits`, `followed` |

The `Oneirico/tidemark` Action stays the repository's plain gate against its
committed baseline (section 4). This job adds the story and feature view
beside it.
