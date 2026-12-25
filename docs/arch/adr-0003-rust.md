# ADR-0003 — Tidemark is written in Rust

**Status:** Accepted
**Date:** 2026-11-26
**Deciders:** Lead Architect (Oneirico)
**Amends:** [ADR-0001](adr-0001-tidemark.md) §2.4 (how the tool is built: "no
runtime dependencies") and replaces §5 (a line scanner's numbers): checks read a
syntax tree. What Tidemark is for,
and the ratchet, do not change; its keys, baseline file and command line may
**Context records:** a sibling tool's ADR-0003 (it is written in Rust)
**Work:** #61

## 1. Context

Tidemark was written in JavaScript because the first adopter was a TS/JS
repository and Node was on every runner. That was never put to anyone as a
choice. A sibling Oneirico tool, written in JavaScript because Tidemark was, moved to Rust on
2026-11-25 and recorded that Tidemark stays in JavaScript. This record reopens
that for Tidemark, on Tidemark's own grounds.

No repository gates on Tidemark yet: the only `.tidemark/baseline.json` is
Tidemark's own, and the pilot (#15) has not started. There is no adopter's
baseline to keep valid and no output to stay compatible with, so this is a
rebuild, not a port.

Two of that tool's three reasons do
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
  survives its timeout and can still touch the copy while later mutants run. The sibling tool found the same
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
| `tree-sitter-javascript`, `-typescript`, `-python`, `-julia`, `-bash`, `-rust`, `-go` | one grammar per pack; `-go` by §8 |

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
| the GitHub Action | downloads the pinned version's binary, checks its SHA-256, runs it. No Node — the one opt-in exception, the `registries` step, is [ADR-0007](adr-0007-registries.md) |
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
| D. Go | Rejected: one binary and quick to build, but a missing field reads as zero, which is a valid count; no closed set of cases; and a second compiled language next to the sibling tools' Rust |
| **E. Rust** | **Accepted, as E3.** Stricter to write and slower to build; reviewing it takes Rust. Sibling tools already need it |
| E1. Rust, line scanner first, trees later | Rejected: every rule written twice, and the first version ported only to be replaced |
| E2. Rust, each language's own parser | Rejected (§2.2): a tree shape per language and no Julia |
| **E3. Rust, tree-sitter from the start** | **Accepted** (§2.2) |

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
- A sibling tool reads Tidemark's SARIF; the two may later share finding and SARIF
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
- **Shared types with sibling tools.**

## 7. Amendment 1 — Tidemark reads Markdown (#86)

**Status:** Accepted
**Date:** 2026-11-27
**Research:** `docs/research/agent-slop.md` §4, §5, §9.2

### 7.1 Context

The slop measured in the first adopter's repository is mostly in documents:
3,010 tracked Markdown files beside 38.4 MB of source, decision records whose
banner and status disagree, spec changes folded into the specs but never
archived. The document checks (#87 `decision-records`, #88 `doc-homes`, #89
`doc-overlap`, #90 `spec-folding`, #91 `decision-claims`) need to read
Markdown, and §2.2 gives only code a reader.

What they ask of a document is shallow: its front matter and `**Status:**`
lines, its headings and the sections under them, its fenced code, its links
and code spans, and the prose of its paragraphs and list items (with a
task's box). None of them asks for emphasis, nested containers or the HTML a
renderer would produce.

### 7.2 Decision

**A hand-written reader, `lang/markdown`, and no new dependency.** §2.4's list
is unchanged.

- It reads, line by line: front matter (top-level `key: value` only), ATX and
  setext headings, paragraphs, list items with their task box, block quotes,
  fenced and indented code, HTML comments, reference definitions and
  thematic breaks. Inside the prose: inline, reference and angle-bracket links,
  images, code spans, and the plain text with the markup removed.
- It sits in `lang/` under the same rule as the packs: it imports nothing of
  Tidemark's. It is not a pack: a document is not code, so the code checks
  never see one, and a pack's capabilities (§2.2) do not apply.
- Every text is a document. There is no `parse` finding for Markdown, because
  there is no syntax error to report.
- It is linear in the text: brackets and backticks are paired in one pass, and
  nothing else looks further ahead than 2 KB. A gate does not hang on a
  paragraph of `[`.
- Where it departs from CommonMark, it departs toward reading prose as prose:
  a quote's contents stay one quote, an HTML block other than a comment is a
  paragraph, and every list item is one block whatever its nesting. A
  departure that makes a check wrong is a bug in the reader, fixed there with
  a planted case (ADR-0001 §5).

**A repository's conventions are config, under `documents`.** Where its
decision records live, how their number is written, which field holds the
status and the words for each status, which files are specs, and which folders
are changes and archived changes differ from one repository to the next.
Nothing in `rust/src/` names one.

```json
"documents": {
  "decisions": {
    "files": ["docs/arch/adr-*.md"],
    "number": "^adr-(\\d{4})-",
    "statusField": "Status",
    "statuses": { "superseded": ["Superseded", "Partially superseded"] }
  },
  "specs": ["openspec/specs/**/spec.md"],
  "changes": {
    "dirs": ["openspec/changes/*"],
    "archived": ["openspec/changes/archive/*"],
    "deltas": ["specs/**/spec.md"]
  }
}
```

- `documents` is one top-level key rather than each check's settings, because
  several checks read the same conventions: #87 and #91 the decision records,
  #89 and #90 the specs and changes. It is written once.
- A status has a class: `proposed`, `accepted`, `rejected`, `deprecated` or
  `superseded` (MADR's and Nygard's). Each class's words default to its own
  name; a class the file names takes the file's words instead. A status value
  takes the class of the longest word it starts with, ignoring case, so
  `Proposed — implemented` is proposed and `Partially superseded by ADR-9` can
  be told from `Superseded`. A word in two classes is refused.
- A change is the shortest folder above a file that `dirs` names; one that
  `archived` names is archived; a folder that holds archived changes is not a
  change itself.
- Without `documents` the document checks have nothing to read and find
  nothing. There are no default globs: a default would be a layout.
- Like the rest of the file, a misspelt key, a `number` without exactly one
  group, or an unknown status class is refused when the file is read.
- A file `documents` names is read whatever `exclude` says: `exclude` lists
  what is not source a person reads as code, and its defaults hold `docs/**`.
  The checks receive the conventions and these files through their context
  when the first of them lands (#87).

### 7.3 Options considered

| Option | Outcome |
|---|---|
| A. `tree-sitter-md` (the tree-sitter-grammars Markdown grammar, MIT) | Rejected. Two grammars, block and inline, each with an external C scanner; the inline one is run again on every inline range. A third and fourth grammar to keep on the runtime's ABI (§2.4), for a language with no syntax errors to recover from, which is most of what §2.2 chose tree-sitter for. It reads front matter as an opaque block, so a reader of it would be written anyway. |
| B. `pulldown-cmark` or `comrak` (MIT, BSD-2) | Rejected. Full CommonMark, and a dependency that renders HTML, for checks that read lines. Positions are byte ranges of events, not lines, and front matter is an extension each handles differently. |
| **C. A hand-written reader** | **Accepted.** About 760 lines of code (and 400 of tests), no dependency, linear, and only what the checks ask for. Not CommonMark-complete, by design (§7.2). |

### 7.4 When to stop

If a document check needs what a line reader cannot give it (nested lists as
a tree, emphasis, link reference rules to the letter), or the reader's code
passes 1,000 lines, this amendment is reopened and option A or B is weighed
again against that need.

## 8. Amendment 2 — a pack for Go (#41)

**Status:** Proposed
**Date:** 2026-12-13

### 8.1 Context

A Go repository gets only the checks that read no language. Go is the most
common language Tidemark lacks. §2.4 says a new language is a new grammar
and so a change to this record.

### 8.2 Decision

- **`tree-sitter-go` 0.25.0** joins §2.4's list: the official grammar of the
  tree-sitter organisation, MIT, C with no external scanner, built by `cc`
  as the others are, and on the runtime's ABI (the pack's tests load it).
  Pinned in `Cargo.lock` and listed in `rust/licences.sh`. Used as
  published until #174: Go 1.26's `new(2)` was a syntax error to it, so it
  is now vendored and patched (§8.4, `rust/vendor/tree-sitter-go/`).
- **The pack starts with five capabilities**, one file each under
  `rust/src/lang/go/`: `functions`, `health`, `modules`, `text` and
  `testing`. Each is tested through the checks that use it, with a planted
  violation and the nearest code that must pass.
- **Go's own conventions, not another language's.** A test is what `go test`
  runs (`TestX(t *testing.T)`, `FuzzX(f *testing.F)`), in a `*_test.go` file,
  which joins the default `tests`. An error is a value: `error-handling`
  reads an empty `if err != nil {}`, `_ = f()`, a dropped `recover()` and a
  log-and-return, not a `catch`. A hatch is a linter directive in a comment
  (`//nolint`, `//lint:ignore`, `#nosec`), `//go:linkname` or `import
  "unsafe"`.
- **Since #92, parity with the other packs**, each capability tested in
  `rust/src/lang/go/` with a planted violation and the nearest code that
  must pass:
  - `go.mod`'s `module` line says which prefix of an import path is the
    repository's own: a file's node is its package, its folder, so the
    change map follows imports across packages, and `dependencies` asks
    whether a `require` names some prefix of the path. `cycles` follows only
    `./x` imports, which need no manifest; Go's compiler refuses an import
    cycle between packages anyway.
  - `testing`: gomock and testify mocks for `test-mocks`, which a test makes
    and passes in, never a patch by name, so a Go test is not judged on
    mocking its subject; a golden file written when `os.Stat` finds it
    missing, not one rewritten behind an `-update` flag.
  - `records` (struct types, their fields and what they embed), `seams`
    (interfaces that list a method) and `literals`. Go satisfies an
    interface without naming it, so `seams` gains an optional `members`
    hook: a type implements an interface when its methods, gathered across
    the Go files and through what it embeds, include each the interface
    lists, by name; `var _ I = (*T)(nil)` counts too. Names, not types, so
    the check can only find more implementations, never fewer.
  - `gates` (a skip on an unset variable, a `//go:build` tag of the
    repository's own, a read of a `.go` file asserted on) and `dispatch`
    (string tags in `switch`, `==` and `map` literals). `gates.imports`
    (#134) with `folders`: a Go import names a package, a folder, by a path
    `go.mod` maps onto the repository, so `test-only-code` takes the folder
    as the module and resolves through the manifest, never by a path's
    ending. Only a package under `internal/` is judged: any other may be a
    library's API, imported where no file of the repository shows.
  - `mcp` (#134): the official SDK's `Tool`, `Prompt`, `Resource` and
    `ResourceTemplate` literals and the community SDK's constructors with
    their description options, read only through the name the file imports
    the SDK under.
  - `mutation`, unlike Rust, because Go's refusals can be avoided from the
    tree: the `if false { … }` guard wraps only a statement that declares
    nothing (a call, an `=` or `op=` assignment, `++`, a send, `go`,
    `defer`), and Go counts a name or import used inside it as used, so no
    mutant fails as "declared and not used". A `return` or `panic` that may
    end a function with results is left alone ("missing return"). A Go
    mutant that does not build (`[build failed]`) is invalid, not killed.

### 8.3 Options considered

| Option | Outcome |
|---|---|
| A. Go's own parser (`go/ast`), run as a program | Rejected. A second toolchain on every adopter's runner and a process per run, against §2.2 and §2.4. |
| **B. `tree-sitter-go`** | **Proposed.** One more grammar, the same runtime, the same queries as every other pack. |

### 8.4 When to stop

If the grammar falls behind a Go release that changes the syntax adopters
write (as generics did), and no fix lands upstream, it is vendored and
patched as the Bash and Julia grammars are, or this amendment is reopened.
