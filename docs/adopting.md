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
`tidemark-aarch64-unknown-linux-gnu` and `tidemark-x86_64-unknown-linux-gnu`,
and, from v0.9.0, `tidemark-x86_64-pc-windows-msvc.exe`.
v0.6.0 and earlier have no x86_64 Linux binary, and v0.5.0 to v0.7.0 here
carry no macOS one: on a Mac, pin v0.8.0 or later. There is none for an Intel
Mac; build it there (below).

Download it and check it against the SHA-256 that `action.yml` records *at
that tag*, not the one beside it on the release:

```bash
V=X.Y.Z T=x86_64-unknown-linux-gnu      # or aarch64-unknown-linux-gnu, aarch64-apple-darwin
curl -fsSLO "https://github.com/Oneirico/Tidemark/releases/download/v$V/tidemark-$T"
curl -fsSL "https://raw.githubusercontent.com/Oneirico/Tidemark/v$V/action.yml" |
  grep -Eo "[0-9a-f]{64}  tidemark-$T\$" | shasum -a 256 -c
chmod +x "tidemark-$T" && mkdir -p ~/.local/bin && mv "tidemark-$T" ~/.local/bin/tidemark
tidemark --version
```

`shasum -c` prints `tidemark-…: OK`; anything else, and the binary is not the
one the release names: delete it. `~/.local/bin` must be on your `PATH`.

**The install script** does the same in one command, from v0.9.0 (it can
install v0.8.0's binaries too). Download it from a tag,
read it, then run it — never pipe it into a shell:

```bash
curl -fsSLO "https://raw.githubusercontent.com/Oneirico/Tidemark/vX.Y.Z/scripts/install.sh"
sh install.sh --version X.Y.Z          # --dir DIR (default ~/.local/bin), --target TARGET
```

It reads the SHA-256 from `action.yml` at the tag, refuses a binary whose sum
or `--version` differs, and installs nothing then. It needs `curl` and
`sha256sum` or `shasum`.

**Windows.** `tidemark-x86_64-pc-windows-msvc.exe` ships from v0.9.0;
v0.8.0 and earlier have none. In PowerShell:

```powershell
Invoke-WebRequest -UseBasicParsing -OutFile install.ps1 "https://raw.githubusercontent.com/Oneirico/Tidemark/vX.Y.Z/scripts/install.ps1"
powershell -ExecutionPolicy Bypass -File install.ps1 -Version X.Y.Z   # -Dir DIR
```

It checks the binary as `install.sh` does and puts `tidemark.exe` in
`%LOCALAPPDATA%\Programs\tidemark`, which you add to `PATH` yourself; in Git
Bash, `install.sh` fetches the `.exe`. Paths are reported with forward slashes
on Windows too, so a baseline is the same on every system. Check out with
`core.autocrlf false` (or a `.gitattributes` with `eol=lf`): CRLF line
endings are other bytes, and Tidemark reads bytes.

**The pre-commit framework.** With `tidemark` on the `PATH` (any route
above), add to `.pre-commit-config.yaml`:

```yaml
repos:
  - repo: https://github.com/Oneirico/Tidemark
    rev: vX.Y.Z                 # the release whose binary you installed
    hooks:
      - id: tidemark            # tidemark check --changed, on each commit
      - id: tidemark-full       # tidemark check, the whole gate, on push
```

`pre-commit install` (and `pre-commit install --hook-type pre-push` for
`tidemark-full`). The hooks build nothing: they run the binary you installed
and verified, so keep `rev` and that binary at the same release. A commit
that adds findings above the mark fails with them listed; the baseline is
recorded as in step 4, never by the hook.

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

A file kept in Git LFS whose content was not fetched is a pointer, and is not
read (#211); GitHub's checkout action fetches none unless you set `lfs: true`.
So a source file in LFS is judged only where its content is, and a mark
recorded there may hold debt CI does not see. Such files are mostly bundles
nobody edits: list them under `exclude`, and every checkout sees the same.
`--base` and `--changed` compare a fetched file with the content the commit
points to, so one nobody touched is not new.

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

### Names a catalogue declares against the code's registry

A hand-written catalogue of the names an agent may use (verbs, handlers, step
kinds) and the table in code that registers them drift apart: a name is added
to one and not the other, or spelt a third way. `pairs` holds them together.
Its `within` narrows a side to one block — the lines indented under a line
the first pattern matches, then under the second inside it, and so on — and
reads names only from that block's direct children. Values nested under a
key, sibling sections and other dicts in the same file are not names.

```yaml
# catalog.yaml
verbs:
  handlers:
    search:
      summary: find things
    open:
      summary: open one
  steps:
    plan: {}
```

```python
# agent/handlers.py
HANDLERS: dict[str, Handler] = {
    "search": search,
    "open": open_,
}
```

Two rules, one each way, so a name on either side alone fails:

```json
{ "checks": { "pairs": { "rules": [
  { "name": "catalogued-handlers-exist",
    "a": { "files": ["catalog.yaml"], "within": ["^verbs:", "^\\s*handlers:"], "names": "^\\s*(\\w+):" },
    "b": { "files": ["agent/handlers.py"], "within": ["^HANDLERS\\b"], "names": "^\\s*\"(\\w+)\"\\s*:" },
    "because": "a catalogued handler the agent cannot call fails at run time" },
  { "name": "handlers-catalogued",
    "a": { "files": ["agent/handlers.py"], "within": ["^HANDLERS\\b"], "names": "^\\s*\"(\\w+)\"\\s*:" },
    "b": { "files": ["catalog.yaml"], "within": ["^verbs:", "^\\s*handlers:"], "names": "^\\s*(\\w+):" },
    "because": "a handler the catalogue does not list is one no agent is told of" }
] } } }
```

`within` reads indentation, not a grammar, so a dict or object written on one
line has no children to read; write the registry one entry per line. Blank
and comment lines (`#`, `//`) neither end a block nor count. A `within` that
matches nothing reads no names, so every name on the other side is unpaired
and the rule fails loudly rather than passing empty.

### Styles that take their values from tokens

`style-literals` counts the sizes, colours and z-index values typed by hand
into style objects, stylesheets (`.css` files and `<style>` blocks) and
[CSS in template strings](checks.md#css-in-template-strings). Its first run records the debt; from then on a change
may lower a file's count and never raise it, so new code takes its values
from the tokens and old code moves to them as it is touched. Tell it which
files define the tokens, since their literals are the scale itself, and
which values are no step on a scale:

```json
{ "checks": { "style-literals": {
  "tokens": ["src/theme/**"],
  "allow": ["0", "auto", "1px"],
  "sizes": ["padding*", "margin*", "gap", "fontSize", "lineHeight", "width", "height", "borderRadius"]
} } }
```

`sizes` and `allow` replace their defaults (`tidemark schema` shows them);
`percentages: false` counts `50%` too, and `ignore: ["colour"]` leaves a kind
out while the colour tokens do not exist yet. In a stylesheet, custom
properties are the tokens wherever they are defined, so `tokens` is only for a
file whose rules are the scale too. Hidden text's `1px` box and `-1px` margin
are counted unless `allow` holds them.

A finding names the token when the value equals one the repository defines, and
`var(--x)` that nothing defines is a finding too
([how each is decided](checks.md#tokens-in-style-literals)). If a package or a
host page supplies tokens, list them, so every other missing one is reported:
`"supplied": ["--theme-*"]`, or `[]` when nothing does. The check cannot see
the rendered page: a width that overflows at 320 px is a browser test's to find.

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
      - uses: actions/checkout@v5
      - uses: Oneirico/tidemark@vX.Y.Z    # v0.5.0 or later; needs no Node, no Rust
```

- **The runner**: Linux on x86_64 or aarch64 with glibc 2.39 or newer
  (Ubuntu 24.04), or Apple-silicon macOS from the release that carries its
  binary. On v0.6.0 or earlier, `ubuntu-latest` (x86_64) stops with "names no
  released binary": pin v0.7.0 or later. On `ubuntu-22.04`, add
  `source: true`, and the Action builds the binary from its own checkout.
- **The token.** The job's own `github.token` is enough: the Action downloads
  Tidemark's public release through the API with it, and still refuses the
  binary unless its SHA-256 is the one in `action.yml` at the tag. It needs
  nothing on your repository beyond what `actions/checkout` needs. Every
  input, and how the binary is verified: [the Action](action.md).
- **Pin a tag**, and let Dependabot move it (`package-ecosystem:
  github-actions`). Read the changelog's *Adopters must* before merging its PR.
- **SARIF** (`with: { sarif: true }`) puts findings inline on the pull request,
  but needs GitHub code scanning — on a private repository of yours, that
  means GitHub Advanced Security. Without it, the text output in the job log is the report.
- Add `tidemark check` to the local gate too (your `precommit:check` or
  equivalent), so the failure is found before the push.

## 5. Living with it

| Situation | Do |
|---|---|
| A PR fails with a new finding | Fix it. The message names the practice it breaks. |
| The finding is right but this line is the exception | `// tidemark: allow <check> <reason>` on the line or alone on the line above. The reason is required and will be read. |
| The finding is wrong | A Tidemark bug: open an issue. Waive with a reason that says "false positive, Oneirico/tidemark#N". |
| You cleaned something up | `tidemark baseline` lowers the mark — commit it with the cleanup. `check` reminds you when entries fell; in [strict mode](configuration.md#strict-mode) it fails until you do. |
| You renamed or moved a file, and its old debt comes back as new | `tidemark baseline` moves its mark to the new path — commit it with the rename: [below](#when-a-file-is-renamed). Not `--accept-new`, which would also record what is really new. |
| A deliberate, reviewed decision to take on new debt | `tidemark baseline --accept-new`. It shows in the baseline's diff; the reviewer decides. Never to get past red. |
| `.tidemark/baseline.json` conflicts when you merge the base branch | Take the base branch's file, then run `tidemark baseline`: [below](#when-the-baseline-conflicts). |
| A rule's waiver rate passes 10 % | The text report warns. That rule is probably wrong for you — tell us, and switch it off until it is fixed. |

**Once you are past adoption, turn on strict mode**: `"baseline": { "strict":
true }` in `.tidemark/config.json`. The ratchet holds the line only as tightly
as the last `tidemark baseline`; strict mode makes the cleanup's own pull
request lower the mark, instead of leaving the slack for the next change to
spend. Leave it off while the baseline is still moving every day, and turn it
on in a pull request of its own that runs `tidemark baseline` first.

### Moving to a new version

Nothing changes until you move a pin: the Action's tag, an install script's
`--version`, a pre-commit `rev`. The changelog's **Adopters must** says what
each version asks for. In this order no CI breaks on the way:

1. **Move every CI pin of the repository in one pull request.** The new version
   reads the baseline you have, in strict mode too. New checks and rules may
   report what was always there, and the pull request shows it before anyone
   else meets it.
2. **Settle the new findings in the same pull request**: fix them, waive one
   with its reason, or record the rest with the new version's
   `tidemark baseline --accept-new`. A new check can wait, with an end date:
   [report-only](configuration.md#report-only-checks). Keep the pins and
   the baseline together: an older version still finds what the new one no
   longer reports, and the rewritten baseline does not hold it, so it fails.
   Under `strict` it also fails on entries for rules it does not have.

   `--accept-new` refuses a few findings: a hidden character that changes how
   text displays, an MCP tool description that instructs the model, a leaked
   secret. `check` stays red until each is fixed or waived on its line. Where
   the character belongs, as in right-to-left translations in JSON, list the
   files under that check's `exclude`:

   ```json
   "checks": { "hidden-unicode": { "exclude": ["i18n/**"] } }
   ```
3. **Merge it, then move the local installs and pre-commit hooks at once.** Until
   then an old one may fail where CI passes: install the new version, and do
   not record what the old one found. An open branch gets the new pins and the
   new baseline together, when it takes in the base branch.
4. **When all have moved, switch the baseline's format if the version offers
   it.** After v0.10.0 that is one command, in a pull request of its own:

   ```bash
   tidemark baseline --measures
   ```

   It holds each of several functions of one name to its own size
   ([what an entry holds](configuration.md#what-an-entry-holds)). v0.10.0 and
   older refuse the file from then on (`unknown field`, exit 2). Without this
   step a baseline you already have stays as they read it, whatever rewrites
   it; one that has been switched stays switched.

**The way back.** Before step 4, put the old pin and the old baseline back:
revert the pull request. After it, revert the switch too, or take the field
out, which loses nothing an older version could read:

```bash
sed -E 's/, "ms": \[[0-9, ]+\]//' .tidemark/baseline.json > baseline.tmp && mv baseline.tmp .tidemark/baseline.json
```

### When a file is renamed

A finding is recorded for its file's path, so after a `git mv` all of the
file's debt looks new, and a test file's tests look gone. `tidemark check`
fails, names the rename and how many of the new findings are that debt.
`tidemark baseline` then moves the file's entries and floors to the new path
and names each move:

```text
tidemark: renamed src/old.ts -> src/new.ts: its mark moved with it (3 entries, 1 floor)
```

Commit the baseline with the rename. The mark does not rise: a moved entry
keeps the count and the sizes it had, and what the new file has beyond that is
new and not recorded. Debt `--accept-new` refuses to record (a hidden `bidi`
character) moves too, when the baseline already held it, and no more of it.

**What counts as a rename.** The old file is gone, and a file that was not
there before has the same content, or at least 75 % of it: the lines both
hold, by length, over the larger file. Lines of brackets, indentation and line
endings do not count. Below 20 lines that say something, only identical
content is a rename, as small files share most of their boilerplate. One file
moves to one file, the most alike first. So none of these is a rename:

- a copy, where the old file still exists;
- two files that swapped their contents, or a file moved over another one;
- a file split into parts, unless one part keeps 75 % of it: that part has the
  mark, and debt in the others is new.

**Where the old content comes from.** Git's objects, never a diff: `HEAD`
while the rename is not committed; after that, the newest of the last 20
commits of `.tidemark/baseline.json` that still had the old path. So a rename
can be committed first and the baseline moved later. Edits made between that
commit and now count against the 75 %: commit the moved baseline with the
rename, and edit after. Outside git, or when the clone does not hold that
commit, no rename is seen and old debt looks new, as it did before. CI's
default checkout has one commit, so `check` there may fail without naming the
rename; run it in a full clone, or set `fetch-depth: 0`.

**Findings about several files** follow a rename of any of them: a copied
function, an import cycle, and a finding that names another file (`shapes`,
`source-pins`, the `doc-*` checks). A renamed file's own relative imports
(`layers`, `deferred-imports`, `test-mocks`) are followed when the new folder
changes `../db/x` to `../../db/x`. These are not followed, and come back as
new:

- an entry of a file that was not renamed, for an import whose spelling
  changed because the file it imports was;
- an import that is no `./` or `../` path (Python's `..db`, Rust's `super::`)
  and is spelled anew after the move;
- an entry of an imported tool whose fingerprint holds the path;
- an entry keyed by a folder's name (`spec-folding`) when the folder is renamed.

**`check --base`** follows renames since that commit in the same way, once the
baseline file has: until `tidemark baseline` has moved the mark, both fail and
name the rename. **`merge-baseline`** knows nothing of renames and needs not
to: the branch that moved the mark removed the old entries and added the new
ones. Where the other branch added or raised an entry of the old path, run
`tidemark baseline` after the merge, as below.

### When the baseline conflicts

The baseline is written one entry per line, sorted, so two pull requests that
each lower the mark usually touch different lines and merge cleanly. They
conflict when both moved the same entry, or two neighbouring ones — an
everyday event once agents work on parallel branches. Never resolve that by
editing the JSON.

**The merge driver.** `tidemark merge-baseline` merges the three versions of
the file — the common ancestor, yours, theirs — entry by entry, without
scanning a half-merged tree. Wire it up once: commit the first line, and run
the second in each clone (and in CI, before any merge it does). `tidemark
init` prints both; it does not write git config itself.

```bash
echo '.tidemark/baseline.json merge=tidemark' >> .gitattributes
git config merge.tidemark.driver "tidemark merge-baseline %O %A %B"
```

Per entry it takes:

| The two branches | Result |
|---|---|
| one changed it, the other did not | that branch's value — a lowering, a removal, an `--accept-new` |
| both lowered it, or one removed it | the lower, and of listed measures (`ms`) the smaller at each place; removed if either removed it |
| both added it, alike | that entry; the one that lists its measures, where an older Tidemark wrote the other |
| both raised it (two `--accept-new`) to different values, or one raised what the other lowered | **a conflict** |

Floors run the other way: raised on both, the higher; a floor lowered on one
branch and moved on the other conflicts. The result is never weaker than
either branch. On a conflict the driver leaves conflict markers around the
entries it would not choose between — each side of a hunk reads as a valid
baseline — exits 1, and git reports the file as conflicted. That is two
reviewed decisions meeting; resolve it with the recipe below.

Where both branches lowered an entry, the merged code may hold fewer findings
than either: the driver says so. Run `tidemark baseline` after the merge to
lower the mark the rest of the way; in [strict mode](configuration.md#strict-mode)
`tidemark check` fails until you do.

**By hand.** Without the driver, or when it leaves a conflict, derive the
baseline again from the merged code:

```bash
git merge origin/main                        # or whatever your base branch is
git checkout --theirs .tidemark/baseline.json   # the base branch's mark
tidemark baseline                            # lowers it to what the merged code has left
git add .tidemark/baseline.json && git commit
```

Starting from the base branch's file is never weaker than what is already
merged, and `tidemark baseline` keeps every entry your branch lowered, because
the merged code has those fixes. What it does not keep is debt your branch
accepted with `--accept-new`: `tidemark check` then fails on it, and you run
`tidemark baseline --accept-new` again, in the same reviewed diff as before.
(In a rebase, `--ours` and `--theirs` swap: take the side that is the base
branch.)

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

An agent that enters a git worktree during a session is judged there: the tree
of the file it edited, or else of the folder it is in, when that is a worktree
of the project's repository. Anywhere else the project's directory is judged.

If Tidemark itself cannot run (a broken config, not a git repository), the
hook exits 1. Claude Code shows that to you, not to the agent, so the agent
is not stuck in a loop over something it cannot fix.

**The binary must be on the PATH where Claude Code runs.** The hooks name
`tidemark`, not a path, because a path is one machine's: whoever runs a
session in the repository installs the release (see the
[README](../README.md#install)) somewhere on their PATH, and a cloud or CI
session installs it in its setup (in Actions, the Action's `install: true`).
Without it each hook fails with the shell's "command not found", a
non-blocking error in Claude Code: you see it, the agent gets no feedback.
Commit `.claude/settings.json` so every session in the repository gets the
hooks.

### In other agents: Gemini CLI, Codex, Copilot

```bash
tidemark init --agent-hooks --agent gemini,codex,copilot
```

writes the same loop where each of those agents reads its hooks. As with
Claude Code, other hooks and settings are kept, and running it again changes
nothing. Each command carries `--agent <name>`, so the hook answers in that
agent's terms:

| Agent | File | After an edit | Before it stops | How it hears the findings |
|---|---|---|---|---|
| Gemini CLI | `.gemini/settings.json` | `AfterTool` on `write_file\|replace` | `AfterAgent` | Exit 2 with the findings on stderr. After an edit they stand in for the tool's result, so they begin "The edit was made". At the stop they become the next turn's prompt. `BeforeTool` on `write_file` runs `hook write` |
| Codex | `.codex/hooks.json` | `PostToolUse` on `apply_patch` | `Stop` | Exit 2 with the findings on stderr; a stop continues with them as the prompt. No `hook write`: a patch names no single file |
| GitHub Copilot | `.github/hooks/tidemark.json` | `postToolUse` on `edit\|create` | `agentStop` | JSON on stdout, because Copilot treats exit 2 as only a warning: `additionalContext` after an edit, `{"decision": "block", "reason": …}` at the stop. No `hook write`: Copilot does not document where a tool's arguments name the file |

Timeouts are written in each agent's unit: seconds for Codex and Copilot,
milliseconds for Gemini CLI. The rules from Claude Code still hold. A second
stop is let through. A Tidemark that cannot run exits 1, which every one of
these agents shows to you, not to the agent. The binary must be on the PATH.
Codex and Gemini CLI ask you to trust a project's hooks before running them,
and again after one changes. Copilot's cloud agent reads `.github/hooks/`
only from the default branch.

Cursor is not covered yet: its hook documentation could not be checked when
this was written.

### Any agent: the MCP server

`tidemark mcp` is a Model Context Protocol server over stdin and stdout. It
opens no port and reaches no network. An agent that speaks MCP starts it as
a local command, from the repository's root or with `--root <dir>`:

```json
{ "mcpServers": { "tidemark": { "command": "tidemark", "args": ["mcp"] } } }
```

| Tool | Arguments | Answers |
|---|---|---|
| `check` | `files` (paths from the root), or `base` (a commit), or neither; `format`: `text` or `json` | With `files`: those files and the checks that read one file at a time, against the baseline, like `check --changed`. Without: the full `check`, or `check --base` |
| `explain` | `check` (`size`, or a finding's `complexity/cyclomatic`), optionally `file` | What [`tidemark explain`](cli.md#explain-a-check) prints, and with `file`, what the check finds there now |

Findings above the mark come back as an ordinary result, and the report says
what to fix. A broken config is a result with `isError` set. A malformed
request gets a JSON-RPC error, and the server goes on reading. The server
only ever reads. MCP gives the agent a tool it may call. A hook runs whether
or not the agent calls anything, so use the hooks where an agent has them.

### In CI: the story and the feature

A pull request that is one story of a larger feature can be judged twice with
`--base`: against where it left main, and against the commit the feature
started from. Each run writes its result as JSON; what reads it (a tracker, a
dashboard, a comment on the pull request) is your CI's choice.

```bash
tidemark check --base "$(git merge-base origin/main HEAD)" --format json --output story.json
tidemark check --base "$FEATURE_BASE" --format json --output feature.json
```

`--base` reads the commits it compares, so check out with full history
(`fetch-depth: 0`).

What the JSON gives whatever reads it:

| Field | Is |
|---|---|
| `totals.new` | The findings above the mark: 0 is PASS |
| `summary` | One sentence of at most 500 characters: how many, and the worst by name (`complexity/cyclomatic whatsNext in server/…`) |
| `mark` | What the run was judged against: `{ "kind": "commit", "commit", "ref" }` |
| `hotspots` | With `--base`: the files changed in most commits since; with `--since 30d`, in that window of time (#72) — each with its size and complexity, for whoever plans the cleanup |
| `changeCoupling` | With `--since 30d`: the pairs of files that keep changing in the same commits, strongest first, and whether an import joins them ([the command line](cli.md#files-that-change-together)) |
| `inventory` | Every file the run read, by path: `path`, `language` (the pack that read it), `test`, and `codeLines` — non-blank lines with comments left out, the count `size` limits and `hotspots` report.; and `classes`, omitted when the file declares none: each class-like type in source order, as `name`, `kind`, `methods`, `codeLines` (of the declaration, and for Rust and Go of its methods in every `impl` or receiver in the file, each line once, so that it compares with a Python class's body) and `line` (1-based). `kind` is `record` (a dataclass, `NamedTuple`, `TypedDict` or pydantic model; a TypeScript interface or object type of fields only; a Julia struct; a Rust or Go struct without methods of its own), `exception` (a subclass of a built-in exception or `Error`, or of one the file declares; a Julia subtype of `Exception`), `interface` (`Protocol` or `ABC`, a TypeScript interface with methods, a Rust trait, a Go interface, a Julia `abstract type`), `enum`, or `class` for any other class — and for a Rust struct or union with a method in an inherent `impl` (`impl Foo { fn … }`) or a Go struct with a receiver method. Rust and Go have no mark like `@dataclass` that says a struct is only data, so its methods decide; a Rust trait impl (`Display`, `From`) describes how a value is used, not behaviour of its own, and leaves a record a record, while Go satisfies interfaces implicitly, so any method counts. Otherwise the kind is read from the declaration, never by resolving an import: a class derived from another module's exception is a `class`. `methods` counts the functions defined as the type's — across every `impl` or receiver in the file for Rust and Go — and the method signatures an interface, trait or abstract class declares; a Julia method belongs to its generic function, so a Julia type has none. Bash declares no classes. A file the walk skips or `exclude` names is not listed. Absent with `--changed`, which parses only the edited files |
| `testFollowsCode` | With `--base`: each test file whose assertion literals changed in ≥ 90 % of its subject's commits since (3 or more): `test`, `subject`, `commits`, `followed` |

The `Oneirico/tidemark` Action stays the repository's plain gate against its
committed baseline (section 4). This job adds the story and feature view
beside it.
