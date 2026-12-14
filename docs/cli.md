# The command line

`tidemark <command> [options]`. With no command, `check`.

## Commands

| Command | Does |
|---|---|
| `check` (default) | Fails (exit 1) on a finding that is new since the baseline, or a measured one (a file's length) that grew |
| `report` | Same run, never fails; new findings tagged |
| `baseline` | Lowers the mark to what is left. Shrink-only; `--accept-new` raises it, visibly, in the baseline's diff |
| `init` | Writes a starter `.tidemark/config.json` naming every check, records the first baseline, suggests your own domains. `--own-domain a.com,b.com`; `--force` to start over |
| `merge-baseline <ancestor> <ours> <theirs>` | git's merge driver for `.tidemark/baseline.json` (#90): merges the three versions entry by entry and writes the result over `<ours>`. Exit 1 leaves conflict markers where both sides moved an entry in ways that cannot both hold. `init` prints the two lines that wire it up: [adopting § When the baseline conflicts](adopting.md#when-the-baseline-conflicts) |
| `checks` | Lists the checks and the practice each serves ([the checks](checks.md)) |
| `hook edit` / `hook stop` / `hook write` | Claude Code's hooks: the changed files after each edit, the full check before the agent stops, and new Markdown outside `documents.homes` refused before it is written; exit 2 hands the findings to the agent. `init --agent-hooks` writes them into `.claude/settings.json`: [adopting §7](adopting.md#7-the-code-health-loop-an-agent-a-story-a-feature) |
| `schema` | Prints the config's JSON Schema (also at `schema/config.schema.json`) |
| `languages` | Prints which languages each check reads, from what it needs and what each pack offers (also in [checks](checks.md#languages)) |
| `impact --base <commit>` | The change map of one change, as `tidemark/impact@1` JSON: the test files that reach each changed file through imports, with the path, the changed source no test reaches, where the graph is blind, and the rules that matched. Report only, never exits 1: [the change map](impact.md) |
| `overview --rounds <name>=<ref>,<name>=<ref>[,…]` | Rounds of a repository side by side: each commit's tree, read from git's objects and measured by today's config — totals, findings per rule and per top-level directory, functions per complexity and parameter band, the most complex and widest functions and the classes with the most methods, and the files whose code lines or health moved most from the first round to the last. `--format text\|json\|html` (JSON is `tidemark/overview@1`; HTML is one self-contained page drawn from it, for a CI artifact), `--top N` (default 10), `--root`, `--output`. A ref that does not resolve, a round name given twice and fewer than two rounds are refused. Report only, never exits 1: [the overview](overview.md) |
| `mutate` | Plants a bug under each test that pins source text, runs that test file alone in a throwaway copy, and ratchets the survivors. Runs your own test commands, on a schedule: [mutate](mutate.md) |

The fleet sweep — every repository a GitHub App can see, read-only, one JSON
report each — is not a command of the binary but a script around it in this
repository, `node src/sweep/main.mjs --org <org>`: [sweep](sweep.md).

## Options

`--root <dir>` · `--format text|json|sarif|markdown` · `--output <file>` · `--only <id,id>` ·
`--import <tool.sarif>` (repeatable) — another tool's findings, ratcheted the
same way ([wrapped tools](wrapped-tools.md)) · `--strict` (`check`) — fail
while an entry that fell is still recorded at its old value, as
[`baseline.strict`](configuration.md#strict-mode) does.

`--format markdown` is for a CI job's step summary: the new findings as a
table (check, file, what to do), the counts, and the baseline entries that
fell; a clean run is one line. Text quoted from the scanned source is
escaped so it cannot break the table or add markup. The Action appends it to
`$GITHUB_STEP_SUMMARY` by default ([the Action](action.md#the-step-summary)).

## A feature, or an agent while it edits

| Option (`check`, `report`) | Judges |
|---|---|
| `--base <commit>` | Against the mark *as it stood at that commit* — Tidemark's findings on that tree, by today's config — not the baseline file. Catches what a feature adds a little per story: a file growing into a God Class, a copied helper, a new cycle. Imported tools are judged against the baseline file as committed then. `report` and the JSON also list the **hotspots**: the files changed in most commits since, with their size and complexity, and the **tests that follow the code**: assertion literals rewritten with nearly every change to their subject |
| `--since <window>` (`report` only) | Nothing: ranks the **hotspots** by the commits in a window of time instead of since `--base` — `30d`, `12w`, or a date (`2026-01-31`, from its first second, UTC). The window ends at HEAD's commit and is counted back from its committer time, so the same commit ranks the same on any machine, any day; a commit is in it when its committer time is the window's first second or later. With `--base` too, `--base` judges the findings and `--since` ranks the hotspots. `check --since` and `baseline --since` are refused: a window has no old tree to judge against. A window that is none of these (`30`, `30x`), or a date after HEAD's commit, is refused with exit 2. The JSON adds `"hotspotsWindow": { "since": "30d", "from": "2025-10-09T00:00:00Z" }` |
| `--changed` | Only the files that differ from `HEAD` (or from `--base`), tracked or new, with the checks that read one file at a time — fast enough for an edit hook. Short text: one line per thing to fix |

Both read the repository's history with git's object reads only (nothing in
the working tree is diffed, so no filter or hook of the repository runs) and
judge only what git tracks or would track: an ignored build output is not in
any commit. The JSON says what was judged against: `"mark": { "kind": "commit", "commit", "ref" }`
or `{ "kind": "baseline", "path" }`.

How the three points of feedback fit together — after each edit, before an
agent stops, on the pull request: [adopting §7](adopting.md#7-the-code-health-loop-an-agent-a-story-a-feature).

## Exit codes

`0` clean · `1` above the mark, or in strict mode a mark not lowered · `2` usage or config error. `impact` and `overview` never exit 1; `merge-baseline` exits 1 when it leaves a conflict.
