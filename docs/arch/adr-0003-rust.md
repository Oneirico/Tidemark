# ADR-0003 — Tidemark is written in Rust

**Status:** Proposed
**Date:** 2026-11-26
**Deciders:** Lead Architect (Oneirico)
**Amends:** [ADR-0001](adr-0001-tidemark.md) §2.4 (how the tool is built: "no
runtime dependencies") and replaces §5 (a line scanner's numbers): checks read a
syntax tree. What Tidemark is for,
and the ratchet, do not change; its keys, baseline file and command line may
**Context records:** a sibling tool ADR-0003 (a sibling tool is written in Rust)
**Work:** #61

## 1. Context

Tidemark was written in JavaScript because the first adopter was a TS/JS
repository and Node was on every runner. That was never put to anyone as a
choice. a sibling tool, written in JavaScript because Tidemark was, moved to Rust on
2026-11-25 and recorded that Tidemark stays in JavaScript. This record reopens
that for Tidemark, on Tidemark's own grounds.

No repository gates on Tidemark yet: the only `.tidemark/baseline.json` is
Tidemark's own, and the pilot (#15) has not started. There is no adopter's
baseline to keep valid and no output to stay compatible with, so this is a
rebuild, not a port.

Two of a sibling tool's three reasons do
not apply here: Tidemark is not embedded in other programs, and it is meant to
be published as source (ADR-0001 §2.5), not sold closed. The third does, and
three more are Tidemark's own.

- **A malformed mark passes.** The ratchet's rule is that new debt fails. In
  JavaScript nothing holds the code to it: a missing number is `undefined`,
  and `i >= undefined` is false. Checked on 0.4.0:
  - a baseline entry whose count is misspelt (`"count": 1` for `"n": 1`) makes
    `tidemark check` pass three bare `# noqa` where the intact baseline fails
    two of them;
  - a floor of `null` passes any test count, because `3 >= null` is true.

  Each is fixable in JavaScript, one comparison at a time. A type that cannot
  be built without its count fixes the class. Both become tests of the rebuild,
  not fixes to the JavaScript.
- **A line scanner's numbers.** ADR-0001 §5 accepts that rules guess from
  lines, and that a false positive is a bug in Tidemark. Every new rule is a
  regular expression over blanked source: 54 of them use look-around or
  back-references. A syntax tree per language, from tree-sitter, is the way
  past the guessing; its parsers are C, with first-class Rust bindings and
  none in Node's built-ins.
- **Adopters that are not JavaScript need Node.** The composite action runs
  `node bin/tidemark.mjs`. A Python or Julia repository gains a Node runtime in
  its CI only to run its gate.
- **`tidemark mutate` kills only the test command, not what it started.** Its
  timeout ends the direct child; a process the test suite leaves behind
  survives its timeout and can still touch the copy while later mutants run. a sibling tool found the same
  cheat in its JavaScript and closed it with a process group per run.

## 2. Decision

### 2.1 Rust, for the engine, the checks, the language packs and the CLI

- A finding, its key, a baseline entry and a floor are types. What is read
  from `.tidemark/` is parsed into them: a missing field is an error or is
  written as optional and must be handled, and an unknown field is refused. A
  check's result and a finding's severity are enums; adding a case breaks the
  build until every reader handles it.
- `unsafe` is forbidden in the crate. `unwrap`, `expect`, `panic` and unchecked
  indexing are denied outside tests: a gate that crashes has not answered.
- The layers stay as they are (ADR-0001 §2.4, AGENTS.md *Layout*): one crate,
  `tidemark`, a library and a binary, with modules `cli → report → engine →
  checks → lang`, and `mutate` and `git` beside the CLI. The limits stay: files
  ≤ 400 code lines, functions ≤ 80.
- `mutate` runs each test command in a process group of its own and ends the
  group on timeout and on exit.

### 2.2 Checks read syntax trees, from tree-sitter

Rebuilding the line scanner in Rust only to replace it would write every rule
twice. The checks are written against a syntax tree from the start.

- **A language pack is a tree-sitter grammar and its queries:** functions with
  their spans, imports, tests, calls, string literals, comments, error
  handlers. A check asks its pack for nodes, never for lines, and a language
  without a capability is skipped, as today (#44, #45). Packs: JavaScript,
  TypeScript (with TSX), Python, Julia, Bash and Rust.
- **What is about text stays text.** `hidden-unicode` reads bytes; `size` counts
  lines, with comments taken from the tree rather than blanked by pattern.
- **A file that does not parse is a finding, not a pass.** tree-sitter recovers
  from errors and keeps going; a tree with `ERROR` or `MISSING` nodes is
  reported once per file (check `parse`, key the file), and the checks still
  run on what was recovered. Each parse has a time budget, and a file over it
  is reported the same way: a gate does not hang and does not stay silent.
- **Keys still name what, never where:** a function's name, an import's target,
  a string's value. A tree makes them sharper, not positional.
- **A syntax tree is not a type checker.** Names are not resolved across files;
  `calls`, `layers` and `cycles` still read import targets as written. Where a
  rule cannot tell, it still errs toward reporting (ADR-0001 §5).

tree-sitter over each language's own parser (`oxc` or `swc` for JavaScript,
`ruff`'s parser for Python): one interface and one tree shape for every
language, error recovery by design, and queries that are data. There is no
maintained Julia parser outside Julia itself.

### 2.3 The sweep stays a JavaScript wrapper over the binary

The sweep holds the only credential: it signs a GitHub App token (RSA-SHA256)
and calls the GitHub API. In Node that is built in; in Rust it is a TLS client
and an RSA implementation compiled into a binary every adopter runs. The sweep
runs in this repository's own scheduled workflow, not in adopters' CI, so Node
there costs no one anything. It keeps the token exchange and the clone, and runs
the Tidemark binary once per repository. It decides nothing.

### 2.4 Dependencies: few, pinned, permissive

"No runtime dependencies" becomes: what is compiled in is on this list, locked
in `Cargo.lock`, and under MIT, Apache-2.0, BSD or BSL-1.0. Anything more needs
an ADR change. The binary still reaches no network, and runs no program but
`git` and, in `mutate`, the repository's own test command.

| Crate | Why |
|---|---|
| `serde`, `serde_json` | config, baseline and reports, into types |
| `regex` | patterns in settings; linear time whatever the pattern, so a setting cannot hang a gate |
| `tree-sitter` | the parser runtime (§2.2) |
| `tree-sitter-javascript`, `-typescript`, `-python`, `-julia`, `-bash`, `-rust` | one grammar per pack |

The runtime and the grammars are C, compiled at build time by `cc`. The crate's
ban on `unsafe` holds; the C is reached only through `tree-sitter`. A grammar
must match the runtime's ABI, so the runtime and every grammar are updated in
one change, with the packs' tests as its proof. Each license is checked when it
is pinned. A new language is a new grammar and so an ADR change.

No async runtime, no HTTP client, no command-line parser, no `fancy-regex`.
The 54 expressions with look-around or back-references become queries over the
tree; none is carried over as a pattern.

### 2.5 Packaging

The binary, for macOS (arm64, x64) and Linux (arm64, x64), is the product.
Windows waits for someone who needs it.

| Package | Holds |
|---|---|
| binaries on the release `vX.Y.Z` | the tool, with a SHA-256 for each |
| the GitHub Action | downloads the pinned version's binary, checks its SHA-256, runs it. No Node |
| the sweep | §2.3 |

A tag still promises what [releasing.md](../releasing.md) says it promises.
The first Rust release starts the baseline at `BASELINE_VERSION` 2 and refuses
a version 1 file with a message to delete it and run `tidemark baseline`. Tidemark's own baseline
is the only one, and is recorded again.

### 2.6 The order of the rebuild

The JavaScript is the reference for *what* each check finds, not for its
output: the rebuild need not agree with it byte for byte, or at all where a
rule was wrong. What carries over is the tests. Every rule already has one that
plants the violation and one that the nearest false positive passes (AGENTS.md
*Rules*); those cases are the specification, rewritten as Rust tests.

A carried-over case that the tree answers differently is decided on its merits:
where the line scanner was wrong, the case is corrected and says so.

1. **The engine:** files, config, baseline and floors, the run, the reports,
   and the tree-sitter runtime with the JavaScript pack and the `parse`
   finding. The two malformed-mark cases of §1 are its first tests.
2. **The other packs, then the checks** one at a time, each as queries, each
   with its carried-over cases.
3. **The Rust pack,** and then Tidemark gates itself again with
   `.tidemark/config.json` and its `layers`, `size` and `calls` rules. Until
   then CI runs `cargo clippy` with the lints of §2.1 and
   `clippy::too_many_lines` at 80.
4. **`git`, `mutate`, the action, the sweep wrapper.**
5. **The JavaScript is deleted** in one change, and the release is cut.

From this record's acceptance the JavaScript is frozen: no fixes and no new
checks. Nobody runs it, so there is nothing to keep in step.

## 3. Options considered

| Option | Outcome |
|---|---|
| A. Stay in JavaScript, fix §1 one by one | Rejected: each fix is right and the next one is not prevented. Leaves the parser out of reach and Node in every adopter's CI |
| B. JavaScript with `// @ts-check` and `tsc` in CI | The fallback if this is rejected. Catches most of §1 with no dependency; the types are erased at run time, so what is read from `.tidemark/` is still unchecked |
| C. TypeScript | Rejected: B with a build step |
| D. Go | Rejected: one binary and quick to build, but a missing field reads as zero, which is a valid count; no closed set of cases; and a second compiled language next to a sibling tool's and another sibling tool's Rust |
| **E. Rust** | **Proposed, as E3.** Stricter to write and slower to build; reviewing it takes Rust. a sibling tool and another sibling tool already need it |
| E1. Rust, line scanner first, trees later | Rejected: every rule written twice, and the first version ported only to be replaced |
| E2. Rust, each language's own parser | Rejected (§2.2): a tree shape per language and no Julia |
| **E3. Rust, tree-sitter from the start** | **Proposed** (§2.2) |

## 4. Consequences

- Adopters, once there are any, run one pinned binary and need no Node.
- The pilot (#15) waits for the Rust release rather than adopting a version
  that is about to be replaced.
- A malformed `.tidemark/` file fails the run with a message naming the field,
  where today some pass.
- The developer needs a Rust toolchain, pinned in `rust-toolchain.toml`; CI
  installs it. `npm test` and `npm run check` become `cargo test` and the
  binary's own `check`; AGENTS.md's *Commands* and *Rules* change with step 5.
- Patterns in settings (`config-in-code`, `layers`, …) lose look-around and
  back-references.
- Tidemark's numbers are a parser's, not a line scanner's. Rules that guessed
  from lines (a string's end, a function's span, a call versus a name) stop
  guessing; the waiver rate is the measure of whether that worked.
- Building needs a C compiler. Each release binary is built on a runner of its
  own OS and architecture rather than cross-compiled.
- The binary carries six grammars, a few megabytes.
- a sibling tool reads Tidemark's SARIF; the two may later share finding and SARIF
  types. Not part of this record.

## 5. When to stop

After step 1 the architect reviews the engine. If the ratchet in Rust is not
plainly simpler to trust than the JavaScript, or the step took far longer than
it should for about 1,000 lines, the JavaScript is unfrozen, B is taken, and
this record is reopened.

If a grammar cannot parse a language's own fixtures without errors, and pinning
another version does not fix it, that one pack keeps a line scanner behind the
same capabilities, and the exception is recorded here. The other packs are not
held back by it.

## 6. Not decided here

- **Name resolution across files**, for `calls`, `layers` and `cycles`: a tree
  per file is decided here, a model of the whole program is not.
- **Shared types with a sibling tool.**
