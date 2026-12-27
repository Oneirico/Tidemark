# Configuration

`.tidemark/config.json` — everything that names *your* repository lives here,
never in Tidemark. `tidemark init` writes a starter one naming every check;
`tidemark schema` prints its JSON Schema (also `schema/config.schema.json`),
and `"$schema"` gives your editor completion.

```json
{
  "ownDomains": ["example.com"],
  "exclude": ["generated/**"],
  "checks": {
    "size": { "maxFileLines": 400, "maxFunctionLines": 80 },
    "env": { "boundary": ["src/config.ts", "**/settings.py"] },
    "escape-hatches": { "exclude": ["test/fixtures/**"] },
    "layers": { "rules": [
      { "name": "routes do not touch persistence",
        "files": ["src/routes/**"],
        "forbid": ["^@prisma/client$", "^src/db$"],
        "because": "routes call services; services own the schema" }
    ]},
    "error-handling": false
  }
}
```

`exclude`, `tests` and `tooling` extend the defaults; start a list with
`"!defaults"` to replace them. Every check takes `exclude`; `false` switches a
check off. Every key is validated — a misspelt setting is an error naming its
path, never a silent default. What each check reads and finds:
[the checks](checks.md).

Which settings to start with — the ones only you know — is in
[adopting §2](adopting.md#2-tell-it-what-only-you-know).

## Folders skipped by name

The walk never enters a folder named for dependencies, build output or a
cache, at any depth: `node_modules`, `.git`, `dist`, `build`, `out`,
`coverage`, `.turbo`, `.venv`, `venv`, `__pycache__`, `.pytest_cache`,
`.mypy_cache`, `.ruff_cache`, `vendor`, `site-packages`, `target` and
`.next*`. No check reads what is under one, and the change map cannot
follow an import into it. When one of them is your own source, such as a
module called `coverage/`, name it in `enter` (#113):

```json
"enter": ["src/engine/coverage/**"]
```

The defaults are unchanged; `enter` only adds. A glob names the folder
itself, as `exclude` does; with no slash it names a folder of that name
anywhere. `**` never stands for a skipped folder, so a `node_modules` or
`target` beneath an entered path is still skipped unless you name it too.
A nested repository is never entered. `exclude` still applies to the files
inside.

## Monorepos

A package can keep its own settings beside its code (#42). The root config
lists the package folders in `packages` (`*` matches one folder name); each
listed folder that holds a `.tidemark/config.json` sets checks for the files
beneath it, and inherits everything else from the package above it, else
from the root:

```json
// .tidemark/config.json
{ "packages": ["packages/*"], "checks": { "size": { "maxFileLines": 300 } } }

// packages/api/.tidemark/config.json
{ "checks": { "size": { "maxFunctionLines": 40 }, "error-handling": false } }
```

Files under `packages/api/` get `maxFileLines` 300 from the root and
`maxFunctionLines` 40 from the package; `packages/api-gateway/` is not under
it. A package's check object replaces the inherited settings by name and its
`exclude` adds to the inherited list; `true` takes the inherited settings,
`false` switches the check off for the package. A package nested in another
inherits from it; list both.

A package config holds only `checks` (and `$schema`), and only for the checks
that read one file at a time: `size`, `complexity`, `layers`, `calls`,
`parse`, `escape-hatches`, `error-handling`, `stubs`, `config-in-code`,
`style-literals`, `comment-narration`, `deferred-imports`, and the test
checks `test-count`, `test-mocks`, `test-tautology`, `test-sleeps` and
`property-runs`. A check that reads across files (`cycles`, `duplication`,
the document checks) and every other setting — `exclude`, `tests`,
`tooling`, `sarif`, … — stay the root's; naming one in a package is an error.
Paths in a package config, `exclude` and a check's own globs alike, are
relative to the repository's root, as in the root config.

There is still one baseline, at the root, and a finding's key is what it was:
moving a setting into a package changes which findings there are, never how
they are recorded. Without `packages`, a folder's own `.tidemark/config.json`
is not read. The health score is judged by the root's limits everywhere.

## Documents

`documents` says which Markdown files are decision records, specs and spec
changes, the words your records use for a status, and where Markdown may live
(`homes`, read by `doc-homes`; `generated` lists Markdown a generator writes),
for the document checks ([ADR-0003](arch/adr-0003-rust.md) §7). Every
Markdown file is read whatever `exclude` says:

```json
"documents": {
  "decisions": { "files": ["docs/arch/adr-*.md"], "number": "^adr-(\\d{4})-",
                 "statuses": { "superseded": ["Superseded", "Partially superseded"] } },
  "specs": ["openspec/specs/**/spec.md"],
  "changes": { "dirs": ["openspec/changes/*"], "archived": ["openspec/changes/archive/*"],
               "deltas": ["specs/**/spec.md"] },
  "homes": { "files": ["*.md", "**/README.md", "docs/arch/**", "openspec/**"],
             "generated": ["docs/reference/**"] }
}
```

## The change map

`impact` is read only by `tidemark impact`: which files are tests (by name;
`tests` extends `*.test.*`, `*.spec.*`, `test_*.py`, `*_test.py`), source
roots no manifest names, rules for links that are not imports, and from how
many files importing a changed file each tier of its `radius` starts
(defaults shown; [the change map](impact.md)):

```json
"impact": {
  "roots": ["src"],
  "rules": [{ "name": "migrations", "when": ["db/migrations/**"],
              "tests": ["api/tests/test_db_*.py"], "suites": ["db-integration"] }],
  "tiers": { "low": 1, "medium": 5, "high": 20 }
}
```

## Waivers

```python
except Exception:  # tidemark: allow error-handling the cache is optional; absence is normal
```

`tidemark: allow <check> <reason>` on the line, or alone on the line above.
The reason is required — a bare waiver is itself a finding. A linter's own
suppression does not waive Tidemark; that comment is one of the things it
counts. The JSON report carries each rule's waiver rate; past ~10 % the text
report warns that the rule, not the code, is probably wrong
([ADR-0001](arch/adr-0001-tidemark.md) §5).

A waiver can say when it ends:

```python
except Exception:  # tidemark: allow error-handling until 2027-03-01 the cache is optional
```

`until <YYYY-MM-DD>` straight after the check waives through that day (UTC).
After it the waiver waives nothing: the finding returns, its message says the
waiver expired, and since the baseline never held it, `check` fails until the
code is fixed, the date moved, or the finding accepted with `baseline
--accept-new`. A dated waiver still needs a reason after the date. A date that
is not a day of the calendar (`2027-02-30`) waives nothing, rather than for
ever. Only `until` followed by a date is an expiry: a reason that begins
"until the fix lands", or mentions a date anywhere else, is a reason as
before, and a waiver without a date never expires.

"Today" is the commit time of `HEAD`, read from git — not the clock — so the
same commit is judged the same on every run and every machine, as the
documents' ages are. Outside a git repository, or before its first commit,
there is no today, and a dated waiver waives. With `--base`, the commit's own
mark keeps its waivers, so a waiver that has expired since shows as new.

## Report-only checks

Any check can be put in report-only mode while you look at what it finds —
a check new in the version you just moved to, say:

```json
"checks": {
  "duplication": { "mode": "report-only", "until": "2027-03-01" }
}
```

Its findings are shown, and carry `"advisory": true` in the JSON report, but
never fail `check`. The text
report counts the report-only checks and the days left on each. `until` is
optional and is read as a waiver's is: through that day (UTC), by the commit
time of `HEAD`. After it the check enforces, and the report says so: what is
still there fails `check` until it is fixed, waived, or accepted with
`baseline --accept-new`. A date that is not a day of the calendar is refused.
Only the root config sets `mode`; a package's config may not.

The mode only ever makes findings advisory. A check that reports only by
design (`literals`, `shapes`, `single-implementation`, `doc-drift`) stays so
when the mode ends, and its `ceiling` still decides when it gates; while the
mode lasts, nothing it finds gates, the ceiling included.

## The baseline

`.tidemark/baseline.json` is the mark: the findings the repository had when it
was recorded, keyed by what was found, never by line. `tidemark baseline`
lowers it to what is left; `--accept-new` raises it in a diff a reviewer
reads. Commit it with the change that moved it. A renamed file's entries and
floors go to its new path, their counts and sizes unchanged:
[when a file is renamed](adopting.md#when-a-file-is-renamed). When to do which:
[adopting §5](adopting.md#5-living-with-it).

It is written one entry and one floor per line, sorted by key, so that two
pull requests moving different entries merge without a conflict; when they
do conflict, [take the base branch's file and run `tidemark baseline`](adopting.md#when-the-baseline-conflicts).
An older Tidemark wrote each entry over several lines; both layouts read the
same, and the next `tidemark baseline` rewrites it.

### What an entry holds

```json
"escape-hatches|any|src/app.ts|any": {"n": 3},
"size|file|src/app.ts|file": {"n": 1, "m": 512},
"complexity|cyclomatic|src/jobs.py|run": {"n": 2, "m": 41, "ms": [41, 17]}
```

| Field | |
|---|---|
| `n` | How many findings have the key |
| `m` | The largest measure, for a finding that has one: a file's lines, a function's complexity |
| `ms` | Each finding's measure, largest first, when several have the key and they differ |

A function's key is its name, so two methods called `run` in one file share an
entry, and so do all functions without a name (`<anonymous>`). `ms` holds each
to its own size: the findings are held against the measures one to one, largest
first, and one that has no measure at least as large left for it is new. Only
that one is, and it is named. Moving, reordering, shrinking or deleting one of
them passes. `tidemark baseline` keeps the smaller measure at each place in the
list.

`ms` is written only once `tidemark baseline --measures` has switched the file,
or by `init` in a repository with no baseline: v0.10.0 and older refuse a file
that has it. `tidemark baseline` says how many entries would gain it.
[When to switch](adopting.md#moving-to-a-new-version).

An entry without `ms` whose `n` is above 1 is in a file not switched, or its
measures were equal. It holds every finding to `m`, as it always did, so
nothing turns red on an upgrade, in strict mode either; but a smaller function
can grow up to `m` unseen until the file is switched.

Not seen: one of two functions of the same name shrinks while the other grows
to the size it had. The two are told apart by size alone.

### Strict mode

```json
{ "baseline": { "strict": true } }
```

Off by default. When debt is paid, `check` passes and only says that entries
fell; until someone runs `tidemark baseline`, the slack the fix left is open —
a file whose count fell from 5 to 3 can take two new findings back and still
pass. With `baseline.strict` (or `check --strict` for one run), `check` fails
while an entry that fell is still recorded at its old, higher value, names
each such entry, and prints the fix: `tidemark baseline`, which is
shrink-only, so strict mode costs a commit, never a decision. An entry with
`ms` fell when any of its measures did. An entry whose
file was deleted counts the same: it fell to nothing. So does one whose file
was renamed, until `tidemark baseline` moves it. Strict mode judges the
baseline file over the whole tree: `check --base` (a commit's mark, which no
`tidemark baseline` lowers) and `check --changed` (an edit hook, mid-fix) are
not affected; `report` never fails. A package config cannot set it.
