# The change map — `tidemark impact`

`tidemark impact --base <commit>` answers, for one change: which test files
must run, which changed code no test reaches, and how much code depends on
what it touched. It writes one JSON
document, `tidemark/impact@1` ([schema](../schema/impact.schema.json)), and
never fails a build: exit 0 when the map is written, 2 on a usage, config or
git error, never 1. Why it is built this way: [ADR-0006](arch/adr-0006-change-map.md).

```sh
tidemark impact --base origin/main --output impact.json
```

The change is the working tree against `<commit>`: in CI, the pull request's
head against its base. Git is read as for `--base` ([the command line](cli.md)):
object reads only, over the files git tracks or would track.

## How a test is found

Every file a language pack reads that git tracks is a node, test files
included, whatever `exclude` says: `exclude` is about which code Tidemark
judges, not which code a test can import. Every
import is an edge, whatever it binds: `import type`, a dynamic `import()` and
an import inside a function or under `if TYPE_CHECKING:` all count, though
`cycles` leaves them out. From each changed file the walk goes to the files
that import it, to any depth, and stops at a **test file**.

A test file is named by its own name, not its folder: `impact.tests`, by
default `*.test.*`, `*.spec.*`, `test_*.py`, `*_test.py`, `*_test.go`,
`tests.rs`, `tests_*.rs`, `*_tests.rs`, `runtests.jl`, `test_*.sh`,
`*_test.sh` and `*.bats`. A helper in
`test/` or a fixture is walked through, so a changed helper lists every test
that imports it. A test that imports another test is not reached through it.

An import resolves to a file:

1. **Relative** (`../db`, `from .models import User`): joined to the file's
   folder. A relative path to a file no pack reads (`./data.json`,
   `./page.css`) is an edge to that file, so a test that imports it is
   reached when it changes.
2. **A workspace package** (`@acme/core/money`): its `package.json`'s `name`,
   then `exports` — subpaths, `*` patterns and conditions, each path tried
   until one is in the tree — else `main`, `module`, `types`, then `index`. A
   path under `dist/`, `build/` or `out/` that the tree does not hold is tried
   under `src/`.
3. **A TypeScript alias** (`@/lib/money`): `compilerOptions.paths` and
   `baseUrl` from the nearest `tsconfig.json` or `jsconfig.json` above the
   importing file (`tsconfig.json` first where a folder has both), through
   what it `extends` (a relative path, or a workspace package's file) and,
   for a config that maps nothing beside its `references`, what those map.
   An exact key wins over a `*` pattern, the longest fixed start among
   patterns, and each target is tried in order. A miss falls through to
   `baseUrl`, then to packages, as TypeScript does.
4. **An absolute Python import** (`from app.models import User`): under each
   project's source roots — its own folder, and the `src/` layout its
   `pyproject.toml` names (setuptools `where` or `package-dir`, Poetry `from`,
   Hatch `packages`).
5. **A Go import** (`example.com/app/internal/db`): the folder under the
   `go.mod` whose `module` the path starts with. A Go file's node is its
   package, so the files of one folder reach one another: a test in the
   package reaches all of it.
6. **A Julia package** (`using Pkg1`): `src/Pkg1.jl` beside the
   `Project.toml` named `Pkg1`; `include("x.jl")` is relative.
7. **A Rust path** (`use crate::engine::glob::f`, `use super::*`): the
   nearest module it names that a file is, under the nearest `src/`. `mod
   x;` and `#[path = "…"]` are edges from the declaring file to the child's
   file, as `rustc` finds it; one with no file is unresolved.
8. **A sourced Bash file** (`source lib/x.sh`, `. "$(dirname "$0")/x.sh"`,
   or a bats test's `load helper`, which is `helper.bash`):
   read against the script's folder; `$(dirname "$0")`, `${BASH_SOURCE%/*}`
   and `$BATS_TEST_DIRNAME` are that folder. A path built from any other
   variable (`"$DIR/x.sh"`) is never guessed: it is unresolved, and a
   changed file it may name (any `x.sh`) is `unmapped`.
9. **The config's roots** (`impact.roots`), for a layout no manifest describes.

## The map

| Field | Holds |
|---|---|
| `changed` | Each changed file: `language`, `status` (`added`, `modified`, `deleted`), `kind`: `test`, `support` (test code that is not a test), `source`, `other` (no pack reads it). A deleted file's kind is read from its path |
| `tests` | Each affected test file; per changed file it reaches, the shortest `path` of imports from the test to it; the `rules` that name it |
| `unreached` | Changed source files the graph follows that no test reaches |
| `unmapped` | Changed source and support files that an import the map could not follow, built when the code runs (`source "$DIR/x.sh"`), may name: the map cannot say which tests reach them |
| `unresolved` | Imports the graph could not follow (`file`, `line`, `target`): relative ones, ones naming a workspace package, ones a TypeScript `paths` key matches, ones whose first part is a folder under a `baseUrl` or a local Python package. Where the map is blind |
| `rules` | Each rule that matched: the changed files, its tests, its suites |
| `radius` | [What depends on the change](#what-depends-on-the-change): its `tier`, how many `dependents` it has, the `thresholds` the tiers were read with, and per changed file its `tier`, the `direct` files that import it and the `transitive` count |

```json
{
  "schema": "tidemark/impact@1",
  "tidemark": "0.9.0",
  "base": { "ref": "origin/main", "commit": "…" },
  "changed": [{ "file": "packages/core/src/money.ts", "language": "javascript", "status": "modified", "kind": "source" }],
  "tests": [{
    "file": "apps/web/test/cart.test.ts", "language": "javascript",
    "reaches": [{ "changed": "packages/core/src/money.ts",
                  "path": ["apps/web/test/cart.test.ts", "apps/web/src/cart.ts", "packages/core/src/money.ts"] }],
    "rules": []
  }],
  "unreached": [],
  "unmapped": [],
  "unresolved": [],
  "rules": [],
  "radius": {
    "tier": "low", "dependents": 2,
    "thresholds": { "low": 1, "medium": 5, "high": 20 },
    "files": [{ "file": "packages/core/src/money.ts", "tier": "low",
                "direct": ["apps/web/src/cart.ts", "packages/core/src/index.ts"], "transitive": 2 }]
  }
}
```

Every list is sorted, and nothing in the map is a time or an absolute path:
the same trees give the same bytes. A deleted file is in `changed` only:
never an affected test, never `unreached` or `unmapped`, and not in `radius`.

## What depends on the change

`radius` says how much code depends on what a change touched, so a person
knows how closely to read it. A **dependent** is a file the walk passes that
is not test code: neither a test file nor a helper or fixture (the config's
`tests`). The tests are in `tests`; this is the code that ships.

Per changed file, in `radius.files`:

| Field | Holds |
|---|---|
| `direct` | The files that import it, sorted, in full |
| `transitive` | How many files depend on it at any depth, the direct ones included, each counted once. There is no cap on depth |
| `tier` | `none`, `low`, `medium` or `high`, from the number of `direct` |

`radius.tier` is the highest tier of those files, and `radius.dependents` how
many distinct files depend on any of them, the changed files left out.

The tier is a count against three thresholds, and nothing else: `none` for
no direct dependent, `low` from 1, `medium` from 5, `high` from 20. Set them
for a repository in `.tidemark/config.json`; a key left out keeps its
default, and they must rise:

```json
"impact": { "tiers": { "low": 3, "medium": 20, "high": 50 } }
```

`radius.thresholds` repeats the ones a map was read with. The transitive
count does not move the tier: it follows how deep a repository's layers are.

Who has an entry: a changed `source` or `support` file, and an `other` file
that a file imports (`./data.json`). A deleted file, a test file and a file
in `unmapped` have none: of the last the map cannot say what depends on it,
so it does not say `none`. The counts are a floor wherever `unresolved` is
not empty, and a link that is not an import is not counted: a rule adds
tests, not dependents.

What a file's edges are is its language's: a Rust file's parent module
declares it, so it has that one dependent at least, and the files of a Go
package depend on one another.

The radius is report only, as the rest: what a tier asks of a review is the
reader's to decide.

## Reading the map to select tests

The map is the answer to "which tests must run" only where it says it can
see. A consumer that must never skip a test it needed runs everything, or
everything of that language, when any of these holds:

- `unresolved` is not empty: an import the graph could not follow may hide
  an edge. It lists only imports the repository should hold (relative, a
  workspace package, a local Python package), never a third-party one.
- `unmapped` is not empty: changed code the map cannot place, as a path built
  when the code runs may name it.
- a changed file is `other` and no rule matched it (`package.json`, a
  `tsconfig.json`, a workflow): the map does not know what it configures.

Otherwise the tests to run are `tests[].file`, and each `rules[].suites`.
`unreached` is not a reason to run more: those files are followed, and no
test imports them.

## Stability: `impact@1` is stable

From v0.9.0, the first release that carries `tidemark impact`, `impact@1` is
a contract. A consumer may rely on:

- every field above being present, with the meaning written here and in the
  [schema](../schema/impact.schema.json), and every list sorted as stated;
  `radius` was added after v0.11.0, and a map of an earlier release has none;
- the same trees, config and Tidemark version giving the same bytes;
- the exit codes: 0 with a map, 2 without one, never 1.

Within `impact@1` a release may add a field (the schema's objects are open:
ignore a field you do not know), find more edges (a language gaining
imports moves its files from `unmapped` to `tests` or `unreached`; a new
manifest resolves an import that was `unresolved`), and add a `language` or
a value a field's description already allows for. A field removed, renamed,
or changed in meaning is `impact@2`, a new `schema` value, under **Adopters
must** in the changelog. A consumer should check `schema` and refuse a value
it does not know.

Not part of the contract: which of two equally short paths `reaches[].path`
names (it is stable across runs of one version, not across versions), and
the text of an error on stderr.

## Rules: links that are not imports

A SQL migration and the code that queries it, policy data and its evaluator,
two services that meet over HTTP: no import joins them. Say so in
`.tidemark/config.json`:

```json
"impact": {
  "rules": [
    { "name": "migrations",
      "when": ["db/migrations/**"],
      "tests": ["services/api/tests/test_db_*.py"],
      "suites": ["db-integration"],
      "because": "the handlers query the tables a migration changes" }
  ]
}
```

When a changed path matches `when`, the map adds the test files `tests`
matches, tagged with the rule's name, and passes `suites` through: what a
suite runs is the consumer's to define. A rule needs a `name`, `when`, and
`tests` or `suites`. A rule's tests do not take a file off `unreached`.

## What it does not see

- pytest's `conftest.py` fixtures, a runner's global setup, and anything a
  test reaches without importing it: write a rule.
- Some TypeScript alias configurations (#66):
  - a `tsconfig.json` that `extends` a package outside the tree
    (`@tsconfig/node20`): the map never reads `node_modules`, so what that
    base maps is not seen. A base in a workspace package is read;
  - which config governs a file is the nearest one above it, not the one
    whose `include` or `files` list it;
  - `rootDirs`, and a bundler's own aliases (Vite's `resolve.alias`, webpack's
    `resolve.alias`) that no tsconfig repeats.

  A `paths` key matched by an import that resolves to no file is listed in
  `unresolved`. A catch-all `"*"` key, or a key mapped into `node_modules`,
  is not: it matches packages too.
- An absolute Python import in a project with no `pyproject.toml` and no
  `impact.roots`: nothing says where its source root is, so it is not
  followed.
- A component used without an import (Nuxt and other auto-importers): only an
  import in its scripts links an `.astro`, `.svelte` or `.vue` file.
- A symbol: the map links files. A change to one function affects every test
  that imports its file (ADR-0006 §2.6).
