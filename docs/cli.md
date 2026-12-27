# The command line

`tidemark <command> [options]`. With no command, `check`.

`--help` or `-h`, alone or after a command, prints the usage and exits 0; a
command with a usage of its own (`explain`, `mutate`, `impact`, `overview`,
`hook`, `merge-baseline`, `mcp`) prints that one. `--version`, `-V` and
`version` print the version. An unknown command or option exits 2 and names
the nearest real one, when one is near enough; `hook` exits 1 there, because
an agent takes its exit 2 for findings.

## Commands

| Command | Does |
|---|---|
| `check` (default) | Fails (exit 1) on a finding that is new since the baseline, or a measured one (a file's length) that grew |
| `report` | Same run, never fails; new findings tagged |
| `baseline` | Lowers the mark to what is left. Shrink-only; a renamed file's mark [moves with it](adopting.md#when-a-file-is-renamed), and each move is named; `--accept-new` raises it, visibly, in the baseline's diff; `--measures` holds each function of one name to its own size, in a format v0.10.0 cannot read: [when to](adopting.md#moving-to-a-new-version) |
| `init` | Writes a starter `.tidemark/config.json` naming every check, records the first baseline, suggests your own domains. `--own-domain a.com,b.com`; `--force` to start over |
| `merge-baseline <ancestor> <ours> <theirs>` | git's merge driver for `.tidemark/baseline.json` (#90): merges the three versions entry by entry and writes the result over `<ours>`. Exit 1 leaves conflict markers where both sides moved an entry in ways that cannot both hold. `init` prints the two lines that wire it up: [adopting § When the baseline conflicts](adopting.md#when-the-baseline-conflicts) |
| `checks` | Lists the checks and the practice each serves ([the checks](checks.md)) |
| `explain <check>` | What one check finds, the languages it reads, its settings with their defaults, how to waive a finding, and whether `--accept-new` may record one: [below](#explain-a-check) |
| `hook edit` / `hook stop` / `hook write` | Claude Code's hooks: the changed files after each edit, the full check before the agent stops, and new Markdown outside `documents.homes` refused before it is written; exit 2 hands the findings to the agent. `init --agent-hooks` writes them into `.claude/settings.json`: [adopting §7](adopting.md#7-the-code-health-loop-an-agent-a-story-a-feature) |
| `schema` | Prints the config's JSON Schema (also at `schema/config.schema.json`) |
| `languages` | Prints which languages each check reads, from what it needs and what each pack offers (also in [checks](checks.md#languages)) |
| `impact --base <commit>` | The change map of one change, as `tidemark/impact@1` JSON: the test files that reach each changed file through imports, with the path, the changed source no test reaches, where the graph is blind, the rules that matched, and how much code depends on the change, with a tier. Report only, never exits 1: [the change map](impact.md) |
| `overview --rounds <name>=<ref>,<name>=<ref>[,…]` | Rounds of a repository side by side: each commit's tree, read from git's objects and measured by today's config — totals, findings per rule and per top-level directory, functions per complexity and parameter band, the most complex and widest functions and the classes with the most methods, and the files whose code lines or health moved most from the first round to the last. `--format text\|json\|html` (JSON is `tidemark/overview@1`; HTML is one self-contained page drawn from it, for a CI artifact), `--top N` (default 10), `--root`, `--output`. A ref that does not resolve, a round name given twice and fewer than two rounds are refused. Report only, never exits 1: [the overview](overview.md) |
| `mutate` | Plants a bug under each test that pins source text, runs that test file alone in a throwaway copy, and ratchets the survivors. Runs your own test commands, on a schedule: [mutate](mutate.md) |

The fleet sweep — every repository a GitHub App can see, read-only, one JSON
report each — is not a command of the binary but a script around it in this
repository, `node src/sweep/main.mjs --org <org>`: [sweep](sweep.md).

### Explain a check

`tidemark explain <check>` takes an id that `tidemark checks` lists, or a
finding's `check/rule`:

```text
$ tidemark explain size/function
size — Modules and functions stay small
Files over the line limit, and functions over the function limit, in every language Tidemark reads. Growth of an over-limit one fails.

Reads: javascript, python, julia, shell, rust, go.

Settings, under `checks.size` in .tidemark/config.json:
  maxFileLines (whole number, at least 1): Code lines a file may have (default 400).
  maxFunctionLines (whole number, at least 1): Code lines a function may have (default 80).
  …
```

It also answers for the findings that come from no check in that list:
`coverage`, `mutation`, `waivers`, and `sarif:<tool>` for an imported tool,
whose rules only that tool's documentation explains. It says what the binary
holds and reads no repository, so the defaults are Tidemark's, not what your
config sets; a setting whose default the config's schema does not state is
shown without one. The rule after the `/` is not checked. Text only: the
settings as JSON are in `tidemark schema`, and an agent can ask the same of
[the MCP server](adopting.md#any-agent-the-mcp-server).

## Options

`--root <dir>` · `--format text|json|sarif|markdown` · `--output <file>` · `--only <id,id>` ·
`--import <tool.sarif>` (repeatable) — another tool's findings, ratcheted the
same way ([wrapped tools](wrapped-tools.md)) · `--strict` (`check`) — fail
while an entry that fell is still recorded at its old value, as
[`baseline.strict`](configuration.md#strict-mode) does.

`--format json` says what made it (#194), for a program that keeps the report
as a fact:

```json
{
  "tool": "tidemark",
  "format": "tidemark/report@1",
  "tidemark": "0.11.0",
  "root": ".",
  "commit": "3f1c…",
```

| Field | Says |
|---|---|
| `format` | The name and version of the report's shape. A field added keeps the number; one removed, renamed or given another meaning raises it |
| `tidemark` | The version of the binary that wrote it |
| `root` | The root's path inside its repository: `.` at its top, `packages/api` below it, and `.` outside a repository. Never a path on the machine; a finding's `file` is relative to the `--root` you gave |
| `commit` | `HEAD`'s full id. Absent outside a git repository and before its first commit. The files read are the working tree's: for a fact about that commit, run on a clean checkout of it |
| `checks` | The counts per check that ran, by severity. An imported tool is there as `sarif:<tool>` even with no results, and absent when it was not imported: [ran and clean, or not run](wrapped-tools.md#a-tool-that-ran-and-found-nothing) |

The report holds no time and no path of the machine, so two checkouts of one
commit, with the same imported files, give the same bytes.

`--format markdown` is for a CI job's step summary: the new findings as a
table (check, file, what to do), the counts, and the baseline entries that
fell; a clean run is one line. Text quoted from the scanned source is
escaped so it cannot break the table or add markup. The Action appends it to
`$GITHUB_STEP_SUMMARY` by default ([the Action](action.md#the-step-summary)).

## A feature, or an agent while it edits

| Option (`check`, `report`) | Judges |
|---|---|
| `--base <commit>` | Against the mark *as it stood at that commit* — Tidemark's findings on that tree, by today's config — not the baseline file. Catches what a feature adds a little per story: a file growing into a God Class, a copied helper, a new cycle. Imported tools are judged against the baseline file as committed then. `report` and the JSON also list the **hotspots**: the files changed in most commits since, with their size and complexity, and the **tests that follow the code**: assertion literals rewritten with nearly every change to their subject |
| `--since <window>` (`report` only) | Nothing: ranks the **hotspots** by the commits in a window of time instead of since `--base` — `30d`, `12w`, or a date (`2026-01-31`, from its first second, UTC). The window ends at HEAD's commit and is counted back from its committer time, so the same commit ranks the same on any machine, any day; a commit is in it when its committer time is the window's first second or later. With `--base` too, `--base` judges the findings and `--since` ranks the hotspots. `check --since` and `baseline --since` are refused: a window has no old tree to judge against. A window that is none of these (`30`, `30x`), or a date after HEAD's commit, is refused with exit 2. The JSON adds `"hotspotsWindow": { "since": "30d", "from": "2025-10-09T00:00:00Z" }`. From the same commits it lists the [files that change together](#files-that-change-together) |
| `--changed` | Only the files that differ from `HEAD` (or from `--base`), tracked or new, with the checks that read one file at a time — fast enough for an edit hook. Short text: one line per thing to fix |

Both read the repository's history with git's object reads only (nothing in
the working tree is diffed, so no filter or hook of the repository runs) and
judge only what git tracks or would track: an ignored build output is not in
any commit. The JSON says what was judged against: `"mark": { "kind": "commit", "commit", "ref" }`
or `{ "kind": "baseline", "path" }`.

The JSON lists the entries that fell as `"baselineFellEntries"`, each
`{ "key", "was", "now" }`, both sides `{ "n", "m", "ms" }` as
[the baseline holds them](configuration.md#what-an-entry-holds): `m` only for a
measured key, `ms` only when its measures differ, `now` with `n` 0 when the
entry is gone.

When renames are behind new findings, the JSON of `check` and `report` adds
`"renames": { "pending", "explained", "followed" }`: the renames the baseline
has not followed yet (`{ "from", "to", "entries", "floors" }`), how many of the
new findings are their recorded debt, and, with `--base`, the renames since
that commit whose mark was read under the new path. The findings themselves
stay `new` in every format until `tidemark baseline` moves the mark.

### Files that change together

`report --since <window>` also lists pairs of files that keep changing in the
same commits, in text, Markdown and JSON. Two files that change together with
no import between them share something the code does not say: a copied rule, a
format, a list kept in step by hand. The pairs are for a person to read. They
are no finding: `check` does not know of them, no baseline holds them, and
they change no exit code.

```text
files that change together in 90d (since 2026-09-25T12:34:35Z) — 257 commits counted, 4 of more than 50 files left out; a pair has 4 commits or more, 50 % or more of each file's; report only
  no import between them
     4+ commits        57 %+  any two of 4: src/lang/javascript/testing.rs · src/lang/python/testing.rs · src/lang/julia/testing.rs · src/lang/rust/testing.rs
      4 commits   67 %  57 %  src/lang/javascript/text.rs · src/lang/python/text.rs
  joined only through a third file
      6 commits  100 % 100 %  src/checks/calls.rs · src/checks/layers.rs  (through src/checks/mod.rs)
  import not known: Tidemark does not follow the imports of one of them, or cannot tell
      6 commits   75 %  75 %  .github/workflows/release-build.yml · scripts/release-cut.mjs
  27 pairs that an import joins are listed only in `--format json`
```

The two shares are of each file's own commits: 67 % of the commits that
changed `javascript/text.rs` changed `python/text.rs` too. A row of three
files or more says what holds of any two of them: they share 4 commits or
more, and no share is under 57 %.

**What is a pair.** 4 commits or more changed both files, and those are 50 %
or more of the commits of *each*: a file that changes with everything (a
router, a list of modules) is coupled to nothing in particular. The strongest
is first: the commits together times the lower share.

**What is a row.** In text and Markdown, files that all change with one
another are one row. Every two of them are a pair of the same kind: a chain
(`a` with `b`, `b` with `c`, but not `a` with `c`) stays two rows. The
strongest pair in no row yet starts one, and each file that is a pair with
every file already in the row joins it, the first file's strongest partner
first. Two groups that overlap are a row each, so a pair can be in both. Ten
rows of each kind are shown, with six files named in each, and how many more
there are; the JSON's `pairs` has every pair, and no groups.

The limits were chosen by reading the pairs of eight real histories (135 to
4,700 commits in 90 days). At 3 commits most of what is added is one feature
built in three steps; at 5 many of the copies kept in two languages are gone.
A limit of 30 files a commit loses the lists kept in three languages, which
change with their tests and documents; at 100, sweeps through every screen
come in. Expect a little over half of the rows with no import to be worth
knowing: most of the rest are parts of one feature that were built together.

**What is not counted.**

- A commit that touched more than 50 files under the root (a format, a
  rename, a release) says nothing of any two of them. The report says how many
  were left out. On the histories this was tried on they are at most 5 % of the
  commits. A move is two files, the old path and the new.
- A merge: it repeats its parents' changes.
- A move and a change of mode: the file's bytes are as they were. Git records
  no rename, so a moved file's commits are counted from its new path on: too
  few, never too many. One moved and edited in the same commit counts as
  changed in it.
- Test files (`tests` and `impact.tests`), which change with what they test;
  Markdown; lockfiles, package manifests and changelogs; snapshots, minified
  files and files whose name or first lines say they are generated;
  `.tidemark/`; files `exclude` names, and files no longer there.
- A shallow clone. Its oldest commits look as if they added every file, so
  nothing is counted and the report says so (`notCounted` in the JSON): check
  out with `fetch-depth: 0`.

**What the link says.** The imports are the [change map](impact.md)'s, over
the files the run reads.

| `link` | Means |
|---|---|
| `none` | Both files' imports are followed, and neither reaches the other directly or through one file. Two languages that cannot import each other are `none`: that is known |
| `indirect` | One imports the other `through` one file between them. Shown apart, not taken for an explanation: the file between is often a hub that imports everything, and a longer chain links nearly any two files. Two files that import the same third file are `none` |
| `import` | One imports the other, or declares it (Rust's `mod x;`), or both are files of one Go package. The code says so already, so the text only counts them |
| `unknown` | Tidemark cannot say: no language pack reads one of the files (YAML, SQL, CSS), or an import names the other file's module and could not be followed |

A link that is no import, such as a `<script>` tag, a module loaded by its
path or an HTTP call, is `none`.

```json
"changeCoupling": {
  "commits": 256, "sweeps": 4, "maxFiles": 50, "minCommits": 4, "minShare": 0.5,
  "pairs": [{
    "commits": 6,
    "files": [{ "file": "src/lang/javascript/testing.rs", "commits": 7, "share": 0.86 },
              { "file": "src/lang/python/testing.rs", "commits": 6, "share": 1.0 }],
    "link": "none"
  }]
}
```

`commits` and each file's `commits` are of those counted. With `--changed`,
which parses only the edited files, there is no `changeCoupling`.

How the three points of feedback fit together — after each edit, before an
agent stops, on the pull request: [adopting §7](adopting.md#7-the-code-health-loop-an-agent-a-story-a-feature).

## Exit codes

`0` clean · `1` above the mark, or in strict mode a mark not lowered · `2` usage or config error. `impact` and `overview` never exit 1; `merge-baseline` exits 1 when it leaves a conflict.
