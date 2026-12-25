# The overview — `tidemark/overview@1`

A repository paying down its debt in rounds wants each round's numbers side
by side: which rules, which modules, which files and which functions moved
(#73). `tidemark overview` draws them from the same run the gate makes, so
they cannot drift from what the gate counts. It is **report-only**: it adds
no finding, writes no baseline and never exits 1.

```
tidemark overview --rounds initial=v1.0.0,round1=v1.1.0,round2=HEAD --format json
```

Each `<name>=<ref>` is a round: a name of your choosing and anything git
resolves to a commit (a tag, a branch, a commit id, `HEAD~3`). Each round's
tree is read from git's objects — never checked out — and run in memory by
**today's** `.tidemark/config.json`, as `--base` reads an old tree, so every
round is measured by the same rules and limits. The working tree's edits are
in no round. Waivers are the tree's own: a finding waived in a round's tree
is not counted in that round.

Refused, with exit 2 and a message: a ref that does not resolve (the message
names the round), a round name given twice, an item that is not
`<name>=<ref>`, and fewer than two rounds.

| Option | |
|---|---|
| `--rounds <name>=<ref>,…` | Two or more, in the order to show them. The first is *before* and the last *after* for `files` |
| `--format text\|json\|html` | `text` (default) is a short summary; `json` is the format below; `html` is [one page](#the-page) drawn from it |
| `--top N` | How many rows each ranked list holds at most; default 10 |
| `--root <dir>`, `--output <file>` | As for `report` |

## The format

The JSON is the whole overview, nothing derived elsewhere: a page or
dashboard draws it as it is. The same commits and config give the same
bytes — no time, no absolute path. Changing a field's meaning, a band, or an
order bumps the version and goes in the changelog, as the health model
does; adding a field does not.

### Top level

| Field | |
|---|---|
| `format` | `"tidemark/overview@1"` |
| `tidemark` | The binary's version |
| `healthModel` | The [health model](health.md#versions) every round's `health` is scored by, e.g. `"tidemark/health@2"`. One binary scores every round, so rounds within one overview always compare; compare `health` across two overviews only when this matches |
| `top` | `--top` |
| `rounds` | One [round](#a-round) per `--rounds` item, in the order given |
| `files` | [The files that moved most](#files), first round to last |

### A round

| Field | |
|---|---|
| `name` | As given |
| `ref` | As given |
| `commit` | The full commit id it resolved to |
| `totals` | [Totals](#totals) |
| `findings` | [Findings](#findings) |
| `complexity` | Functions per [complexity band](#bands) |
| `parameters` | Functions per [parameter band](#bands) |
| `mostComplex` | The `top` [functions](#a-function) with the highest cyclomatic complexity; ties by more code lines, then file, then key |
| `widest` | The `top` [functions](#a-function) with the most parameters; ties by higher complexity, then file, then key |
| `largestClasses` | The `top` [classes](#a-class) with the most methods; ties by more code lines, then file, then name |
| `gate` | [How the gate was used](#the-gate) in that round |

### Totals

| Field | |
|---|---|
| `files` | Every file a language pack read, test files included: the JSON report's `inventory` (#70) |
| `testFiles` | Those that are tests (`tests` in the config) |
| `codeLines` | Their code lines — non-blank, comments blanked, what `size` counts — test files included |
| `testCodeLines` | The test files' share of `codeLines` |
| `functions` | Every function the [health score](health.md) measured |
| `methods` | Those with an `owner` (#69): a class's, `impl`'s or receiver's |
| `classes` | The classes the JSON report's `inventory` lists (#71), counted by kind, every kind present: `record`, `exception`, `interface`, `enum`, `class`. Each kind is defined with the [`inventory`](adopting.md) field; a kind is read from the declaration, never by resolving an import — but in Rust and Go, where nothing marks a struct as only data, a struct's methods decide between `record` and `class` (#81) |
| `health` | The repository's line-weighted mean health, as `healthModel` gives it; `null` when no function was measured |

### Findings

Every finding of the round's run, as `report` lists them (a waived finding
is not one). No baseline is read: an overview compares rounds, not a mark.

| Field | |
|---|---|
| `total` | How many |
| `byRule` | `check/rule` (SARIF's `ruleId`) → how many; a rule with none is absent |
| `byDirectory` | The path's first segment → how many; `.` for a file at the root of the repository; a directory with none is absent |

### The gate

A ratchet is only as good as how often it is honoured (#97). `gate` says
how it was used, from what the round's tree commits — its waivers and its
`.tidemark/baseline.json` — so no CI history is needed.

**Not counted:** whether `main` ever went red, or how often a pull request
was. That is CI history, which Tidemark does not read. Nor who accepted
debt or why: the baseline's diff in the pull request that moved it says so.

| Field | |
|---|---|
| `waived` | Findings waived in the round's tree, every rule together |
| `waiversByRule` | `check/rule` → `{ "findings", "waived", "waiverRate" }` for each rule with at least one waiver: findings left, findings waived, and waived over the two together, to three places. As `report --format json`'s `rules`. Past ~10 %, the rule is likely wrong ([ADR-0001](arch/adr-0001-tidemark.md) §5) |
| `baseline` | The round's committed baseline, below; `null` when the tree has none, or one this Tidemark cannot read (an older version) |

`baseline`:

| Field | |
|---|---|
| `entries` | Keys recorded |
| `findings` | Every entry's count together |
| `floors` | Floors recorded |
| `sincePrevious` | Against the round before in `--rounds`, below; `null` for the first round, or when either round's `baseline` is `null` |

`sincePrevious`, entry by entry, key by key:

| Field | |
|---|---|
| `added` | Keys new since the round before: debt accepted for something new |
| `raised` | Keys whose count or a measure rose: debt accepted with `--accept-new` |
| `lowered` | Keys whose count or a measure fell, none rising: debt paid. An entry that only gained `ms` is not counted |
| `removed` | Keys gone: debt paid — or the file renamed, which is a key removed and one added |
| `floorsLowered` | Floors in both rounds that fell: accepted, as raising the mark is. A floor gone with its file is not counted |
| `accepted` | The added and raised entries, `{ "key", "before", "after" }`, each side `{ "n", "m", "ms" }` ([what they are](configuration.md#what-an-entry-holds); `m` only for a measured key, `ms` only when its measures differ), `before` `null` for an added key; the largest rise in count first, then key; cut to `top` |

A baseline recorded again from nothing, or after a key's shape changed
(a `BASELINE_VERSION` bump), shows as many keys removed and added: read the
changelog for the version the round moved to.

### Bands

Fixed by the format, not taken from the config, so rounds and repositories
compare. Each band is `{ "from", "to", "functions" }`, both ends inclusive;
`to` is `null` for the open top band. Every band is present, with
`functions: 0` when empty.

| | Bands |
|---|---|
| `complexity` (cyclomatic, as `complexity` measures it) | 1–5, 6–10, 11–15, 16–25, 26 and over |
| `parameters` (not `self`/`cls`) | 0–2, 3–5, 6–8, 9 and over |

### A function

| Field | |
|---|---|
| `file` | Repository-relative path |
| `key` | Its health entry's key: the name (Rust `Type::name`, Go `Type.Name`) |
| `owner` | The class, `impl` or receiver it is a method of; absent for a free function |
| `line` | Where it starts in that round's tree |
| `complexity`, `params`, `lines` | Its measures: cyclomatic complexity, parameters, code lines |
| `score` | Its health score, 1–10 |

A function that moved between files is listed in each round under the file
it is in then; the overview does not pair functions across rounds.

### A class

| Field | |
|---|---|
| `file`, `name`, `line` | Where it is |
| `kind` | As in `totals.classes` |
| `methods` | How many methods it defines; for Rust and Go, across every `impl` or receiver in its file |
| `codeLines` | Its declaration's code lines, and for Rust and Go those of its methods in every `impl` or receiver in its file, each line once — as a Python class's body holds its methods |

### Files

The first round against the last. A file is listed when its code lines or its
health moved; each list is cut to `top`.

| Field | |
|---|---|
| `from`, `to` | The first round's name and the last's |
| `lines` | The files whose code lines moved most, either way, largest move first; ties by path |
| `health` | The files whose mean health moved most, either way, largest move first; ties by path. Only files with a health in both rounds |

Each entry:

| Field | |
|---|---|
| `path` | Repository-relative |
| `before`, `after` | The file in the first and the last round, or `null` when it is not in that round (added, deleted or renamed): `{ "codeLines", "functions", "findings", "health" }`, `health` `null` when the file has no measured function |
| `codeLines` | After minus before; a missing side counts as 0 |
| `health` | After minus before, to two places; `null` unless both sides have one |

A renamed file is two entries: one with `after: null`, one with
`before: null`.

## The page

```
tidemark overview --rounds initial=v1.0.0,round1=v1.1.0,round2=HEAD --format html --output overview.html
```

One self-contained HTML file, for a person and for CI to keep as an
artifact (`actions/upload-artifact`, say): Tidemark hosts nothing. It is drawn
from the same `tidemark/overview@1` value the JSON writes, never recomputed:
**every number on the page is one the JSON holds**, written as the JSON
writes it, and a JSON `null` is a dash, never 0. Nothing on it is worked out
for the page — no share, no axis tick, no sum of kinds. A test pins this.

It shows the rounds and their commits; the totals, as small bar charts (code
lines, functions, findings, mean health) and a table; how the gate was used,
its findings waived and entries raised charted beside mean health, a table
of the rest, the waivers by rule and each round's accepted entries; findings per rule and
per top-level directory; functions per band, as one stacked bar per round
and a table; each round's ranked functions and classes, folded; and the
files that moved most, first round to last. Every chart's numbers are also
in a table beside it.

What it promises, so it opens from disk and from an artifact alike:

- **Nothing to fetch or run.** Inline CSS and inline SVG; no script, font,
  image, stylesheet or link to load, and nothing needs JavaScript (the folded
  sections are `<details>`). A `Content-Security-Policy` of
  `default-src 'none'; style-src 'unsafe-inline'` stops anything else even
  if it got in.
- **Every string from the scanned repository is escaped** — a path, a
  function or class name, a rule, a directory, a round's name and ref — in
  text and attribute contexts alike (`&`, `<`, `>`, `"`, `'`). An artifact
  page must not run what a file name holds.
- **The same overview gives the same bytes**: no time, no absolute path.
- Light and dark follow the reader's system setting.

The page's layout is not a format: a program reads the JSON.

## The text summary

A few lines a person reads at a terminal: the totals with one column per
round (with `waived`, and `entries raised` — added and raised since the round
before), the two band tables, and the files whose code lines moved most. Its
shape is not a format; read the JSON for anything a program uses.
