# ADR-0002 — Hollow tests: scan for the shape, plant a bug for the proof

**Status:** Accepted
**Date:** 2026-10-23
**Deciders:** Lead Architect (Oneirico)
**Issues:** #41 (the static checks), #42 (`tidemark mutate`), #30 (coverage and
tools' mutation scores — narrowed by this record)

## 1. Context

`test-count` (#18) notices a test that disappears, and `test-assertions` (#22)
one that asserts nothing. Neither notices a test that asserts the wrong thing.
A hand audit of the first adopter's suite (≈1,380 test files, October 2026)
found how common that is, and how to show it:

- **A quarter of its JS/TS test files read a production file as text and
  regex it.** A test that matches `/await assertAllowed\(req\);/` still
  passes when the line becomes `if (req.id === "never") await
  assertAllowed(req);`. The audit planted 23 such bugs and **17 survived**,
  among them an auth gate made conditional and a gate whose answer was thrown
  away while 155 tests stayed green.
- **Its best-intentioned tests ran nowhere.** More than 100 tests were skipped
  unless a variable was set, and no CI workflow set it.
- The rest was smaller: an expected value computed by the code's own rule, a
  constant asserted equal to its own literal, a golden fixture regenerated
  from the code under test when missing, fixed sleeps, and modules that only
  tests import.

The audit took three steps: a mechanical triage, a reviewer's deep read, and
targeted mutation. The first and the last can be repeated without judgement.
The middle one cannot.

## 2. Decision

### 2.1 What becomes a ratcheted static check

Five checks, each a pure function of the files, over TS/JS, Python and Julia:

| Check | Finds | Key (what, never where) |
|---|---|---|
| `source-pins` | a test asserts that ONE production file's text **contains** something, the file being read by a literal path or through a helper or variable derived from one | the target path; measure = pins |
| `dark-tests` | tests skipped unless an environment variable is set, where no CI file names it | the variable; measure = tests gated |
| `test-tautology` | `self-equal`, `constant-echo`, `self-golden`; `always-true` in Python (#168) | the expression / constant / fixture / condition |
| `test-sleeps` | a fixed sleep in a test | the sleep as written |
| `test-only-code` | a runtime module that tests import and nothing else does | the module |

Where the lines fall, and why:

- **A ban is not a pin.** `doesNotMatch(src, /console\./)` over a file, or a
  walk over every file in a directory, is a guardrail. It fails when the
  forbidden thing appears, which is the property it claims. A *presence* assert
  on one file's text is what a conditional or a discarded call passes. So only
  positive asserts on literally-named files count.
- **Fixtures are not production.** A literal path that the repository's
  `tests` globs cover (`fixtures/…`) is test data being fed to the code under
  test.
- **"Set in CI" is a mention, not a proof.** A variable that the CI files
  name anywhere counts as set. Default CI files: `.github/workflows/**`. A
  repository whose runner script sets it (a test-database wrapper) lists that
  script in `dark-tests.ci`. Erring towards "set" keeps the check's false
  positives near zero, at the cost of missing a variable that is named but
  never given a value.
- **Measured findings** (`source-pins`, `dark-tests`) grow when a pin is added
  to a pinned file or a test is added under a dark gate. The ratchet is meant
  to fail exactly that: more of the debt, not merely the same debt moved.

Left to a reviewer, because a line scanner would guess: expected values
computed by the code's own rule, status-only refusal tests, duplicated bodies,
suites that no runner invokes, and `importorskip` of an optional extra.
Tidemark produces the candidate list. It does not grade the suite.

### 2.2 How the mutation step runs

`tidemark mutate` turns a `source-pins` finding into evidence:

1. The pins name the lines they guard: their literal text, unescaped, is found
   in the target file.
2. On each such line it plants **text-preserving** mutants first, because those
   are what a pin cannot see. *guard* wraps the statement (`if (false) …`,
   `if False: …`, `false && …`), and *discard* drops the result of a
   re-assignment (`x = gate(x)` becomes `gate(x)`, in effect). One ordinary flip
   (`===`/`!==`, `>`/`>=`, `&&`/`||`, `true`/`false`) follows where the line has
   one.
3. It runs **only the pinning test file**, with the command the repository
   declares for that path (`mutate.commands`: an argv with no shell, a `cwd`
   and a timeout). A non-zero exit or a timeout means *killed*. Exit 0 means
   *survived*. A run that reports a syntax error is *invalid* and is not
   counted: the language refused the mutant before any test could see it. Two
   traps make every mutant look like a survivor, and both are handled or
   documented. A test runner nested in another one reports to its parent and
   exits 0 (`NODE_TEST_CONTEXT` is removed from the child's environment). An
   editable install loads the original checkout, not the copy
   (`PYTHONPATH=src`, docs/mutate.md).
4. **Isolation.** The audit's lesson was that parallel mutators in one checkout
   saw each other's edits. So every run works in a throwaway copy of the
   repository, with dependency directories linked rather than copied, and
   mutants run one at a time. The original checkout is never opened for
   writing. Each mutated file is restored and compared byte for byte, and a
   mismatch aborts the run. A test file that fails unmutated is skipped and
   reported as skipped, not counted as a kill.
5. **The ratchet.** A survivor is a finding of `mutation/survived`, keyed by
   target, operator and the original line's text. It lives in the same
   baseline. `check` never runs mutation and leaves those entries as they are,
   as it does for any check it skipped. `mutate` exits 1 on a new survivor,
   and `mutate --record` lowers the mark. The survival rate is reported beside
   it, and so is the bias: **the mutants sit where a test already looked
   suspicious**, so the rate describes the flagged tests, not the suite.

It runs **on a schedule** in each adopting repository's CI, on its own runners
(`docs/mutate-workflow.yml`: weekly, report uploaded). It does not run per PR,
because its cost is one test-file run per mutant, and a red scheduled run is a
report to act on, not a gate on someone else's change. The owner decided this
on 2026-10-23.

### 2.3 Where it lives

`src/mutate/` sits beside the sweep. It is the only code besides the sweep
that runs a process, and it never reaches the network. The CLI reaches it
through one entry, and nothing below the CLI imports it. `.tidemark/config.json`'s
`layers` rules say so. This is the ADR-0001 §2.3 line moved, not crossed: the
*sweep* still never executes what it reads. `mutate` executes the repository's
own tests, in that repository's CI, as its own `npm test` already does.

### 2.4 #30

#30 keeps what other tools produce: coverage (lcov, Cobertura) and full
mutation scores (Stryker's report schema) as floor measures, and the question
of how the sweep reads a CI artifact. That question now covers `mutate`'s
report too.

### 2.5 Evidence

Measured on the first adopter's checkout at the audit's commit (`f61b75547`):

- `source-pins` flags 223 test files, among them every file the audit named
  as a pin (`lake-standing`, `solveLogEmpty`, `cogRunPlacement`,
  `editAffordance`, `importHonesty`, `cpPathGuard`, `exploreScreen`,
  `test_planner_verbs.py`). It flags nothing in `test_lake_run_place.py` and
  nothing in the hex sweep of `themeLeaks.test.ts` or the import-graph walk
  of `canvas-one-door-pin.test.ts`. It *does* flag the single-file positive
  pins those two files also hold: `themeLeaks`' two `layout.tsx` tests, and
  `canvas-one-door-pin` lines 133–168, which the audit itself marked DELETE.
  An exemplary file can hold a pin.
- `dark-tests`: 141 tests in 21 files behind `VERSIONS_TEST_ADMIN_URL`.
  The audit counted ~134 by hand. The per-file counts match its table (for
  example `commit_by_rows` 9 of 14 and `provision_cli` 11), and so do
  `SCOUT_READ_DATABASE_URL` and `HATCHET_CLIENT_TOKEN`. The control plane's
  `DATABASE_URL`-gated tests, which CI runs, are not reported.
- `mutate` over five of the named tests: **14 of 17 mutants survived**. They
  include the audit's two worst: `lakeSources.ts:166` guarded, and the gate's
  answer discarded at `server.py:1197`.

## 3. Options considered

| Option | Outcome |
|---|---|
| A. Leave it to a periodic hand audit | Rejected — the audit's numbers are a snapshot; nothing stops the next 50 source pins |
| B. Wrap Stryker / mutmut | Kept for #30 — full mutation runs score the whole suite, at hours per run, and do not aim at the pins. They complement `mutate`; they do not replace it |
| C. Grade every test (solid / weak / garbage) | Rejected — that is judgement; a line scanner that pretends to it would be waived past 10 % (ADR-0001 §5) |
| D. Mutation per PR | Rejected for now (§2.2) — cost and noise; revisit once the scheduled survival rate is known |
| **E. Static shape checks, ratcheted; targeted mutation on a schedule, ratcheted** | **Accepted** |

## 4. Consequences

- An adopter's first run reports its existing pins, dark gates and sleeps as
  baseline. From then on a new pin, a new test behind a dark gate, or a new
  surviving mutant fails.
- `source-pins` cannot see a pin that reads its file through a variable
  assigned in another module, or a path built at run time. It errs toward
  missing those rather than guessing.
- A survivor names a real gap with a line to fix, or a pin to delete. Both
  lower the mark.
