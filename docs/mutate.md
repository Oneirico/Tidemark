# `tidemark mutate` — planting bugs under suspicious tests

The static checks say where a test *might* be hollow. `mutate` shows whether
it is. For each `source-pins` finding it plants a bug on a line the pin claims
to guard, runs **only that test file**, and records whether the test noticed.
Survivors are ratcheted in `.tidemark/baseline.json` like any other finding.
Why it works this way: [ADR-0002](arch/adr-0002-hollow-tests.md) §2.2.

## Configure the test commands

`mutate` runs your test commands; it knows no runner of its own. In
`.tidemark/config.json`, under `mutate.commands`, each entry gives the test
paths it covers, an argv run with no shell, a `cwd` relative to the repository
root, and a `timeout` in seconds. `{file}` becomes the test file, relative to
`cwd`. The first entry whose `tests` match is used.

```json
{
  "mutate": {
    "commands": [
      { "tests": ["modules/api/test/**"], "cwd": "modules/api",
        "run": ["env", "APP_ENV=test", "npx", "tsx", "--test", "{file}"], "timeout": 240 },
      { "tests": ["modules/agent/tests/**"], "cwd": "modules/agent",
        "run": ["env", "PYTHONPATH=src", ".venv/bin/python", "-m", "pytest", "-q", "-p", "no:cacheprovider", "{file}"] },
      { "tests": ["modules/solver/test/**"], "cwd": "modules/solver",
        "run": ["julia", "--project=.", "{file}"], "timeout": 600 }
    ],
    "max": 100
  }
}
```

Set variables through `env`, because there is no shell. **Point the runtime at the
copy's sources.** An editable install (`pip install -e`, `uv sync`) resolves
the package to the *original* checkout, so a planted bug would never load and
every mutant would survive. `PYTHONPATH=src` puts the copy first. Workspace
packages in `node_modules` have the same trap when a test imports another
package by name rather than by relative path.

## Run it

With the `tidemark` binary on the PATH (a release, installed as the
[README](../README.md#install) shows; in CI, the Action's `install: true`):

```bash
tidemark mutate --plan             # the mutants, nothing run
tidemark mutate                    # run them; exit 1 on a new survivor
tidemark mutate --tests "**/lake-*.test.ts" --max 20
tidemark mutate --record           # lower the mark to what survived now
tidemark mutate --record --accept-new   # first run: record today's survivors
```

`tidemark mutate --help` lists the options. The binary needs no Node; the
runtimes are the ones your test commands name.

What happens, in order:

1. A throwaway copy of the repository is made in the system's temp directory.
   `node_modules`, `.venv`, `venv`, `.tox` and `.julia` (plus `mutate.link`)
   are linked, not copied, and `.git` is left out. **The original checkout is
   never written.**
2. Each test file runs once unmutated. A file that does not pass, or has no
   command, is *skipped* and reported as skipped. It is never counted as a
   kill.
3. Mutants run one at a time:
   - **guard**: `if (false) await assertAllowed(req);`
   - **discard**: `gate(answer, ctx)` in place of `answer = gate(answer, ctx)`
   - **flip**: `===` → `!==`, `>` → `>=`, `DESC` → `ASC` …

   The text-preserving ones come first, because a pin cannot see them. After
   each run the file is restored and compared byte for byte; a mismatch stops
   the run.
4. A non-zero exit or a timeout means **killed**. Exit 0 means **survived**. An
   exit that names a syntax error is **invalid** and is not counted.
5. Survivors become `mutation/survived` findings. Each is keyed by target,
   operator and the original line, never its line number, so moving code does
   not make an old survivor look new.

`check` never runs mutation and leaves its baseline entries alone, the same
way it treats a check it skipped. `--record` changes only the entries of the
mutants it actually ran, so a `--max`-limited run does not drop the rest.

**The sample is biased.** Mutants sit where a test already reads source text,
so the survival rate describes those tests, not the suite. Report it that way.

## On a schedule

[`mutate-workflow.yml`](mutate-workflow.yml) runs weekly in the adopting
repository, on its own runners, and uploads the JSON report. A red run is a
report to act on, not a gate on anyone's pull request. Mutation is too slow
and too noisy to run per PR (ADR-0002 §2.2).

## Acting on a survivor

A survivor is a test that claims to guard a line and does not. Either:

- **call the code**. Render the component, drive the route, call the
  function. The pin goes, the mutant is killed, and the next `--record`
  lowers the mark; or
- **delete the pin**, when another test already covers the behaviour.

Do not record a survivor to make a run green, unless the PR says why.

## The reviewer's pass (optional)

Tidemark produces the candidate list; it does not grade tests. To repeat the
first adopter's full audit, give a reviewer (a person, or a read-only agent
per ~200 test files) Tidemark's JSON report:

```bash
tidemark report --only source-pins,dark-tests,test-tautology,test-sleeps,test-only-code,test-assertions --format json > candidates.json
tidemark mutate --format json --output mutants.json
```

Ask for one table per slice, `file:line | slug | DELETE / REWRITE / STRENGTHEN
| evidence | why`, covering every flagged file and a random sample of the rest,
plus a solid / weak / garbage estimate. Ask for the things no line scanner
sees:

- expected values computed by the code's own rule;
- refusal tests that check only the status, and not that nothing was written;
- test bodies copied between files;
- suites that no runner, package script or workflow invokes;
- `importorskip` of an optional extra that CI never installs.

The reviewer must be read-only, and must not run mutants by hand in the shared
checkout: that is what `mutate` is for. Parallel mutators in one checkout see
each other's edits.
