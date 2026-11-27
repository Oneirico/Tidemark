# Wrapped tools

Wrap, don't rewrite (ADR-0001 §2.4). Where a maintained tool already does a
job, Tidemark reads its SARIF and puts the ratchet on top: the tool's findings
today are the mark, and only new ones fail. Each tool is its own check,
`sarif:<driver name>`, with its own baseline entries — a run that does not
import a tool leaves that tool's entries alone.

```bash
tidemark check --import semgrep.sarif --import bandit.sarif
```

| SARIF says | Tidemark uses |
|---|---|
| `runs[].tool.driver.name` | the check: `sarif:semgrep-oss`, `sarif:gitleaks` |
| `ruleId` | the rule |
| `partialFingerprints` | the key — else the flagged source line's text, never its number |
| `security-severity` (≥ 7 high, ≥ 4 medium), else `level` | the severity |

Per tool, in `.tidemark/config.json`:

```json
"sarif": {
  "osv-scanner": { "severity": { "GHSA-xxxx-yyyy-zzzz": "low" }, "exclude": ["vendor/**"] },
  "semgrep-oss": { "noAccept": true }
}
```

Waive one result like any finding: `tidemark: allow sarif:<driver> <reason>`
on its line, or alone on the line above.

## In the Action: osv-scanner, gitleaks and jscpd

The Action can run three tools itself. It downloads **the release you pin** and
refuses to run it unless **the SHA-256 you give** matches — there is no default
version, so nothing unverified ever runs in your CI.

```yaml
- uses: Oneirico/tidemark@v0.4.0
  with:
    osv: true
    osv-version: "X.Y.Z"
    osv-sha256: "…"            # of osv-scanner_linux_<amd64|arm64> — match your runner
    gitleaks: true
    gitleaks-version: "X.Y.Z"
    gitleaks-sha256: "…"       # of gitleaks_X.Y.Z_linux_<x64|arm64>.tar.gz
    jscpd: true
    jscpd-version: "X.Y.Z"     # v5 or later
    jscpd-sha256: "…"          # of jscpd-linux-<x64|arm64>-gnu.tar.gz
```

Finding the checksums — from each project's own release, once, when you pin:

```bash
V=X.Y.Z   # osv-scanner
curl -sL "https://github.com/google/osv-scanner/releases/download/v$V/osv-scanner_SHA256SUMS" | grep 'linux_arm64$'
V=X.Y.Z   # gitleaks
curl -sL "https://github.com/gitleaks/gitleaks/releases/download/v$V/gitleaks_${V}_checksums.txt" | grep 'linux_arm64'
V=X.Y.Z   # jscpd
curl -sL "https://github.com/kucherenko/jscpd/releases/download/v$V/checksums.txt" | grep 'linux-arm64-gnu'
```

Read the published list; don't compute the hash of a download you just made —
that verifies nothing. Use `amd64`/`x64` for hosted `ubuntu-latest` runners.

### osv-scanner — vulnerable dependencies (#24)

Reads lockfiles (npm, pnpm, pip/uv, Julia, …) — **never installs anything**.
Severity comes from the advisory's CVSS score.

A vulnerability gets worse *without anyone changing code*: a new advisory
against a dependency you already have appears as a new finding and the gate
goes red. That is the point — someone decides: bump the dependency (and
`tidemark baseline` lowers the mark), or accept it for now with
`baseline --accept-new` in a reviewed PR.

### gitleaks — secrets (#25)

Scans the working tree (not history — scan history in a separate, scheduled
job). Run with `--redact`, so neither the log nor the SARIF carries the secret.

A secret scanner's findings are **never recorded by `--accept-new`**: a
baselined secret is still a leaked secret. Remove it (and rotate it), or — for
a value that is not a secret, such as a documented example key or a public
site key — waive the line with a reason.

### jscpd — duplicated code (#50)

Copy and paste is the drift an agent adds most easily: it writes the helper it
needs again rather than finding the one the last story wrote. jscpd finds
duplicated blocks across 200+ languages. Since v5 it is one self-contained
binary (no Node.js, no npm dependencies) with its own SARIF reporter, so
Tidemark reads its output as it is — no converter.

It reads the tree and writes a report; it runs nothing from the repository.
The Action always ignores what Tidemark never reads as source
(`node_modules`, `dist`, `build`, `coverage`, `.venv`, `vendor`, `.next`,
`*.min.js`); pass anything else through `jscpd-args`, one option per line:

```yaml
    jscpd-args: |
      --min-tokens 70
      --ignore **/generated/**
```

`--min-tokens` (default 50) and `--min-lines` (default 5) set how big a clone
must be. Raise them if the first report is mostly small, harmless repeats. A
`.jscpd.json` at the root is read too.

Each clone becomes one finding of `sarif:jscpd`, rule `jscpd/duplicate-code`.
It sits on the first copy, and its message names where the other copy is. The
key is jscpd's own hash of the two copies' text (`jscpdCloneHash/v1`), so
adding a line above a clone does not make it new, while editing one copy
does: a copy that has started to diverge is a new decision. Waive one with
`tidemark: allow sarif:jscpd <reason>` on its first line (or alone above it),
for example for generated code you cannot exclude by path.

### Semgrep — Tidemark's rule pack (#26)

`rules/semgrep/` holds rules that need what a line scanner cannot do —
follow data, or see a statement's shape across lines. They complement the
built-in checks, never repeat them:

| Rule | Finds |
|---|---|
| `tidemark.ssrf-user-url-js` / `-py` | A URL built from request input (`req.query`, `request.args`, …) reaching `fetch`, `axios`, `requests`, `httpx` — server-side request forgery. Encoding a path segment (`encodeURIComponent`, `quote`) or a number sanitises it |
| `tidemark.env-or-fallback-py` | `os.environ.get("X") or "http://…"` — the fallback form the built-in `config-in-code` cannot see |
| `tidemark.env-fallback-assigned-js` | `const v = process.env.X; … v ?? "http://…"` — the fallback two lines from its read |
| `tidemark.log-and-default-py` / `-js` | A broad handler that logs and returns a default as if nothing failed. A failure-shaped result (`{ ok: false }`, `{ error }`) is the fix, not the fault |

Each rule ships with cases that must match and cases that must not;
`npm run test:semgrep` runs `semgrep --test` over them.

In the Action, `semgrep: true` runs the pack with the semgrep already on the
runner — install it pinned in an earlier step (`pip install semgrep==X.Y.Z`).
Add your own rules with `semgrep-config`. Semgrep prefixes a local rule's id
with the path it was loaded from; Tidemark cuts its own pack's ids back to
`tidemark.…`, so baseline keys are the same on every machine. For your own
local rules, run Semgrep from the repository root with a relative `--config`
so their ids are stable too.

### OpenSSF Scorecard — repository posture (#27)

Scorecard checks what Tidemark does not rewrite: a dependency-update tool,
pinned dependencies and actions, token permissions in workflows, branch
protection, SAST, CI tests. Run its Action before Tidemark's and import its
SARIF; each failing Scorecard check becomes a ratcheted finding of
`sarif:scorecard`.

```yaml
permissions:
  contents: read
  security-events: write   # Scorecard reads the repository's settings
  id-token: write          # only if publishing results
jobs:
  gate:
    steps:
      - uses: actions/checkout@<sha>
        with: { persist-credentials: false }
      - uses: ossf/scorecard-action@<commit sha of a release>   # pin by SHA
        with:
          results_file: scorecard.sarif
          results_format: sarif
          publish_results: false     # true only for public repositories
      - uses: Oneirico/tidemark@v0.4.0
        with:
          import: scorecard.sarif
```

On a **private repository** some checks (branch protection, for one) need a
token that can read the repository's settings — `repo_token` with a
fine-grained PAT — and `publish_results` must stay off. Without it those
checks report "inconclusive" rather than failing.

## Any other tool

Run it in an earlier step with SARIF output and pass the file:

```yaml
- run: semgrep scan --config auto --sarif --output semgrep.sarif || true
- uses: Oneirico/tidemark@v0.4.0
  with:
    import: semgrep.sarif
```

## Coverage by test layer: LCOV (#92)

Nobody can say what share of the code each test layer covers, and no source
gives a measured healthy ratio (research: `docs/research/agent-slop.md` §7).
So Tidemark measures rather than sets a target: the repository's CI runs each
layer with coverage into its own LCOV file, and `--coverage` reads them as
`--import` reads SARIF. Tidemark runs no test and reaches nothing; it only
reads the files named here.

```json
"coverage": {
  "layers": {
    "unit":        { "lcov": "coverage/unit/lcov.info" },
    "integration": { "lcov": ["coverage/api/lcov.info", "coverage/db/lcov.info"] },
    "e2e":         { "lcov": "coverage/e2e/lcov.info", "endToEnd": true },
    "campaign":    { "lcov": "coverage/campaign/lcov.info", "endToEnd": true }
  },
  "files": ["src/**"],
  "exclude": ["src/generated/**"]
}
```

```bash
tidemark check --coverage --format json
```

The layer names are the repository's own words. `endToEnd` marks a layer that
drives the product from outside — a browser, a regression campaign. `files`
names the source the layers are meant to cover: a file there that no LCOV
names (a collector that never loaded it) is covered by no layer rather than
left out. Test files are never judged.

Each line LCOV counts belongs to the innermost named function holding it (a
callback's lines are its owner's). Two findings, ratcheted like any other:

| Rule | Severity | Means |
|---|---|---|
| `coverage/uncovered` | medium | no layer ran a line of the function |
| `coverage/end-to-end-only` | low | only `endToEnd` layers ran it: a regression there is found late, far from its cause |

The key is the function's name, never its line. In JSON, `coverage` holds,
in total and per module (a source file's directory), the lines counted, the
share each layer ran, the share none ran (`uncovered`) and the share only
end-to-end layers ran (`endToEndOnly`) — report only, never gating.

A configured file that is missing, is not LCOV, or names no source file
Tidemark reads under the root is an error (exit 2), never a pass: a collector
that wrote nothing, or wrote another checkout's paths, must not read as code
no test needs. `SF` paths may be relative to the repository root or absolute
under it. With `--base`, the mark for `coverage` is the baseline file as
committed then, as for imported SARIF: an old tree's tests are not re-run.

Not yet: lines covered only by tests that assert nothing on them. LCOV does
not say which test ran a line; that needs coverage.py's per-test contexts.

### Collecting one LCOV per layer

Run each layer on its own, each into its own directory, and write LCOV with
paths relative to the repository root.

**Node — c8 / V8.** Any runner under `c8` (or `NODE_V8_COVERAGE` and
`c8 report` afterwards):

```bash
npx c8 --all --src src --reporter=lcov --report-dir coverage/unit node --test test/unit/
npx c8 --all --src src --reporter=lcov --report-dir coverage/api  node --test test/api/
```

`--all` makes c8 list the files no test loaded; without it, name them in
`coverage.files`. Vitest: `vitest run --coverage.provider=v8
--coverage.reporter=lcov --coverage.reportsDirectory=coverage/unit`.

**Python — coverage.py.** One data file per layer, each with a context:

```bash
coverage run --data-file=.coverage.unit --context=unit -m pytest tests/unit
coverage lcov --data-file=.coverage.unit -o coverage/unit/lcov.info
coverage run --data-file=.coverage.int --context=integration -m pytest tests/integration
coverage lcov --data-file=.coverage.int -o coverage/integration/lcov.info
```

`pytest-cov` does the same with `--cov=src --cov-report=lcov:coverage/unit/lcov.info`.

**End to end — Playwright plus the server.** An end-to-end run executes code
in two places, and both count:

- *The browser*: `page.coverage.startJSCoverage()` before each test and
  `stopJSCoverage()` after it (Chromium only), in a fixture that writes the
  raw V8 entries to `coverage/e2e/raw/`.
- *The server* the browser talks to: start it with
  `NODE_V8_COVERAGE=coverage/e2e/server` and stop it cleanly (SIGINT, not
  SIGKILL) so V8 writes its data. Without this the e2e layer shows only the
  client.

Then merge both into one LCOV with monocart-coverage-reports, which reads V8
and Istanbul data, resolves source maps and drops what is not yours:

```js
// mcr.e2e.config.js
export default {
  inputDir: ['coverage/e2e/raw', 'coverage/e2e/server'],
  outputDir: 'coverage/e2e',
  reports: ['lcovonly'],
  entryFilter: { '**/node_modules/**': false, '**/*': true },
  sourceFilter: { '**/src/**': true },
};
```

```bash
npx mcr --config mcr.e2e.config.js
```

A regression campaign that exports LCOV is one more `endToEnd` layer. The
usual pitfall is two runtimes writing different paths for the same file
(a build directory, a container's `/app`): normalise to repository-relative
paths before Tidemark reads them, or the layer names no file and the run says so.

In the Action, collect the layers in earlier steps, put the binary on the
PATH and pass the flag:

```yaml
- run: npm run test:unit:coverage && npm run test:e2e:coverage
- uses: Oneirico/tidemark@vX.Y.Z
  with:
    install: true
- run: tidemark check --coverage
```
