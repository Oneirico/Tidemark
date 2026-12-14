# The health score — `tidemark/health@2`

One number per function, from 1.0 (worst) to 10.0, that says how healthy the
function is overall and why (#59). It is **open and deterministic**: the
formula is on this page, it reads only what `complexity`, `size` and
`duplication` already measure, and the same code always scores the same. It is **report-only**: it
adds no finding, no baseline entry and no gate — except the opt-in gate on
a file's fall since `--base`, below. The ratchet stays on the findings; a
function over a limit is already a `complexity`, `size` or `duplication`
finding.

Who reads it: an agent or a reviewer deciding what to refactor first, a tool
that bands its results by health, and the scorecard (#29) that
wants one number per repository.

## The measures

Per function, in every language whose pack has `health` (TS/JS, Python,
Julia, Rust), measured as `complexity` measures them — a nested function on its
own, its body blanked out of the one around it:

| Rule | Measure | Limit (setting, default) | Weight |
|---|---|---|---|
| `cyclomatic` | 1 + decision points | `complexity.maxComplexity`, 15 | 2 |
| `nesting` | deepest nested control block | `complexity.maxNesting`, 4 | 2 |
| `bumpy-road` | top-level statements nesting `bumpDepth` deep | `complexity.maxBumps`, 1 | 1.5 |
| `function` | code lines (non-blank, non-comment) | `size.maxFunctionLines`, 80 | 1.5 |
| `parameters` | parameters (not `self`/`cls`) | `complexity.maxParameters`, 5 | 1 |
| `conditional` | boolean operators in the worst `if`/`while` condition | `complexity.maxConditionOperators`, 2 | 1 |
| `duplication` | percent of its body a copy shares, when `duplication` reports it a side of one | `duplication.minShare`, 80 | 1.5 |

The limits are the repository's own, from `.tidemark/config.json`: a
repository that relaxes a limit relaxes its score too. A check that is off
(`"size": false`) deducts nothing for its rules. Cyclomatic complexity and
nesting weigh most because they are what makes a function hard to read; a
long parameter list or one dense condition is cheaper to fix.

### Duplication (since `@2`)

A function is a copy when the [`duplication`](checks.md) check reports it
as one side of a pair: its body has at least `minTokens` tokens (50) and
the pair holds `minShare` percent (80) of the smaller body's runs of tokens
in common. Its measure is that share, the largest when it is in more than
one pair, and **both** sides lose it: a fix that reaches one copy leaves the
bug in the other, whichever the finding is filed on. A repeat too small for
the check to report — under `minTokens`, or sharing less than `minShare` —
measures 0 and costs nothing, so the score never counts a copy the findings
do not.

Unlike the other rules, a copy counts **from** its limit, not past it: the
limit is the least the check reports, not the most it allows. A copy at
exactly 80 % costs 1.5 (score 8.5); a whole copy, 100 %, costs 1.98 (8.0).
The share cannot pass 100, so on its own a copy never takes a function
below 8.

Why 1.5, as length weighs: a copy does not make the function itself harder
to read, so it weighs less than complexity and nesting; but it is a
standing chance that a fix lands in one place only, and agents add more of
it than of anything else, so it weighs more than a long parameter list.
Extracting the shared body is mechanical, like splitting a long function.

`duplication` reads every file, so it does not run with `--changed` or
`--only` without it, and then deducts nothing: the `measures` say
`duplicated: 0`. With `--base` both trees run alike, so a fall is still
measured like for like. A test file and a test function are not read by
`duplication`, so they never lose health for a copy.

## The formula

For each rule whose measure is **over** its limit:

```
points = weight × (1 + log2(measure / limit))
```

```
score = max(1, 10 − Σ points)      rounded to one decimal
```

- A function under (or at) every limit scores **10** — except
  `duplication`, which counts at its limit (above).
- The first step over a limit costs about the rule's weight; each doubling
  past it costs the weight again. Cyclomatic complexity 21 against 15 costs
  2.97 (score 7.0); 30 costs 4 (6.0); 116 costs 7.9 (2.1) on its own, and
  any second breach takes it to the floor.
- The score floors at **1**.
- It is **monotonic**: every term grows with its measure, so a worse measure
  never raises the score (a property test holds the model to it).

## Explained

Each score lists its deductions, so the reader sees why it is 6.4 and what
would raise it. `points` are rounded to two decimals, so they add up to
`10 − score` within rounding (except at the floor).

## Per file, per repository

- Per file: `min`, the lowest function score, and `mean`, the mean of its
  functions' scores weighted by their code lines (an empty body counts as 1).
  A nested function is its own entry and its lines also count in the one
  around it.
- Per repository: the same weighted `mean` over every function, for the
  scorecard.

Functions are keyed by name, like the findings, never by line: moving a
function leaves its key and score unchanged. `line` is there for navigation
only.

`owner` names what a method belongs to: its Python or JavaScript/TypeScript
`class`, the name an object literal holding it is bound to (`const store =
{ get() {} }`), its Rust `impl` type (`impl Trait for Type` is `Type`; a
trait's default method, the trait) or its Go receiver (`func (s *Store[K])`
is `Store`). It sits beside the key, never in it, so `Handler.setup` and
`Client.setup` in one file are told apart without changing any key — Rust
and Go keep writing the type into the name, as they always have. A free
function, a function nested in a method, one assigned to a class from
outside it (`Store.load = function () {}`), and every Julia and Bash
function have none, and the field is left out. It is not scored.

## Where it appears

`tidemark report --format json` carries a `health` object when `complexity`
ran (test files are scored only with `complexity.tests`):

```json
"health": {
  "model": "tidemark/health@2",
  "limits": { "cyclomatic": 15, "nesting": 4, "bumpy-road": 1, "function": 80, "parameters": 5, "conditional": 2, "duplication": 80 },
  "mean": 8.95,
  "functions": 7576,
  "files": [
    { "file": "src/workflow/validate.ts", "min": 1, "mean": 2.03, "functions": [
      { "key": "flowProblems", "line": 37, "lines": 94, "score": 1,
        "deductions": [
          { "rule": "cyclomatic", "measure": 114, "limit": 15, "points": 7.85 },
          { "rule": "bumpy-road", "measure": 2, "limit": 1, "points": 3 },
          { "rule": "function", "measure": 94, "limit": 80, "points": 1.85 },
          { "rule": "conditional", "measure": 3, "limit": 2, "points": 1.58 }
        ],
        "measures": { "complexity": 114, "nesting": 3, "bumps": 2, "params": 2, "conditionOperators": 3, "lines": 94, "duplicated": 0 } }
    ] }
  ]
}
```

The text of `tidemark report` ends with the repository mean and the five
lowest functions with their deductions. `check` and the agent hooks do not
show it.

## The fall since `--base` (opt-in)

A change can take a file from 9 to 6 without crossing a limit it had not
crossed already, and no finding says so. To gate on that, set how far a
touched file's health may fall:

```json
{ "checks": { "complexity": { "maxHealthFall": 1 } } }
```

Then `tidemark check --base <commit>` scores both trees by today's config
and reports a file as `complexity/health-fell` when:

- the change **touches** it (it differs from the commit, as `--changed`
  means it);
- it had a health at the commit (a **new** file has nothing to fall from);
- its per-file `mean` fell by **more than** the setting (a fall of exactly
  the setting passes).

The mean, not the `min`: one short new helper over a limit should not read
as the whole file falling, while a long function that got worse moves the
mean most. The message names the file's lowest function, where to start.

The finding is above the mark like any new one and gates `check`; it is not
written to the baseline (the mark is the old tree, not the file), so
`--accept-new` cannot take it — fix the file, or raise the setting in a
reviewed change. Without `--base`, or without the setting, nothing changes.
The setting is a number over 0 and at most 9, the score's whole range.

## Versions

The model's name is printed with every result. Changing the formula, a
weight or a measure bumps the version and goes in the changelog the way a
key change does, so a consumer comparing scores across runs knows when they
stopped being comparable: compare `model` first, and two scores only when
it matches.

| Model | Since | Change |
|---|---|---|
| `tidemark/health@1` | 0.5.0 | The six rules of `complexity` and `size` |
| `tidemark/health@2` | Unreleased | Adds `duplication` (#95). A function that is a side of a reported copy scores up to 2 lower than under `@1`; every other function scores the same |

The `--base` fall compares two trees scored by one binary, so always by one
model. So does [the overview](overview.md), across its rounds; it names the
model once, as `healthModel`, for comparing one overview with another.

**Not in v2:** any calibration against proprietary scores, which cannot be
checked without their tools.
