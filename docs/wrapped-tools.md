# Wrapped tools

Wrap, don't rewrite (ADR-0001 §2.4). Where a maintained tool already does a
job, Tidemark reads its SARIF and puts the ratchet on top: the tool's findings
today are the mark, and only new ones fail. Each tool is its own check,
`sarif:<driver name>`, with its own baseline entries — a run that does not
import a tool leaves that tool's entries alone.

```bash
tidemark check --import semgrep.sarif --import bandit.sarif
```

One file to each `--import`: a comma-separated list is read as one file name
and fails with "No such file or directory".

| SARIF says | Tidemark uses |
|---|---|
| `runs[].tool.driver.name` | the check: `sarif:semgrep-oss`, `sarif:gitleaks` |
| `ruleId` | the rule |
| `partialFingerprints` | the key: the first by name that has a value, else the flagged source line's text, never its number. For a secret scanner, [the commit or a hash of the line](#gitleaks--secrets-25) |
| `security-severity`, else `level` | the severity: [the order](#severity) |

Per tool, in `.tidemark/config.json`:

```json
"sarif": {
  "osv-scanner": { "severity": { "GHSA-xxxx-yyyy-zzzz": "low" }, "exclude": ["vendor/**"] },
  "semgrep-oss": { "noAccept": true }
}
```

Waive one result like any finding: `tidemark: allow sarif:<driver> <reason>`
on its line, or alone on the line above.

### Severity

The first of these that says something decides:

| | Source | Severity |
|---|---|---|
| 1 | `sarif.<driver>.severity` in the config, by rule id | as written |
| 2 | The driver is a secret scanner: its name holds `gitleaks`, `trufflehog` or `detect-secrets` | high, whatever the tool wrote (#195) |
| 3 | `properties.security-severity` of the rule, else of the result | ≥ 7 high, ≥ 4 medium, else low |
| 4 | The result's `level` | `error` high, `warning` medium, `note` and `none` low |
| 5 | The rule's `defaultConfiguration.level` | the same |
| 6 | Nothing | medium: SARIF's default level is `warning` |

A secret scanner is apart because gitleaks writes neither a level nor a score:
by SARIF's default every leaked key would be medium, and a rule such as "no
high findings" would pass over it. To lower one rule of such a tool, name it
under row 1; a level in its SARIF does not.

Severity is a label: `check` fails on any new finding, whatever its severity.
It sorts the report and is what the counts in `checks` and `totals` are by.

### A tool that ran and found nothing

Every run in an imported file is a check in the report, results or none. In
the JSON, `"sarif:trivy": { "high": 0, "medium": 0, "low": 0, "new": 0 }`
under `checks` says Trivy ran and is clean; a tool that was not imported has
no key there. A program that reads the report can tell the two apart, so have
the tool write its SARIF even when it finds nothing.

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

**Import one tool for vulnerable dependencies, not two** (#198). Trivy's
`vuln` scanner reads the same lockfiles against much the same advisories. Each
tool is its own check, so a vulnerability both report is two findings, one
under `sarif:osv-scanner` and one under `sarif:trivy`: on a pilot the two gave
121 and 94 findings, largely the same ones. `totals` then counts each twice.
Tidemark does not match them: the tools often name one vulnerability
differently (`GHSA-…` and `CVE-…`), and telling that they are one needs the
advisory's aliases.

- Use osv-scanner for dependencies: it is the one the Action installs.
- Run Trivy for what osv-scanner does not read, with its vulnerability scanner
  off: `trivy fs --scanners misconfig --format sarif --output trivy.sarif .`
  for Dockerfiles and infrastructure as code. Its `secret` scanner overlaps
  gitleaks the same way.
- If both are imported anyway, read the counts per check (`checks` in the
  JSON) and never add `sarif:osv-scanner` to `sarif:trivy`.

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

A secret's key (#201) is a hash of the flagged line's text, `#` and 16 hex
digits: the line holds the secret, and a key is written into the baseline and
every report. Two secrets of one rule in one file are two entries, another
secret in the place of one is new, and a line that only moved is not. A secret
gitleaks found in history is keyed by the commit it names. gitleaks'
fingerprints are not used otherwise: reading files it writes them all empty,
and the first by name is the commit's author.

### jscpd — duplicated code (#50)

Copy and paste is the drift an agent adds most easily: it writes the helper it
needs again rather than finding the one the last story wrote. jscpd finds
duplicated blocks across 200+ languages. Since v5 it is one self-contained
binary (no Node.js, no npm dependencies) with its own SARIF reporter, so
Tidemark reads its output as it is — no converter.

**Which to use.** Tidemark's own `duplication` check (on by default, see
[the checks](checks.md)) is the first line: it runs on every runner and
locally, needs nothing downloaded, and reads the languages Tidemark has packs
for, comparing whole function bodies. jscpd stays beside it, off unless asked
for, for what the native check does not read: languages without a pack, and
copies that are not a function's body (a block of statements pasted into the
middle of another function, top-level code, markup). Run both and a copied
function in a pack's language is reported twice, once by each; raise jscpd's
`--min-tokens` or narrow it with `--format` to the languages Tidemark lacks.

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

**From the command line** (#197), outside the Action, SARIF needs two things
together:

```bash
ENABLE_SARIF=1 GITHUB_AUTH_TOKEN="$TOKEN" scorecard \
  --repo=github.com/<owner>/<repository> \
  --format=sarif \
  --policy=scorecard-policy.yml \
  > scorecard.sarif
tidemark check --import scorecard.sarif
```

- `ENABLE_SARIF=1`: without it the run ends with "unknown flag: --policy".
- `--policy`: SARIF reports a check that scores under its policy, so there is
  no SARIF without one. The run ends with "missing policy for check: …".

The run is then of the checks the policy names and no other, so `--checks` is
not needed. Given, it may only name checks the policy has: one it does not
have ends the run with "checks don't have policies".

The policy gives each check the score it must reach:

```yaml
# scorecard-policy.yml
version: 1
policies:
  Token-Permissions:   { score: 10, mode: enforced }
  Pinned-Dependencies: { score: 8,  mode: enforced }
  Dangerous-Workflow:  { score: 10, mode: enforced }
  Binary-Artifacts:    { score: 10, mode: enforced }
```

The check names are Scorecard's, with their hyphens. A Scorecard finding names
no file: its location reads "no file associated with this alert".

SARIF does not carry the scores: a check at 9 and one at 3 are each one
finding or none, by the policy. The thresholds are therefore the policy's to
set. The score of each check (0 to 10) is only in Scorecard's own
`--format=json`, which Tidemark does not read.

## Dead code: knip, vulture and cargo udeps (#95)

An agent leaves its abandoned attempts behind: a file nothing imports, an
export nobody calls, a dependency it added and then stopped using. Finding
them needs a reachability analysis of the whole project, which these three
tools already do; Tidemark only ratchets what they report. (Its own
`test-only-code` check covers one narrow case.) Run them as earlier steps and
import the files:

```yaml
- uses: Oneirico/tidemark@v0.4.0
  with:
    import: |
      knip.sarif
      vulture.sarif
      udeps.sarif
```

Import a file only when its tool finished. Each recipe fails its step on a
crash instead of writing a report with no results, which would read as "all
dead code is gone".

Reachability tools cannot see what is reached by name at run time (reflection,
plugin registries, framework hooks). Tell the tool about those in its own
configuration, as below; keep Tidemark waivers for the odd one left over.

### knip — unused files, exports and dependencies (JavaScript, TypeScript)

knip writes SARIF itself (`--reporter sarif`). Pin it as a dev dependency, so
the lockfile fixes it and everything it brings
(`npm install --save-dev --save-exact knip@6.48.0`), install the project's
dependencies, and run it **from the repository root**: its paths are relative
to where it ran.

```yaml
- run: |
    npm ci --ignore-scripts
    npx --no knip -- --reporter sarif --output-file knip.raw.sarif --no-exit-code --no-progress
    jq '.runs[].results[] |= . + {partialFingerprints: {"knip/v1": .message.text}}' \
      knip.raw.sarif > knip.sarif
```

`--no-exit-code` lets the step pass when knip finds something; a broken
configuration still exits 2. **knip runs the repository's code**: it loads
`knip.ts` and tool configs such as `vite.config.ts`. Give it the same trust as
the test step: no secrets in its environment on pull requests you don't trust.

**Why the `jq` step.** knip's SARIF has no fingerprint, so Tidemark would key
each result on the text of the flagged line. In `package.json` that line holds
the version and the comma: bumping an unused dependency, or adding one after
it, would turn old debt into a new finding. Editing an unused export's
signature would too. knip's message (`Unused export: parseOld`) names the
finding and no line, so use it as the fingerprint. Decide before the first
baseline: changing this later changes every `sarif:knip` key.

The check is `sarif:knip`, and a baseline key is
`sarif:knip|<rule>|<file>|<message>`:

| knip rule | Key's last part (the message) |
|---|---|
| `knip/files` | `Unused file: src/old-v2.ts` |
| `knip/dependencies`, `knip/devDependencies` | `Unused dependency: left-pad`, `Unused devDependency: rimraf` |
| `knip/unlisted`, `knip/unresolved` | `Unlisted dependency: lodash`, `Unresolved import: ./missing.js` |
| `knip/exports`, `knip/types` | `Unused export: parseOld`, `Unused exported type: OldShape` |
| `knip/enumMembers` | `Unused exported enum member: Blue (Color)` |
| `knip/duplicates` | `Duplicate export: parse, default` |

knip's other issue types follow the same pattern, `knip/<type>`. It marks its
findings `error` unless its config says otherwise, so they arrive as `high`;
lower a rule under `sarif.knip.severity`, by the ids above.

False positives belong in `knip.json`: list files the framework loads by
convention under `entry`, and packages used without an import under
`ignoreDependencies`. A Tidemark waiver cannot help with `package.json`, which
takes no comments.

### vulture — unused Python code

vulture has no SARIF output, and we found no published converter to pin. Copy
this script into your repository (say `scripts/vulture_sarif.py`), where it is
reviewed like any other code. It needs only the standard library, runs vulture
with the arguments you give it, and fails if vulture could not read a file or
printed anything it does not recognise.

```python
#!/usr/bin/env python3
"""Run vulture, print its findings as SARIF. Arguments go to vulture."""
import json
import re
import subprocess
import sys
from urllib.parse import quote

LINE = re.compile(r"(.+?):(\d+): (.+) \(\d+% confidence\)")

run = subprocess.run(
    [sys.executable, "-m", "vulture", *sys.argv[1:]],
    capture_output=True, text=True,
)
# 0: nothing found, 3: dead code. A file vulture could not read is only
# reported on stderr when it also found dead code, so check both.
if run.returncode not in (0, 3) or run.stderr.strip():
    sys.exit(f"vulture failed (exit {run.returncode}):\n{run.stderr}")

results = []
for text in run.stdout.splitlines():
    found = LINE.fullmatch(text)
    if not found:
        sys.exit(f"unexpected line from vulture: {text}")
    path, line, message = found.groups()
    words = message.split()
    rule = f"unused-{words[1]}" if words[0] == "unused" else "unreachable-code"
    results.append({
        "ruleId": rule,
        "level": "warning",
        "message": {"text": message},
        # What was found, not where: the key survives edits to the line.
        "partialFingerprints": {"vulture/v1": message},
        "locations": [{"physicalLocation": {
            "artifactLocation": {"uri": quote(path.replace("\\", "/"))},
            "region": {"startLine": int(line)},
        }}],
    })

json.dump({"version": "2.1.0", "runs": [
    {"tool": {"driver": {"name": "vulture"}}, "results": results},
]}, sys.stdout, indent=2)
```

```yaml
- run: |
    pip install vulture==2.16
    python scripts/vulture_sarif.py src tests --min-confidence 80 > vulture.sarif
```

Run it from the repository root with relative paths. vulture only parses the
code; it never imports it. Scan the tests along with the code: a name only the
tests use is otherwise reported as unused.

A syntax error in one file does not make vulture exit with an error when it
also found dead code (it exits 3, as usual), and the names that file used then
look unused. That is why the script treats anything on stderr as a failure.

**`--min-confidence` decides what you get.** vulture 2.16 gives each kind of
finding a fixed confidence:

| Confidence | Findings |
|---|---|
| 100 | unused function parameters, unreachable code |
| 90 | unused imports |
| 60 | unused functions, classes, methods, properties, attributes, other variables |

- **`--min-confidence 80`** (start here) keeps imports, parameters and
  unreachable code. It drops every 60, which is where nearly all dynamic
  Python lands: route handlers, fixtures, `visit_*` methods, `getattr`
  dispatch. It also drops the abandoned function or class, however dead.
  Any value from 61 to 90 gives the same result.
- **`--min-confidence 60`** (vulture's default) finds those too. Expect false
  positives, and name them to vulture:
  `--ignore-decorators "@app.route,@pytest.fixture"`,
  `--ignore-names "visit_*"`, or a whitelist module
  (`vulture src tests --make-whitelist > whitelist.py`, review it, then pass
  `whitelist.py` as one more path; generate it at 60 and keep only the names
  that really are used). The ratchet records what is there today, but each new
  dynamic use will go red until someone names it.

Even at 100 a parameter that an override or callback must accept is reported.
vulture skips names that start with `_`, so rename it `_force` if callers pass
it by position. These settings can live in `[tool.vulture]` in
`pyproject.toml`.

The check is `sarif:vulture`. The fingerprint is vulture's message without the
confidence, so a key survives moved lines and edits around the name:
`sarif:vulture|<rule>|<file>|<message>`. Two unused `force` parameters in one
file share a key with a count of 2.

| Rule | Key's last part |
|---|---|
| `unused-import` | `unused import 'json'` |
| `unused-variable` (parameters too) | `unused variable 'force'` |
| `unused-function`, `unused-class`, `unused-method`, `unused-property`, `unused-attribute` | `unused function 'attempt_two'` |
| `unreachable-code` | `unreachable code after 'return'`, `unsatisfiable 'if' condition` |

All arrive as `medium`; change a rule under `sarif.vulture.severity`.

### cargo udeps — unused Rust dependencies

cargo-udeps prints text or its own JSON, not SARIF, and again we found no
converter to pin. Copy this one (say `scripts/udeps_sarif.py`). It runs
`cargo udeps --output json` with the arguments you give it, and fails when
there is no report, for example because the build broke.

```python
#!/usr/bin/env python3
"""Run cargo udeps, print its findings as SARIF.

Arguments go to cargo, with an optional +toolchain first.
"""
import json
import os
import subprocess
import sys

KINDS = {
    "normal": "unused-dependency",
    "development": "unused-dev-dependency",
    "build": "unused-build-dependency",
}

args = sys.argv[1:]
toolchain = [args.pop(0)] if args and args[0].startswith("+") else []
run = subprocess.run(
    ["cargo", *toolchain, "udeps", *args, "--output", "json"],
    stdout=subprocess.PIPE, text=True,
)
# 0: nothing unused, 1: something is. A failed build also exits non-zero,
# but prints no report.
try:
    report = json.loads(run.stdout)
except ValueError:
    sys.exit(f"cargo udeps gave no report (exit {run.returncode})")
if run.returncode != (0 if report["success"] else 1):
    sys.exit(f"cargo udeps failed (exit {run.returncode})")

root = os.path.realpath(os.getcwd())
results = []
for crate in report["unused_deps"].values():
    manifest = os.path.relpath(os.path.realpath(crate["manifest_path"]), root)
    for kind, rule in KINDS.items():
        for name in crate[kind]:
            results.append({
                "ruleId": rule,
                "level": "warning",
                "message": {"text": f"{rule.replace('-', ' ')}: {name}"},
                "partialFingerprints": {"cargoUdeps/v1": name},
                "locations": [{"physicalLocation": {"artifactLocation": {
                    "uri": manifest.replace(os.sep, "/"),
                }}}],
            })
# udeps lists crates in no fixed order; keep the file stable.
results.sort(key=lambda r: (json.dumps(r["locations"]), r["ruleId"], r["message"]["text"]))

json.dump({"version": "2.1.0", "runs": [
    {"tool": {"driver": {"name": "cargo-udeps"}}, "results": results},
]}, sys.stdout, indent=2)
```

```yaml
- run: |
    rustup toolchain install nightly-2026-11-20 --profile minimal
    cargo install cargo-udeps --version 0.1.61 --locked
    python3 scripts/udeps_sarif.py +nightly-2026-11-20 --workspace --all-targets --all-features > udeps.sarif
```

Run it from the repository root. It needs a nightly toolchain (pin one by
date), and it **builds the project**, so `build.rs` files and procedural
macros run: trust it as far as the build step.

- Keep `--all-targets`. Without it, tests, examples and benches are not built,
  and unused dev-dependencies are not reported.
- Keep `--all-features` if your features can be on together. Without it, an
  optional dependency that the default features leave off is never reported.
  If some features exclude each other, name a set with `--features` instead.
- A dependency used only by doc tests is reported as unused. Tell cargo-udeps,
  in that crate's `Cargo.toml`:

  ```toml
  [package.metadata.cargo-udeps.ignore]
  normal = ["that-crate"]   # also: development, build
  ```

- It misses some unused crates (its README lists which), so a clean report is
  not proof.

The check is `sarif:cargo-udeps`. A key is the manifest and the dependency's
name, so a version change does not make it new:
`sarif:cargo-udeps|<rule>|<path to Cargo.toml>|<name>`.

| Rule | From `Cargo.toml` |
|---|---|
| `unused-dependency` | `[dependencies]` |
| `unused-dev-dependency` | `[dev-dependencies]` |
| `unused-build-dependency` | `[build-dependencies]` |

All arrive as `medium`; change a rule under `sarif.cargo-udeps.severity`. The
results name no line, so a Tidemark waiver cannot reach them; use the ignore
table.

## Any other tool

Run it in an earlier step with SARIF output and pass the file:

```yaml
- run: semgrep scan --config auto --sarif --output semgrep.sarif || true
- uses: Oneirico/tidemark@v0.4.0
  with:
    import: semgrep.sarif
```

### API contracts: OpenAPI with Spectral (#155)

Whether an API contract is well-formed, and whether the code still serves
it, is a tool's job per framework, not something Tidemark's language packs
should learn. Lint the contract with a tool that writes SARIF and import
it: new contract findings gate, the ones you start with ratchet down.
[Spectral](https://github.com/stoplightio/spectral) writes SARIF itself:

```yaml
- run: npx @stoplight/spectral-cli lint api/openapi.yaml --format sarif --output spectral.sarif || true
- uses: Oneirico/tidemark@vX.Y.Z
  with:
    import: spectral.sarif
```

Its findings are the check `sarif:spectral`. Spectral's results carry no
fingerprint, so each is keyed by the text of the line it flags: the key
holds when the contract grows above it, and changes when that line does.
A contract tool that does not write SARIF (a GraphQL schema checker, a
breaking-change differ) needs a small converter to SARIF 2.1.0 first, as
vulture's does above.

A linter reads the description, so it says nothing where there is none.
That part is Tidemark's own: [`http-api`](checks.md#the-rules-of-http-api)
reads the routes the code registers, reports an API with no OpenAPI
description (`undescribed`) and a request body no schema checks
(`unchecked-body`), and judges the paths and methods as registered. Once the
description exists, the linter judges it; where its ruleset covers paths
too, `ignore` those rules of `http-api`.

### GitHub Actions workflows: zizmor and actionlint (#37)

A workflow is code that runs with the repository's token: an action named by
a tag its owner can move, a checkout that leaves its credentials on disk, an
issue title spliced into a shell script. [zizmor](https://docs.zizmor.sh)
finds those; it reads the workflows and `action.yml` files and runs nothing.
It writes SARIF itself. Fetch the release you pin and refuse it unless the
SHA-256 GitHub records for the asset matches (the release page lists it;
zizmor publishes no checksum file of its own):

```yaml
- name: zizmor (pinned, verified)
  run: |
    curl -fsSLo zizmor.tar.gz "https://github.com/zizmorcore/zizmor/releases/download/vX.Y.Z/zizmor-x86_64-unknown-linux-gnu.tar.gz"
    echo "…  zizmor.tar.gz" | sha256sum --check
    tar -xzf zizmor.tar.gz zizmor && rm zizmor.tar.gz
    ./zizmor --offline --format sarif . > zizmor.sarif
- uses: Oneirico/tidemark@vX.Y.Z
  with:
    import: zizmor.sarif
```

```bash
gh api repos/zizmorcore/zizmor/releases/tags/vX.Y.Z --jq '.assets[] | .name + " " + .digest'
```

With `--format sarif` zizmor exits 0 whatever it finds — the gate is
Tidemark's — and non-zero only when it fails, so no `|| true`. `--offline`
runs the audits that need no GitHub token; drop it and pass `GH_TOKEN` for
the online ones (known-vulnerable actions, impostor commits). This
repository's own CI runs it this way over its workflows and `action.yml`.

Its findings are the check `sarif:zizmor`, rules `zizmor/<audit>`
(`zizmor/unpinned-uses`, `zizmor/artipacked`, …), severity from each
result's `level`. zizmor writes no fingerprint, so each is keyed by the text
of the line it flags — usually the step's `uses:` or `run:` line. The key
holds when a job is added above the step, and changes when the step does:
pinning `actions/checkout@v5` to a commit is a fix, not a moved finding. A
finding on a `run: |` block is keyed `run: |`, shared by every block in the
file, so there the baseline counts them rather than telling them apart. Waive
one with `# tidemark: allow sarif:zizmor <reason>` alone on the line above
the flagged one; zizmor's own `# zizmor: ignore[<audit>]` also works, but
Tidemark then cannot count it.

[actionlint](https://github.com/rhysd/actionlint) checks a workflow's syntax,
expressions and `uses:` inputs rather than its security. It has no SARIF
format of its own; its repository ships a Go template that writes one,
`testdata/format/sarif_template.txt` — take it from the tag you pin, and the
binary from that release, checked against its `actionlint_X.Y.Z_checksums.txt`. It exits
1 when it finds something, so let only that through:

```bash
actionlint -format "$(cat sarif_template.txt)" > actionlint.sarif || [ $? -eq 1 ]
```

The template names the tool `GitHub Actions lint`, so its findings are the
check `sarif:github-actions-lint`, rules actionlint's own (`expression`,
`action`, …), keyed by the flagged line's text as zizmor's are.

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
callback's lines are its owner's). Three findings, ratcheted like any other:

| Rule | Severity | Means |
|---|---|---|
| `coverage/uncovered` | medium | no layer ran a line of the function |
| `coverage/end-to-end-only` | low | only `endToEnd` layers ran it: a regression there is found late, far from its cause |
| `coverage/padded` | medium | every test that ran it asserts nothing, or only what cannot fail usefully (`test-assertions`' reading): it raises the coverage figure and constrains nothing |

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

### Coverage padding: which test ran each line (#106)

LCOV adds every test's hits up, so it cannot say which test ran a line.
`coverage/padded` needs a layer that can, named in its `tests`:

```json
"layers": {
  "unit": { "lcov": "coverage/unit/lcov.info", "tests": { "contexts": "coverage/unit/contexts.json" } },
  "node": { "lcov": "coverage/node/lcov.info", "tests": { "v8": "coverage/node/tests" } },
  "e2e":  { "lcov": "coverage/e2e/lcov.info", "endToEnd": true }
}
```

Each test the data names is matched with a test Tidemark reads, by file and
name, and judged as `test-assertions` judges it (its `assertions` helpers
included). A function is padded when every test that ran a line of its body
is one that check reports. The `def` or `function` line itself is left out:
it runs when the module loads, under whichever test loaded it.

A layer without `tests` is **unmeasured**: a function it also runs may be
checked there, so it is no finding, and the report says so — JSON's
`coverage.layers[].perTest` is `false`, and the text report, the gate's
included, ends with `coverage/padded unmeasured in e2e: …`. Per-test data
Tidemark cannot use is an error (exit 2), never a pass: a report written
without contexts, contexts that name no test (only the static one), a test
id no test file answers to, a V8 file naming no test, or offsets past a
file's end (coverage of compiled code, not of the source).

**Python — coverage.py dynamic contexts.** Record the test as each line's
context, and export it as JSON with the contexts (Tidemark reads no SQLite):

```bash
pytest --cov=src --cov-context=test --cov-report=lcov:coverage/unit/lcov.info tests/unit
coverage json --show-contexts -o coverage/unit/contexts.json
```

Without pytest-cov, `dynamic_context = test_function` under `[run]` in
`.coveragerc` does the same (`tests.test_calc.test_add` rather than
`tests/test_calc.py::test_add|run`; both are read).

**Node — V8, one file per test.** `inspector`'s
`Profiler.takePreciseCoverage` returns the counts since it was last taken,
so a hook around each test writes that test's coverage with its name:

```js
// test/setup/per-test-coverage.js — node --import ./test/setup/per-test-coverage.js --test
import { Session } from 'node:inspector/promises';
import { beforeEach, afterEach } from 'node:test';
import { mkdirSync, writeFileSync } from 'node:fs';
import { relative } from 'node:path';

const dir = 'coverage/node/tests';
mkdirSync(dir, { recursive: true });
const session = new Session();
session.connect();
await session.post('Profiler.enable');
await session.post('Profiler.startPreciseCoverage', { callCount: true, detailed: true });
let n = 0;
beforeEach(() => session.post('Profiler.takePreciseCoverage'));
afterEach(async (t) => {
  const { result } = await session.post('Profiler.takePreciseCoverage');
  const file = relative(process.cwd(), t.filePath ?? '');
  writeFileSync(`${dir}/${process.pid}-${n++}.json`, JSON.stringify({ test: `${file}::${t.name}`, result }));
});
```

Each file is `{"test": "<test file>::<test name>", "result": [...]}`, where
`result` is V8's own list of scripts. Offsets must be into the source as
written: plain JavaScript, or TypeScript under Node's type stripping (which
keeps every offset); code compiled before it ran is refused. Playwright's
`page.coverage.stopJSCoverage()` returns the same entries for the browser,
written per test the same way.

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
