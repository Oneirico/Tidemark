# ADR-0006 — A change map: `tidemark impact`, report only

**Status:** Proposed
**Date:** 2026-12-12
**Deciders:** Lead Architect (Oneirico)
**Amends:** [ADR-0003](adr-0003-rust.md) §2.2 (targets are read as written) and
§6 (name resolution across files): the change map resolves an import to a
file, never to a symbol
**Work:** #54; #203 (§2.7, the radius)

## 1. Context

Two tools want to know what one change touches. A referee wants to run only
the tests a change can affect at its fast stage, and to say which changed code
no test reaches. A portal wants to show a person what to test on a story.
Both need the same thing: from the files a change touched, the test files
that import them, directly or through other files.

Tidemark already parses five languages and reads their imports (the `modules`
capability), and already reads git for `--base` (#51–#53). A second tool would
parse the same files again with other parsers and other bugs.

What `cycles` builds is not that graph. It drops test files, `import type`,
and imports inside a function or under `if TYPE_CHECKING:`, because none of
those makes a cycle at load. It does not resolve a workspace package name
(`rooted` is `|_| None` for JavaScript), and resolves absolute Python imports
only against `pythonRoots`, which a repository writes by hand.

Measured on a private polyglot monorepo of about 600 TypeScript and Python
files, over its 20 most recent merged pull requests that changed code: of the
test files a pull request itself changed, how many a walk from its changed
source files finds. Tidemark's own import reader with relative imports only
found 128 of 232. With Python source roots it found 228; with workspace package
`exports` 229, the same as a symbol-graph tool tuned for that repository.
Reading every import took about 2 seconds. The walk was a script that copied
`cycles`, so these numbers are a target for this work, not a measurement of it.

The issue left three questions open. This record settles them.

## 2. Decision

### 2.1 A command of the binary, and never a gate

`tidemark impact --base <commit>` writes one JSON document,
`tidemark/impact@1`, and exits 0. It exits 2 on a usage, config or git error,
as every command does. It never exits 1: nothing in the map is above a mark.

- **The binary, not a shared library.** The map is a reading of the import
  graph, and the import graph is the packs (ADR-0003 §2.2). The binary already
  ships report-only readings beside the gate: hotspots (#53), tests that follow
  the code (#94) and the health score. A library for other tools to link would
  be a second interface to keep stable, in a language its consumers may not
  use, and a supply-chain grant to each of them (ADR-0003 §2.4). Consumers run
  the pinned binary and read its JSON, as the sweep does (ADR-0003 §2.3).
- **No ratchet.** The map has no key, no baseline entry and no finding. A
  changed file no test reaches is a fact for the consumer to weigh, not debt.
  If a repository wants it to fail, that is a check of its own, with keys,
  decided in its own record.
- **Read-only git, as for `--base`.** The changed files are the working tree's
  files that differ from the commit, hashed as git would (#51), and the files
  the commit has that the tree no longer does. Nothing here runs a program but
  `git`, and nothing reaches the network.

### 2.2 The graph

One node per file a pack reads that git tracks, test files included, whatever
`exclude` says (#56: `exclude` is about what Tidemark judges, and a test that
imports an excluded file must still be found).
A file whose pack names no module for it is a node without edges. Every
pack names one since #94 (§5).
An edge for every import, whatever it binds: `import type`, a dynamic
`import()` and a deferred Python import all mean the importer can break when
the imported file does.

An import resolves in this order. Each is the `modules` capability of the
importer's pack; nothing outside `lang/` knows a language.

1. **Relative**, as today: `../db` from `src/routes/a.ts` is `src/db`.
2. **Through a manifest.** A pack may name a manifest file and read from it
   where its bare imports land. JavaScript and TypeScript read `package.json`:
   a workspace package's `name`, then its `exports` (subpaths, `*` patterns and
   conditions, each path tried until one is a file of the tree), else `main`,
   `module` and `types`, else `index`. A target under `dist/`, `build/` or
   `out/` that is not in the tree is tried again under `src/`, because a
   workspace's `exports` usually names the build of a source the graph holds.
   Python reads `pyproject.toml` for its source roots: setuptools' `where`
   and `package-dir`, Poetry's `from` and Hatch's `packages`; a project's own
   directory is always a root.
3. **Through the nearest alias config** (#66). A pack may name configs that
   map bare imports only for the files under their folder. JavaScript and
   TypeScript read `compilerOptions.paths` and `baseUrl` from the nearest
   `tsconfig.json` or `jsconfig.json` above the importing file, through
   `extends` (a relative path, or a file of a workspace package) and a
   solution config's `references`. A `paths` match is tried before anything
   else, as TypeScript tries it. A miss there falls through to `baseUrl`,
   which acts as a source root, and to the manifests. A manifest's mounts
   apply to the whole tree; an alias config's apply only below it, because
   two modules of a monorepo map `@/*` to different folders.
4. **Against roots the config names** (`impact.roots`), for a layout no
   manifest describes.

A Python name that is not a module (`from pkg import name`) falls back to the
package, as `cycles` does (#120). An absolute import resolved under more than
one root links to each: a map that names a test too many costs a test run, one
that names too few misses a break.

An import that should be in the repository and is not found is **unresolved**,
and listed with its file and line: a relative one, a bare one that names a
workspace package or that a `paths` key with a fixed start matches, or one
whose first part is a folder under a root (a Python package, or a folder under
a `baseUrl`). A catch-all `"*"` key, or a key mapped into `node_modules`,
matches packages too, so a miss through one is not unresolved.

`cycles` does not resolve aliases, for the reason it does not resolve
workspace packages (§1): its graph answers "what loads at import time" from
the files it is given, with no config read. Giving it aliases would add edges,
and so new findings, to every adopter's baseline. The change map is report
only, so it may follow aliases without that cost.
Anything else names a third-party package and is not the map's business.

### 2.3 A test file is a file, not a folder

The walk goes from each changed file to the files that import it, to any
depth, and stops at a **test file**: a file `impact.tests` matches. Its
defaults name test files by their own names (`*.test.*`, `*.spec.*`,
`test_*.py`, `*_test.py`), not by the folder they sit in.

The run's `tests` globs say what is test code, so its default holds
`**/test/**` and `**/fixtures/**`. A helper under `test/` that ten test files
import is test code, but it is not a test, and stopping at it would lose the
ten. So the walk passes through every file that is not a test, helpers and
fixtures included, and a changed helper lists the tests that import it.

### 2.4 The map

Sorted and free of times and absolute paths: the same trees give the same
bytes.

| Field | Holds |
|---|---|
| `changed` | every changed file: its path, its pack's language (or none), `added`, `modified` or `deleted`, and its kind: `test`, `support` (test code that is not a test), `source`, or `other` (no pack reads it); a deleted file's kind is read from its path |
| `tests` | each affected test file, with, per changed file it reaches, the shortest import path from the test to it, and the rules that named it |
| `unreached` | changed `source` files the graph follows that no test file reaches |
| `unmapped` | changed `source` and `support` files of a language whose imports the map does not follow (#56): no test can be said to reach them, or not to |
| `unresolved` | §2.2's unresolved imports, everywhere in the tree: a blind spot anywhere may be the missing link |
| `rules` | each rule that matched: the changed files it matched, the test files and suites it names |
| `radius` | §2.7: per changed file, the files that import it, how many depend on it at any depth, and its tier; the tier of the change, and the thresholds it was read with (#203) |

A deleted file is listed in `changed` and nowhere else, the radius included: it is in no graph of
the working tree. A test that imported it either changed too, and is in the
map, or lists the import as unresolved.

The schema is `schema/impact.schema.json`, published with the release like the
config schema. A field may be added in `impact@1`; one removed or changed in
meaning is `impact@2`, and the changelog says so under **Adopters must**.

### 2.5 Per-repository rules live here

Some links are not imports: a SQL migration and the tests of the code that
queries it, policy data and its evaluator, two services that meet over HTTP.
`impact.rules` in `.tidemark/config.json` lists them: when a changed path
matches a rule's `when`, the map adds the test files its `tests` globs match
and the suite names its `suites` holds, tagged with the rule's `name`.

- **Here, not in each consumer.** Which files depend on which is a fact about
  the repository, like its layers, and belongs with them (ADR-0001 §2.2). Two
  consumers that each kept their own list would give one change two maps.
- **A suite is a name the consumer defines.** Tidemark does not know how a
  suite runs; it passes the name through. The consumer's config says what
  `db-integration` is.
- A rule is refused when the file is read if it has no `name`, no `when`, or
  neither `tests` nor `suites`, like the rest of the file.

### 2.6 File-level, not symbol-level

The map links files. A change to one function of a file affects every test
that imports the file, whether or not it calls that function.

- The measured gain of a symbol graph was one test in 232 (§1), at the price
  of name resolution across files, which ADR-0003 §6 leaves undecided and a
  syntax tree cannot do soundly (re-exports, `import *`, dynamic attributes).
- Over-selection costs a test run; under-selection lets a break through. A
  file graph errs toward the cheaper mistake (ADR-0001 §5).
- Reopened if a consumer measures that file-level selection runs too many
  tests to be worth it at its fast stage.

### 2.7 What depends on a change, and a tier (#203)

A reviewer asks of a change how much of the codebase depends on what it
touched, and so how closely to read it. The walk of §2.3 already passes those
files on its way to the tests and discards them. The map now keeps them, as
the field `radius`. A second tool would build the graph again (§1).

- **A dependent is a file the walk passes that is not test code**: neither a
  test file (`impact.tests`) nor a helper or fixture (the run's `tests`). The
  tests a change reaches are in `tests`; the radius is of the code that
  ships. The walk still passes through a helper, and still stops at a test.
- **Per changed file**: `direct`, the files that import it, as a sorted list
  in full, and `transitive`, how many depend on it at any depth, the direct
  ones included, each once. The list is what the tier is read from, so a
  reader can check it, and it is bounded by the tree. The transitive ones are
  a count: their lists repeat from one changed file to the next, and a
  central file's is most of the tree.
- **No cap on depth.** A seen set ends the walk on a cycle, and it is linear
  in the graph for each changed file. A cap would make the count depend on a
  number with no reason behind it, and understate it.
- **The tier is read from the direct dependents alone**: `none` for 0, `low`
  from 1, `medium` from 5, `high` from 20; `impact.tiers` sets the three, and
  they must rise. The transitive count is beside it and does not move it: it
  follows how deep a repository's layers are, and one file that re-exports
  the rest would make every change high. On Tidemark's own tree the defaults
  put 15 of 390 files at `high` and 38 at `medium`.
- **One tier for the change**: the highest of its files. With it, how many
  distinct files depend on any changed file, those files themselves left out.
- **A count, not a score.** Nothing is weighted or learned: a tier is a
  number of files, and the files are listed.
- **Who has an entry**: a changed source or support file, and a file no pack
  reads that a file imports (`./data.json`). Not a deleted file (§2.4), not
  a test file, of which nothing depends, and not a file in `unmapped`: where
  the map cannot say what depends on a file it must not say `none`.
- **`unresolved` is the caveat it already is.** An import the graph could not
  follow may be a dependent not counted: every count is a floor.
- **Report only, as the rest** (§2.1). `impact` still never exits 1. Failing
  a build or requiring a review on a tier is a gate, and a decision of its
  own record.
- **An added field**, so `impact@1` (§2.4).

A language's edges are its own (§5): a Rust file's parent module declares it
(`mod x;`), so it has that one dependent at least, and the files of a Go
package depend on one another.

## 3. Options considered

| Option | Outcome |
|---|---|
| A. A library crate the binary and consumers share | Rejected (§2.1): a second stable interface, and a dependency for every consumer |
| B. Each consumer builds its own graph (codegraph, its own parser) | Rejected: a parser and resolver per consumer, each with its own blind spots |
| C. Extend `cycles` to keep tests and type imports | Rejected: a cycle check must not see them (§1); one graph with a switch would make each reading harder to trust |
| D. Rules in each consumer's config | Rejected (§2.5) |
| E. Symbol-level impact | Rejected for now (§2.6) |
| G. A separate tool for what depends on a change | Rejected (§2.7): the same graph, parsed twice |
| H. A tier from the transitive count, or a weighted score | Rejected (§2.7): the first follows the depth of the layers, the second cannot be checked by hand |
| **F. A report-only command of the binary, file-level, rules in `.tidemark/`** | **Proposed** |

## 4. Consequences

- A consumer runs `tidemark impact --base <commit>` and reads one JSON file;
  it pins Tidemark's version as an adopter does.
- `impact@1` is a promise to two consumers: a change to its meaning is a new
  version of the schema, not a patch.
- A repository whose tests reach code through something other than imports
  (pytest's `conftest.py` fixtures, a test runner's globals, a server under
  test started by URL) sees that code as unreached until it writes a rule.
- A reviewer, or a tool that routes reviews, reads `radius.tier` and the
  `direct` lists; what a tier asks of a review is theirs to say. The tier is
  only as good as the graph: a dependent reached through something that is
  not an import (§2.5) is not counted, and a rule does not add one.
- A consumer written before #203 ignores `radius`, as the schema's open
  objects ask of it.
- `cycles` is unchanged: it still drops tests and type-only and deferred
  imports, and still reads `pythonRoots`.

## 5. Not decided here

- Symbol-level impact (§2.6).
- A gate on unreached changes (§2.1).
- A gate, or a required review, on a tier (§2.7).
- ~~Edges for languages whose pack names no module for a file~~: decided
  in #94, from what each language writes literally, with no build system
  run:
  - **Rust**: a file is the module `rustc` makes of it (`a.rs` and
    `a/mod.rs` are `a`). `mod x;` and `#[path = "…"]` are edges from the
    declaring file, though not imports; a `crate::`, `self::` or `super::`
    path is an edge to the nearest module it names that a file is
    (`crate::a::f` is `a`'s). `cycles` still leaves Rust out: a crate is
    one unit, and its modules may name one another.
  - **Go**: a file's node is its package, its folder, and the files of one
    package reach one another; an import lands through `go.mod`'s
    `module` path (#92).
  - **Julia**: `include("…")` is an edge, and `using Pkg` lands on
    `src/Pkg.jl` beside the `Project.toml` named `Pkg`.
  - **Bash**: `source`, `.` and bats' `load` of a path written out, or from the script's
    own folder however it is spelled (`$(dirname "$0")`,
    `${BASH_SOURCE%/*}`, `$BATS_TEST_DIRNAME`), read against the script's
    folder. A path built from another variable is never guessed: it is
    unresolved, and a changed file it may name (`$DIR/x.sh` may be any
    `x.sh`) is `unmapped`. `cycles` leaves Bash out: a script guards
    against a second load at run time.
  - The default `impact.tests` gain each language's own test names:
    `*_test.go`, `tests.rs`, `tests_*.rs`, `*_tests.rs`, `runtests.jl`,
    `test_*.sh`, `*_test.sh` and `*.bats`.
