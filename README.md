<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/brand/tidemark-logo-dark.png">
    <img src="docs/brand/tidemark-logo.png" alt="Tidemark" width="420">
  </picture>
</p>

# Tidemark

Ratcheting quality gates for a codebase. Tidemark records the debt a
repository has today — the **tidemark** — and fails any change that rises
above it. The mark may only fall.

It checks what most linters do not: configuration written into code, escape
hatches counted, layers kept apart, errors that fail loudly. It reads
TypeScript/JavaScript, Python, Julia, Bash and Rust, and is one binary for
Linux (x86_64 and arm64, glibc 2.39 or newer: Ubuntu 24.04 and later) and
Apple-silicon macOS.

Why it exists: [ADR-0001](docs/arch/adr-0001-tidemark.md). Adopting it in a
repository: [docs/adopting.md](docs/adopting.md). What changed:
[CHANGELOG.md](CHANGELOG.md). What comes next: the
[issues](https://github.com/Oneirico/Tidemark/issues) — the record, viewed on the project board.

## Use it

Download the binary of a release for your platform —
`tidemark-aarch64-unknown-linux-gnu`, `tidemark-x86_64-unknown-linux-gnu`
(from v0.7.0, #125) or `tidemark-aarch64-apple-darwin` —
and check it against the SHA-256 that `action.yml` records *at that tag*, not
the one beside it on the release. While this repository is private, download
through `gh` instead ([docs/adopting.md §0](docs/adopting.md#0-install-it)):

```bash
V=X.Y.Z T=aarch64-apple-darwin
curl -fsSLO "https://github.com/Oneirico/tidemark/releases/download/v$V/tidemark-$T"
curl -fsSL "https://raw.githubusercontent.com/Oneirico/tidemark/v$V/action.yml" | grep -Eo "[0-9a-f]{64}  tidemark-$T\$" | shasum -a 256 -c
chmod +x "tidemark-$T" && mv "tidemark-$T" ~/.local/bin/tidemark

tidemark report            # everything, never fails
tidemark init              # adopt: starter config + today's debt in .tidemark/
tidemark check             # the gate: exit 1 on anything above the mark
```

Or build it: `cargo build --locked --release` in `rust/` (the toolchain is
pinned in `rust/rust-toolchain.toml`; a C compiler is needed for the grammars).
v0.5.0 is the first release of the binary. The releases up to v0.4.0 were
the JavaScript version, run with `npx github:Oneirico/tidemark#v0.4.0` on
Node 20+; this README describes the binary.

| Command | Does |
|---|---|
| `check` (default) | Fails (exit 1) on a finding that is new since the baseline, or a measured one (a file's length) that grew |
| `report` | Same run, never fails; new findings tagged |
| `baseline` | Lowers the mark to what is left. Shrink-only; `--accept-new` raises it, visibly, in the baseline's diff |
| `init` | Writes a starter `.tidemark/config.json` naming every check, records the first baseline, suggests your own domains. `--own-domain a.com,b.com`; `--force` to start over |
| `checks` | Lists the checks and the practice each serves |
| `hook edit` / `hook stop` / `hook write` | Claude Code's hooks: the changed files after each edit, the full check before the agent stops, and new Markdown outside `documents.homes` refused before it is written; exit 2 hands the findings to the agent. `init --agent-hooks` writes them into `.claude/settings.json`: [docs/adopting.md §7](docs/adopting.md#7-the-code-health-loop-an-agent-a-story-a-feature) |
| `schema` | Prints the config's JSON Schema (also at `schema/config.schema.json`) |
| `mutate` | Plants a bug under each test that pins source text, runs that test file alone in a throwaway copy, and ratchets the survivors. Runs your own test commands, on a schedule: [docs/mutate.md](docs/mutate.md) |

The fleet sweep — every repository a GitHub App can see, read-only, one JSON
report each — is not a command of the binary but a script around it in this
repository, `node src/sweep/main.mjs --org <org>`: [docs/sweep.md](docs/sweep.md).

Options: `--root <dir>` · `--format text|json|sarif` · `--output <file>` · `--only <id,id>` ·
`--import <tool.sarif>` (repeatable) — another tool's findings, ratcheted the same way ([docs/wrapped-tools.md](docs/wrapped-tools.md)).

For a feature built over several pull requests, and for an agent while it edits:

| Option (`check`, `report`) | Judges |
|---|---|
| `--base <commit>` | Against the mark *as it stood at that commit* — Tidemark's findings on that tree, by today's config — not the baseline file. Catches what a feature adds a little per story: a file growing into a God Class, a copied helper, a new cycle. Imported tools are judged against the baseline file as committed then. `report` and the JSON also list the **hotspots**: the files changed in most commits since, with their size and complexity, and the **tests that follow the code**: assertion literals rewritten with nearly every change to their subject |
| `--changed` | Only the files that differ from `HEAD` (or from `--base`), tracked or new, with the checks that read one file at a time — fast enough for an edit hook. Short text: one line per thing to fix |

Both read the repository's history with git's object reads only (nothing in
the working tree is diffed, so no filter or hook of the repository runs) and
judge only what git tracks or would track: an ignored build output is not in
any commit. The JSON says what was judged against: `"mark": { "kind": "commit", "commit", "ref" }`
or `{ "kind": "baseline", "path" }`.
Exit codes: `0` clean · `1` above the mark · `2` usage or config error.

### In CI

```yaml
- uses: Oneirico/tidemark@vX.Y.Z       # pin a release tag (or its commit); let Dependabot move it
  with:
    sarif: true                         # findings inline on the PR (needs code scanning)
    osv: true                           # + vulnerable dependencies, ratcheted
    osv-version: "X.Y.Z"                # pinned, and verified against
    osv-sha256: "…"                     # the release's published checksum
```

The Action needs no Node and no Rust on the runner (Linux x86_64 or arm64 —
x86_64 from v0.7.0, #125 — or Apple-silicon macOS). It downloads the `tidemark` binary of the
release it is pinned at, through the API with its `token` input (the job's
token by default; a private Tidemark needs one that can read it,
[docs/adopting.md §4](docs/adopting.md#4-gate-in-ci)), and refuses it unless
its SHA-256 is the one committed in `action.yml` at that tag, so a replaced
release asset does not run. Inputs: `root`, `command` (`check` or `report`),
`sarif`, `import`, the wrapped tools below, `token`, and `source: true` (build
from the action's own checkout instead of downloading a release).

To run Tidemark yourself in a later step — say, a tool that reads its JSON —
install it and run nothing (#68). The binary is verified the same way:

```yaml
- uses: Oneirico/tidemark@vX.Y.Z
  with:
    install: true                       # tidemark on the PATH; no gate, no upload
    source: true                        # while Tidemark is private: see below
- run: tidemark report --format json --output tidemark.json
```

**While this repository is private**, its release assets cannot be
downloaded without a token that can read it, and the Action's download has
none. A job without such a token sets `source: true`: the runner already holds
the action's checkout (once *Settings → Actions → General → Access* lets the
organisation's workflows use it), and the binary is built from it, `--locked`,
in a few minutes, fetching rustup by checksum and the locked crates.

osv-scanner, gitleaks and jscpd can run inside the Action (Linux runners) at a
version you pin and a checksum it verifies; Semgrep runs Tidemark's pack with a
semgrep you install; any other tool's SARIF goes in through `import`:
[docs/wrapped-tools.md](docs/wrapped-tools.md).

## The checks

| Check | Finds | Practice |
|---|---|---|
| `config-in-code` | Endpoints (`localhost`, private IPs, in-cluster services, your own domains) and credentials written into code; env reads that silently fall back to a deploy-specific value; branching on an environment's name | [12-factor III](https://12factor.net/config), [separate config from code](https://github.com/pragmint/open-practices/blob/main/practices/separate-config-from-code.md) |
| `env` | Variables read but missing from the nearest `.env.example`; reads outside the declared config boundary | 12-factor III |
| `escape-hatches` | `# noqa`, `type: ignore`, `@ts-ignore`, `eslint-disable`, `any`, skipped and `.only` tests — counted, so the count can only fall | Automate coding standards |
| `size` | Files over 400 code lines; functions over 80 in Python, TS/JS and Julia — growth of an over-limit one fails | Refactor; reduce coupling |
| `complexity` | Per function in Python, TS/JS and Julia: cyclomatic complexity over 15, control blocks nested over 4 deep, a *bumpy road* (two or more top-level statements each nested 2 deep), over 5 parameters, a condition with over 2 boolean operators. Each message says what to do; a function over a limit fails again when it gets worse. Every function also gets a report-only [health score](docs/health.md), 1–10, with its deductions | Refactor; CodeScene's code-health smells (Complex Method, Deep Nesting, Bumpy Road, Excess Function Arguments, Complex Conditional) |
| `error-handling` | `except Exception`, handlers that swallow (`pass`, empty `catch {}`), mask the failure with a default (`catch { return [] }`), or only log and rethrow — a documented one counts lower | Fail loudly, fail closed |
| `layers` | Imports that cross a boundary *you* declare | Functional core / imperative shell; loose coupling |
| `cycles` | Modules that import each other, directly or round a loop — one finding per cycle | Reduce coupling between abstractions |
| `calls` | A call (`fetch(`, `prisma.`, `os.environ`) made outside the files *you* allow it in | Decouple from third parties; one place per concern |
| `hidden-unicode` | Bidirectional overrides, Unicode tag characters and zero-width characters — in code and in the files agents load as instructions (`AGENTS.md`, `CLAUDE.md`, `.cursor/rules/**`) | Trojan Source (CVE-2021-42574); prompt injection |
| `test-count` | A test file's number of tests falling — a test deleted to get to green | Implement TDD; automate test checks |
| `test-assertions` | Tests that assert nothing, or only what cannot fail (`toBeDefined()`, `assert True`) | Consistent testing strategy |
| `stubs` | TODO/FIXME left in runtime code (medium beside auth or validation), not-implemented raises, empty bodies | Decisions deferred into production |
| `comment-narration` | Comments that narrate history ("no longer … since #412", "this used to …"), cite an issue as the reason ("#123: …"), or defend a decision ("deliberately") — counted per file, never one instance; upstream-bug references and licence headers pass | Comments say why the code is so; the history is in git |
| `source-pins` | A test that reads one production file as text and asserts it *contains* something — it passes when the line becomes conditional. Bans (`doesNotMatch`) and walks over a whole tree are guardrails and pass | Test behaviour, not spelling ([ADR-0002](docs/arch/adr-0002-hollow-tests.md)) |
| `dark-tests` | Tests skipped unless an environment variable is set that no CI file names — they run nowhere | Automate test checks |
| `test-tautology` | An expression asserted equal to itself, a constant to its own literal, a golden fixture the test rewrites when missing | Tests that can fail |
| `test-mirror` | An expected value written as the body of the function the test calls (it agrees with any bug in it); tests in one file whose bodies differ only in short literals (one table-driven test says it once); more than 20 snapshot assertions in a test file, or snapshots over 50 lines — both measured | Tests constrain the code |
| `test-mocks` | A test that mocks what it tests (`vi.mock` of its own module, `patch` of the function it calls), whose only assertions are on mocks, or whose file averages more than three mocks a test. Mocking an HTTP client or a database passes | Mock infrastructure, not the unit under test |
| `test-sleeps` | Fixed sleeps in tests (`setTimeout` promises, `waitForTimeout`, `time.sleep`) | Wait for the condition |
| `test-only-code` | Runtime modules that only tests import | Dead code kept alive by its suite |
| `tag-dispatch` | One vocabulary of tags (`copy/fork/snapshot`, `js/py/jl`) switched on across files — `===` ladders, `switch`, `match`, `in (…)`, and per-member tables keyed by it in several files — graded by spread: low from 3 sites in 2 files, medium 6 in 3, high 12 in 6. Grouped by tags, not by the subject's name. One registry table is credited as the cure; `allow` names a sanctioned convention with its reason | Build on an interface; Replace Conditional with Polymorphism |
| `doc-homes` | Markdown outside the closed list of globs in `documents.homes` — an agent's brief, draft or salvaged notes — wherever `exclude` says; `hook write` refuses the file before it is written. Nothing without `homes` | Documents have homes |
| `single-implementation` | An interface, abstract class (TS, Python `ABC`), trait or Julia abstract type with one implementation; a top-level function that only passes its arguments to one other call and that one call site calls. Counted across files, tests included, so a seam with a test double passes. **Report-only**: shown and baselined, never failing, until `ceiling` is set and the count passes it | Abstraction when it is needed (YAGNI) |
| `decision-records` | Over `documents.decisions`: a record whose body opens "Superseded by ADR-N" while its status is Proposed or Accepted; a supersede that the other record does not name back (by link, path or number); two records with one number; a record over `maxBytes` (40,000) or `maxAmendments` (3). With `--base`, **report only**: records Proposed longer than `proposedDays` (30), and a commit that accepted `acceptedAtOnce` (5) or more at once A `layers` or `calls` rule may name the record it enforces (`"decision": "docs/arch/adr-3.md"`): a rule naming a record that is gone, superseded, rejected or deprecated fails (`stale-enforcement`); with `unenforced: true`, each accepted record no rule names is reported, never gating (`unenforced`), unless it says `Enforced: no — <why>`. | A decision record says what its status says (`docs/research/agent-slop.md` §4) |
| `doc-overlap` | Markdown files that restate each other (8-word phrase containment of the smaller, 30% by default; one finding per pair), fenced code copied from a source file, and documents no link reaches (report-only; with `orphanDays` and git, only those untouched that long). Every `.md` is read, whatever `exclude` says; `ignore` leaves some out, and so do archived changes (`documents.changes`). A live delta restating a spec or another delta, a fenced block in another language than the file it matches, and a source's comments are not compared; specs, live changes, `.claude/**` and a mirror's copies need no link. `templates` and a `mirrors` list (generated copies, which may only shrink) pass | Say a thing once; link, don't copy |
| `spec-folding` | A live spec change (`documents.changes`) whose every delta, a section at a time, is at least `containment` % (default 90) in the specs by 8-word shingles: folded but not archived. With `staleDays`, and git, a live change no commit has touched for that many days before HEAD's. **Report-only** | Specs are the current truth; a change ends archived |
| `decision-claims` | A path, `npm run` script, `make` target, `just` recipe, crate binary, package (an install command, `@scope/name`, a registry link) or config key (`keys`) that an accepted decision record's *Decision* section names and the tree or its manifests no longer have. Reads the records `documents.decisions` names; a rejected option, a name the decision removes, and a rename linked to its new name pass | Documentation that stays true |
| `doc-claims` | The same names, and the commands a fenced shell block or a code span runs (`make x`, `just x`, `cargo run --bin x`, `node scripts/x.mjs`, `./x.sh`; a runner the repository has no file for is not judged) and the paths a Mermaid diagram's nodes name, in the documents people and agents act on: the agent instruction files (`AGENTS.md`, `CLAUDE.md`, `.claude/skills`, `.github/copilot-instructions.md`, … at any depth), the root `README.md`, and the specs `documents.specs` names (`files` replaces the list). Not read: decision records, spec changes, generated documents, changelogs. A name said to be absent ("no `x/`") or another's ("every product's `x/`") passes | Documentation that stays true |
| `doc-links` | A relative link or image in any Markdown file whose file the tree does not have (`missing-file`, `missing-image`), or whose `#anchor` its target has no heading or HTML `id` for (`missing-anchor`, GitHub's slugs). Not judged: URLs, mail, templates, submodules, a docs site's extensionless `/page` some folder has, archived spec changes. `ignore` leaves documents out; `images: false` turns images off | Documentation that stays true |
| `requirement-ids` | With `ids` set (a pattern, `\bREQ-\d+\b`): a test naming an id no spec in `documents.specs` has (`unknown-requirement`), and, report-only, a requirement — an id in a spec's heading or list item, outside a removed section — that no test names (`untested`). Off until `ids` is set | Specs and the tests that prove them |
| `dead-policy` | A path in `CODEOWNERS` (root, `.github/`, `docs/`), a `.gitattributes`, or an ignore list named in `files` that matches no file: an owner or rule left behind by a rename. Only a pattern with a `/` is judged; `*.png` or `dist` is policy for whatever comes. Negations, classes and submodules are not | Policy that still applies |
| `versions` | With `sources` set (a file, and optionally a pattern whose first group is the version; without one, a manifest's own `version`): a source that disagrees with what most sources say (`disagrees`), or that reads nothing (`unread`). Off until set | One version, wherever written |
| `flags` | With `defined` (JSON files whose top-level keys are the flags) and `read` (a pattern over code, comments blanked, whose first group is a flag read): a flag no code reads (`unread`) and a flag read that no file defines (`undefined`). Off until both are set | Configuration as an interface |
| `pairs` | With `rules` set (each a `name` and two sides, `a` and `b`, each `files` globs and a `names` pattern read from paths or text, optionally `within` one block, such as a YAML mapping's or a dict literal's keys): a name on side `a` that side `b` does not have (`unpaired`), keyed by rule and name; the paired count per rule is a floor that may not fall. Off until set | What comes in pairs stays paired |

Findings under tooling paths (`dev/`, `scripts/`, `infra/`, …) drop one
severity: they run on an operator's box, not in the product.

`source-pins` and `dark-tests` are measured: a new pin on an already-pinned
file, or a new test behind an unset variable, is growth and fails.

Two checks bend the ratchet. `test-count` keeps a **floor** per test file: the
count may rise freely (the floor follows it on `baseline`), and a fall fails
until `baseline --accept-new` records it in a reviewed diff. And a high
`hidden-unicode` finding is never recorded by `--accept-new`: remove the
character, or waive the line with a reason.

## Configure it

`.tidemark/config.json` — everything that names *your* repository lives here,
never in Tidemark:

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
path, never a silent default. `"$schema"` gives your editor completion.

`documents` says which Markdown files are decision records, specs and spec
changes, the words your records use for a status, and where Markdown may live
(`homes`, read by `doc-homes`; `generated` lists Markdown a generator writes),
for the document checks (ADR-0003 §7). Every Markdown file is read whatever
`exclude` says:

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

### Waivers

```python
except Exception:  # tidemark: allow error-handling the cache is optional; absence is normal
```

`tidemark: allow <check> <reason>` on the line, or alone on the line above.
The reason is required — a bare waiver is itself a finding. A linter's own
suppression does not waive Tidemark; that comment is one of the things it
counts. The JSON report carries each rule's waiver rate; past ~10 % the text
report warns that the rule, not the code, is probably wrong.

## Develop

```bash
cd rust
cargo test                                  # the binary's tests
cargo clippy --all-targets -- -D warnings   # lints, as CI runs them
cd ..
npm test                 # the sweep's tests (node --test); Node 20+
npm run check            # Tidemark gates itself: the binary, built from rust/
npm run precommit:check  # cargo test, npm test and the gate — before every push
```

Rules for changes here: [AGENTS.md](AGENTS.md). How to propose one:
[CONTRIBUTING.md](CONTRIBUTING.md). A vulnerability: [SECURITY.md](SECURITY.md), never
a public issue.

## Licence

Apache-2.0: [LICENSE](LICENSE), with [NOTICE](NOTICE). The grammars under
`rust/vendor/` keep their own licences. Why this licence:
[ADR-0004](docs/arch/adr-0004-licence.md).
