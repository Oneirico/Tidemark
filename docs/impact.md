# The change map — `tidemark impact`

`tidemark impact --base <commit>` answers, for one change: which test files
must run, and which changed code no test reaches. It writes one JSON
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

Every file a language pack reads is a node, test files included. Every
import is an edge, whatever it binds: `import type`, a dynamic `import()` and
an import inside a function or under `if TYPE_CHECKING:` all count, though
`cycles` leaves them out. From each changed file the walk goes to the files
that import it, to any depth, and stops at a **test file**.

A test file is named by its own name, not its folder: `impact.tests`, by
default `*.test.*`, `*.spec.*`, `test_*.py` and `*_test.py`. A helper in
`test/` or a fixture is walked through, so a changed helper lists every test
that imports it. A test that imports another test is not reached through it.

An import resolves to a file:

1. **Relative** (`../db`, `from .models import User`): joined to the file's folder.
2. **A workspace package** (`@acme/core/money`): its `package.json`'s `name`,
   then `exports` — subpaths, `*` patterns and conditions, each path tried
   until one is in the tree — else `main`, `module`, `types`, then `index`. A
   path under `dist/`, `build/` or `out/` that the tree does not hold is tried
   under `src/`.
3. **An absolute Python import** (`from app.models import User`): under each
   project's source roots — its own folder, and the `src/` layout its
   `pyproject.toml` names (setuptools `where` or `package-dir`, Poetry `from`,
   Hatch `packages`).
4. **The config's roots** (`impact.roots`), for a layout no manifest describes.

Julia, Bash, Rust and Go files are nodes without edges: their packs name no
module for a file. A change to one is reached only by a rule.

## The map

| Field | Holds |
|---|---|
| `changed` | Each changed file: `language`, `status` (`added`, `modified`, `deleted`), `kind`: `test`, `support` (test code that is not a test), `source`, `other` (no pack reads it, or `exclude` drops it) |
| `tests` | Each affected test file; per changed file it reaches, the shortest `path` of imports from the test to it; the `rules` that name it |
| `unreached` | Changed source files no test reaches |
| `unresolved` | Imports the graph could not follow (`file`, `line`, `target`): relative ones, ones naming a workspace package, ones whose first part is a local Python package. Where the map is blind |
| `rules` | Each rule that matched: the changed files, its tests, its suites |

```json
{
  "schema": "tidemark/impact@1",
  "tidemark": "0.8.0",
  "base": { "ref": "origin/main", "commit": "…" },
  "changed": [{ "file": "packages/core/src/money.ts", "language": "javascript", "status": "modified", "kind": "source" }],
  "tests": [{
    "file": "apps/web/test/cart.test.ts", "language": "javascript",
    "reaches": [{ "changed": "packages/core/src/money.ts",
                  "path": ["apps/web/test/cart.test.ts", "apps/web/src/cart.ts", "packages/core/src/money.ts"] }],
    "rules": []
  }],
  "unreached": [],
  "unresolved": [],
  "rules": []
}
```

Every list is sorted, and nothing in the map is a time or an absolute path:
the same trees give the same bytes. A deleted file is in `changed` only. A
field may be added within `impact@1`; one removed or changed in meaning is
`impact@2`, under **Adopters must** in the changelog.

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
- A symbol: the map links files. A change to one function affects every test
  that imports its file (ADR-0006 §2.6).
