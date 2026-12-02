# Agent slop: what it looks like, how to detect it, and what Tidemark should build

*Research and proposal, 2026-11-27. Tracked in #81.*

Each claim is tagged with how it is known:
**[measured]**: a study with a stated method;
**[vendor]**: measured by a company that sells a fix for the problem;
**[practice]**: a well-known engineering write-up or tool documentation;
**[anecdote]**: a blog post, forum thread or one person's experience.

---

## 0. Summary

- The evidence agrees on a direction but not on its size. Agent-assisted code has **more
  duplication and less refactoring** (GitClear [vendor]), **more issues per PR** (CodeRabbit,
  ~1.7× [vendor]), and is linked to **lower delivery stability** (DORA 2024, −7.2% per 25% more AI
  adoption, correlational [measured]). Agent PRs are **merged less often** than human ones
  (AIDev studies [measured]). LLM-written tests tend to assert **what the code does, not what it
  should do** (Konstantinou et al. [measured]).
- **What belongs in Tidemark.** Tidemark *reads what was written*: a scan of a repository's
  files, with no network and no running of the code. Every kind of slop found by reading files
  belongs there, documents included. Only one question here needs the application run: how much
  of it the end-to-end and regression tests really exercise. That evidence is collected by the
  adopter's CI and imported (T10).
- **Tidemark (T1–T9):** the code and test slop it doesn't catch yet (comment narration and decision
  defence, over-mocking, mirror tests, error masking), and a new **document layer** (ADR
  lifecycle, document homes, overlap, specs folded but not archived). The document layer needs a
  Markdown reader, which Tidemark doesn't have, and the right home for each repository's
  conventions in its `.tidemark/config.json`.
- **Test mix needs measurement before targets.** No source gives a measured "healthy" ratio of
  unit, integration, regression and Playwright end-to-end tests (§7). Measure each layer first
  (T10).

Features: §9. Out of scope: §10.

---

## 2. What is known about agent-written code (the evidence base)

| Finding | Source | Kind |
|---|---|---|
| Copy/paste lines exceeded moved (refactored) lines for the first time in 2024. Duplicate blocks of 5+ lines rose roughly 8× year on year; short-term churn rose. 211 M changed lines. | GitClear 2025 report | vendor |
| 2026 follow-up, 623 M changes: duplication +81%; moved code fell from 21% (2022) to 3.8% (2026) of changed lines; "error masking" (defensive code that suppresses unexpected input) +47%; heavy AI users ~25% faster than their past selves. | GitClear, *The Maintainability Gap* (2026), via LeadDev / The New Stack | vendor |
| AI co-authored PRs average 10.83 issues vs 6.45 for human PRs (~1.7×). Logic 1.75×, maintainability 1.64×, security 1.57×; readability the largest gap. 470 PRs; labels not guaranteed. | CodeRabbit, Dec 2025 | vendor |
| Each 25% rise in AI adoption is associated with about 1.5% lower delivery throughput and 7.2% lower delivery stability. | DORA 2024 | measured (survey, correlational) |
| 16 experienced developers on 246 issues in their own repositories were 19% *slower* with AI, while believing they were 20% faster. | METR RCT, July 2025 | measured (small n, early-2025 tools) |
| In 45% of 80 tasks across 100+ models, the code contained an OWASP Top-10 flaw; there was no improvement with newer models. | Veracode 2025 | vendor |
| 576 k samples from 16 models; hallucinated package names are systemic, and the authors list 205 k distinct ones. | Spracklen et al., USENIX Security 2025 | measured |
| ~456 k agent PRs (Codex, Devin, Copilot, Cursor, Claude Code): agent PRs merge less often than human ones; docs/CI PRs merge most, perf and bug-fix PRs least; more review activity *lowers* an agent PR's merge odds. | AIDev dataset and follow-ups (arXiv 2507.15003, 2601.15195, 2601.18749) | measured |
| LLM-generated test oracles mostly capture the *actual* behaviour, not the intended one, unless test or variable names say what is intended. | Konstantinou, Degiovanni, Papadakis 2024 (arXiv 2410.21136) | measured (preprint) |
| LLM tests carry the same smells as human tests (Assertion Roulette, Magic Number), shaped by prompt and context. 20 k suites, measured with tsDetect. | Ouédraogo et al. (arXiv 2410.10628) | measured |
| Models differ widely in comment density (4.4% to 16.4%), and some write about 3× the lines of others for the same tasks. | Sonar, "LLM coding personality" | vendor |
| curl ended its bug bounty in January 2026; about 20% of submissions were AI slop by mid-2025. | Stenberg, *Death by a thousand slops*; The Register | anecdote, from a primary witness |

**What follows for detection:** these are *rates*, so the useful gates are **ratchets and
trends**, not absolute bans. A count that only falls (Tidemark's model, and a code-size
baseline) suits a problem that is "more of the same" rather than a new kind of bug.

---

## 3. Comments that defend decisions

### How it shows up
Agents explain *to the reviewer*, in the code, why their change is right. The comment then outlives the
review. Three shapes, all common in agent-written repositories:

- **History narration**: the comment tells what the code *used to* do.
  `// WHAT THIS ROUTE USED TO BE is the point of #1027.`
  (an upload route); `this used to AWAIT
  /master/import/plan, on #1143's premise` (`interopActions.ts:167`); in `dev/regression/coverage.mjs`:
  *"The listing RECURSES (#4060, integration 2026-11-13). It did not, and 11 of the 17 spec files…"*.
  This is a commit message in the wrong place. It is true on the day it is written and becomes misleading
  once the next change lands.
- **Argument against an alternative nobody proposed**: "deliberately", "on purpose", "rather than
  X", "instead of X", "never Y because". Useful when X is the obvious thing a reader would do;
  noise when X is an option the agent weighed and dropped.
- **Ticket-anchored justification**: an issue number as the reason (`#2766 SO 5`). The reader has
  to leave the code to learn why, and the reason is in the tracker anyway.

The "why, not what" rule (in both AGENTS.md files) does not stop this, because a defence *is*
a why. What makes it slop is that it answers **"why did I change it"** (history, which belongs in
git) instead of **"why is it this way"** (a constraint on the code as it stands now).

### How to tell a defence from a good "why"
| Signal | Good "why" | Defence / narration |
|---|---|---|
| Tense | present ("X must hold because Y") | past ("this used to", "it did not") |
| Subject | the code or a constraint outside it (protocol, law, upstream bug) | the change, the author, the reviewer, the issue |
| Survives the next refactor? | yes, while the constraint holds | no; it describes a diff |
| Can you delete it and keep the knowledge? | no | yes, because `git log -L` / `git blame` hold it |
| Points to | a spec, an RFC, an upstream bug | our own issue tracker, as the whole justification |

### Detection
- **Static:** a comment-level classifier over tree-sitter comment nodes (Tidemark already parses
  them). It flags past-tense narration verbs, dates, issue references used as the predicate
  (`#123:` at the start of a sentence), and rhetorical markers. Score per file and **ratchet the
  density**. Don't ban: a single `#123` pointing at an upstream bug is fine.
- **Git history:** a comment block whose text changes in most commits that touch the function
  (comments tracking diffs), or a comment added in the same commit that removed the code it
  describes ("we no longer do X").
- **Run something (LLM, report-only):** comment–code inconsistency detection. Panthaplackel et al.'s
  just-in-time model reaches F1 ≈ 0.83–0.87 on 40 k Java examples [measured]. LLM detection
  of the Jabrayilzade taxonomy is early work (arXiv 2504.18956) [measured].

### Reliability and false positives
- Reliable: a past-tense narration verb next to an issue reference or a date. It almost never describes the
  current code.
- False positives: "rather than" in a real constraint ("UTC rather than local, the API requires it");
  issue references to *upstream* bugs; licence and attribution headers. The taxonomy study found that
  practitioners disagree on which comment kinds are smells, and only 27% of removal PRs were
  accepted (Jabrayilzade et al. 2024 [measured]). **Ratchet; never block on a single instance.**

### Existing tools
None target defence or narration directly. Related: the inline comment-smell taxonomy (11 types,
2,447 labelled comments; "obvious" is the most common smell [measured]); `eslint-plugin-no-comments`-style
bans (too blunt); SATD detectors for TODO/FIXME (Tidemark `stubs` covers TODO/FIXME).

**Home: Tidemark** (it parses comments in five languages and ratchets per file). Feature T1 (§9.1).

---

## 4. Drifting decision records

### How it shows up
- **Status never moves.** Agents write ADRs as "Proposed" and the code ships without the status
  changing. Or a blanket approval flips them all at once ("consider all ADRs and specs
  approved"), which is honest, but it is a batch acceptance rather than a per-decision one.
- **Superseded, but not marked.** A newer ADR or an amendment says "supersedes", and the old record
  is not changed, or is changed only in a banner.
- **The claims rot.** The ADR names a module, a dependency, a config key or a flow that the code no
  longer has.
- **Amendment accretion.** "Amended 2026-07-…, §3.2 amended …" chains instead of a new record.
  The longest records grow to tens of kilobytes.

### Detection
- **Static (cheap, reliable):** parse the status field. Flag Proposed records older than N days;
  a "superseded by" in the body without a Superseded status; a "supersedes ADR-X" where ADR-X does
  not link back; a duplicate number across tracked *and* untracked files (or claim numbers from the
  index, as with issues); a record over a size budget, or with more than K amendments.
- **Claims that still resolve:** check that every backticked path and every `ADR-NNNN` named in a
  document exists, then extend it to the other names an ADR asserts: a
  package in `package.json`/`pyproject.toml`, an `npm run` script, a config key, a
  module in `modules/README.md`. This is the Tan–Wagner–Treude approach (extract code-element
  references with regular expressions and match them against the code). Most of 3,000+ projects had
  at least one outdated reference at some point, and up-to-dateness is 39% of documentation issues
  (Aghajani et al., cited there) [measured].
- **Git history:** last-touch date of the ADR against the churn of the paths it names. An ADR last
  edited 3 months ago whose named modules saw 200 commits since is a review candidate, not a
  failure.
- **Run something (LLM, report-only):** decision-violation detection. Su et al. (ICSA 2026
  Distinguished Paper; 980 ADRs from 109 repositories) find LLMs useful for explicit, code-level
  decisions and weak for deployment or organisational ones [measured]. It can be an on-demand
  review tool, never a gate.

### False positives
"Proposed" is legitimate while a decision is under review. That is why the gate uses age and is
report-only above a threshold. "Superseded in part" is a real state, so offer `Partially superseded by`
as a status value instead of guessing. A path that has been renamed is drift, not a false positive.

### Existing tools
adr-tools (`adr new -s N` rewrites the old record's status) and log4brains (statuses; records are
immutable apart from status) [practice]; Fowler's ADR bliki entry. ArchUnit, dependency-cruiser
and Tidemark `layers`/`calls` enforce the *code* side of a decision, as fitness functions. None of
them reconcile the record's status with the repository.

---

## 5. Document sprawl

### How it shows up
Each agent session writes a plan, a summary, a brief or a "salvaged" copy. Nothing deletes them.
Docs restate other docs, so two copies drift and an agent reads the wrong one.

### Detection
- **Static:** shingle *containment* (not Jaccard, so a short doc inside a long one shows up) between
  Markdown files, ratcheted by pair count. A declared-mirror list (`source → copy`, with the
  generator that writes it) exempts generated copies. That list may only shrink.
- **Doc homes:** a closed list of where Markdown may live (module READMEs, `docs/arch`,
  `docs/playbook`, `docs/kb`, `openspec/`, …). A new `.md` elsewhere fails, and a Claude Code hook
  stops the write before it happens.
- **Orphans:** a doc with no inbound link from any index, README, AGENTS.md or other doc, and no
  edit in 90 days. Report-only.
- **Docs that restate code:** fenced code blocks whose shingles match a source file. The doc will
  drift from the code it copies; link to the code instead. Swimm's "smart tokens" do the same
  coupling commercially [vendor].
- **Budget:** Markdown bytes per source byte, and live OpenSpec bytes. Trend-report it; never fail
  on it.
- **Folded but not archived (offline):** a live change whose every spec delta is ≥ 90% contained in
  `openspec/specs/` has been folded. This needs no GitHub, so it also answers when `gh` is missing.

### False positives
Generated mirrors (handled by a declared list); a live change's delta overlapping current specs is
*expected* while the change is open, because a MODIFIED block restates the whole requirement (that is
why the threshold is ≥ 90% containment of *every* delta, and the result is a candidate, not a
failure); templates; evidence.

### Existing tools
Vale (prose style), lychee and markdown-link-check (links). For API docs, Khan & Uddin's five smells (Bloated, Excess Structural Info,
Tangled, Fragmented, Lazy; BERT F1 0.75–0.97 on their benchmark, weaker elsewhere) [measured]. None
of them detects overlap between documents or unconsolidated plans.

---

## 6. Tests written for the sake of tests

### How it shows up
Tests that cannot fail; assertions of what the code returns today (the oracle problem above);
tests that rebuild the implementation in the test (mirror tests); mocking the unit under test, or so
much around it that only the mocks are tested; snapshot spam; near-duplicate tests that differ in a
literal; coverage padding (calling code with no meaningful assertion); sleeps; skipped tests nobody runs.

### Detection, and what Tidemark already does
| Slop | Detection | Tidemark today |
|---|---|---|
| No assertion, or one that cannot fail | AST: test body without an assertion; `assert True`; `expect(x).toBeDefined()` on a constructor result | **`test-assertions`** |
| Tautology, a value against itself, a regenerated golden file | AST | **`test-tautology`** |
| Pin on source text | AST | **`source-pins`** |
| Fixed sleeps | AST | **`test-sleeps`** |
| Tests that run nowhere | CI config vs env gates | **`dark-tests`** |
| Tests deleted to go green | per-file count floor | **`test-count`** |
| Test-only production code | import graph | **`test-only-code`** |
| Tests that do not detect bugs (pseudo-tested code) | mutation testing; extreme mutation (Descartes: method bodies emptied, no test fails) [measured] | **`tidemark mutate`** |
| Over-mocking | count of patches/mocks per test; mocking the module under test; a mock asserted only against itself (`assert_called_with` as the only assertion) | not yet; T2 (§9.1) |
| Mirror tests | the test recomputes the expected value with the same expression as the code (expression similarity between the assertion's expected side and the function body) | not yet; candidate for Tidemark |
| Duplicate tests | near-identical test bodies (AST hash after literal normalisation) | not yet (jscpd is often told to exclude tests) |
| Snapshot spam | snapshot count and size per file, ratcheted; snapshots updated in the same commit as the code with no other test change | partly (golden fixtures in `test-tautology`) |
| Coverage padding | lines covered only by tests with no assertion on their result; needs coverage with per-test contexts (§7) | not yet |
| Co-change mirror (git) | a test file changed in ≥ 90% of its subject's commits, with assertion literals changed each time, so the test follows the code instead of constraining it | not yet; Tidemark has the git layer (`git/`, hotspots) |

### Reliability
The static checks Tidemark ships are high-precision. Over-mocking needs a role-aware threshold:
Spadini et al. found developers mock infrastructure (databases, web services) and avoid mocking
domain classes, and that mocks are rarely removed once added [measured]. So "patches a domain
module" is a better signal than a raw count. Mutation testing is the only *behavioural* answer to "can
this test fail", which is why `tidemark mutate` matters more than any static count. Fowler: high
coverage is too easy to reach with low-quality tests; be suspicious of numbers near 100%
[practice].

### Existing tools
tsDetect (21 Java test smells), PyNose (Python test smells), Stryker / PIT / mutmut / cargo-mutants,
Descartes, `eslint-plugin-jest` (`expect-expect`, `no-large-snapshots`), Jest's `--ci` (no snapshot
writes in CI). Snapshot testing study: 340 repositories plus a 60-developer survey report review load,
false positives on intentional change, and flakiness (arXiv 2610.29549) [measured].

---

## 7. Test mix: unit, integration, regression, end-to-end

### First, the words
- **Unit / integration / e2e are about scope** (how much real system a test runs). Google's version
  separates *size* (resources: one process, one machine, anything) from *scope* [practice].
- **"Regression" is about provenance, not scope.** In a product team it often means the *release*
  regression (a Playwright or agent-run e2e campaign). In the literature it often means "a test
  added with a bug fix". Measure the two separately: the second is a git question (tests added in a
  `fix(#N)` commit whose issue is labelled a bug).

### What "healthy" means: no measured ratio exists
- Pyramid (Cohn; Fowler 2012; Vocke's *Practical Test Pyramid* 2018): many small, fewer large
  [practice]. The often-quoted 70/20/10 is a secondary rule of thumb, and I could not trace it to a
  measured source.
- Testing trophy (Kent C. Dodds, 2018): static base, *mostly integration*, few e2e. It is an
  return-on-investment argument, not a measurement [practice].
- Google's coverage guidance: 60% "acceptable", 75% "commendable", 90% "exemplary"; per-commit 90%
  lower bound, 99% reasonable; no top-down mandate (Arguelles, Ivanković, Bender 2020) [practice]. The
  2014 median project coverage at Google was 78% [measured]; the FSE 2019 paper describes coverage as
  opt-in and per project [measured].
- **Recommendation:** don't set ratio targets. Report three numbers that point at a decision:
  1. **Uncovered by any layer**: code no test runs.
  2. **Covered only by e2e**: code whose only safety net is the slowest, flakiest layer. A drop
     in unit or integration tests shows up here first.
  3. **Changed lines covered** (diff coverage) per layer, which is the per-commit number Google uses.

### How to attribute coverage to a layer (concretely)
1. **Declare each suite's layer** where suites are already declared: a suites manifest
   gains `"layer": "unit" | "integration" | "e2e"` per suite (a module can have several). That
   keeps one source of truth.
2. **Run each layer with coverage into its own directory**, in a format that merges:
   - Node `node:test` / Vitest: `NODE_V8_COVERAGE=cov/unit/raw` (or `c8`, or `vitest --coverage
     --coverage.provider=v8`). This is raw V8 JSON.
   - pytest: `coverage run --context=unit` or `pytest-cov --cov-context=test`. coverage.py's
     **dynamic contexts** record *which test* ran each line in its SQLite data file
     [practice]. That is also what coverage-padding detection needs.
   - Playwright: **browser side** via `page.coverage.startJSCoverage()` / `stopJSCoverage()`,
     which is **Chromium only** [practice]. Collect it in a fixture and write raw V8 entries with
     source maps. **Server side** (the Next.js or Node BFF the e2e run hits): start the server with
     `NODE_V8_COVERAGE=cov/e2e/server` and stop it cleanly so V8 flushes. Without this, e2e coverage
     shows only the client.
   - Julia: `Pkg.test(coverage=true)` produces `.cov` files; convert them to LCOV with Coverage.jl.
3. **Merge with monocart-coverage-reports** (one tool for V8 and Istanbul, with `inputDir` per layer,
   `entryFilter`/`sourceFilter` to drop `node_modules`, and source-map resolution) [practice]. Then
   emit LCOV per layer *and* merged. The known pitfall is two runtimes with different source paths;
   normalise to repository-relative paths before merging [anecdote, DEV write-up].
4. **Compute the per-line matrix** (unit × integration × e2e) from the per-layer LCOV, and report
   per module: % covered by each layer, % covered only by e2e, % covered by none. Hosted
   equivalents: Codecov **flags** (one per upload, plus carry-forward for suites that don't run on every
   commit) and **components** (path groups) [practice].

## 8. Other agent-specific slop

| Slop | How it shows up | Detection | Reliability | Tools / owner |
|---|---|---|---|---|
| **Duplicate code** | The agent re-implements instead of finding and reusing (GitClear) | token clones (jscpd); semantic clones need embeddings | High for token clones | jscpd, PMD CPD; Tidemark `tag-dispatch` for spread vocabularies |
| **Dead code** | Abandoned attempts left behind; exports nobody imports; "v2" next to v1 | reachability: unused files, exports, dependencies | knip high for files and exports in TS; vulture noisy on dynamic Python (use `--min-confidence`) | **knip**, **vulture**, `cargo udeps`; Tidemark `test-only-code` covers one case |
| **Defensive code for impossible cases / error masking** | `try { … } catch { return default }`; null checks where the type forbids null; fallback values (GitClear's "error masking" +47%) | AST: catch blocks that return a literal or default; `?? fallback` on non-nullable types (needs type info) | Medium. Defensive code is sometimes right, and one study finds LLM code *under*-defended for security, so flag masking, not checking | Tidemark **`error-handling`** (broad or swallowed handlers), `env` (env fallbacks); extend there |
| **Verbose error handling** | wrap, log and rethrow at every layer; log-and-continue | AST: a handler whose only statements are log + rethrow | High | Tidemark `error-handling` extension |
| **Over-abstraction** | an interface with one implementation; a factory for one product; a "manager/service/helper" with one caller | count implementations or call sites per abstraction; one-caller wrappers | Medium (seams for tests are legitimate) | not covered; Tidemark candidate |
| **Config sprawl** | new env vars per change, `.env.example` drift, feature flags never removed | env reads vs `.env.example`; flags whose default never flips and are older than N days | High for env; medium for flags | Tidemark **`env`**, **`config-in-code`**; flag age is a report |
| **Hallucinated or unvetted dependencies** | a package name that does not exist, or a typo-squat | check that every new dependency resolves in the registry and carries a known licence | High | a licence check (unknown licence fails) and a fresh-install check catch most |
| **Inflated PR descriptions** | headings and bullet lists longer than the diff; claims of tests run with no CI evidence; "comprehensive" or "robust" | PR body bytes against changed lines; claims against CI status | Medium; anecdotal evidence (curl, AIDev review dynamics) | a draft-PR hook is the natural place; report-only |
| **Hidden Unicode / prompt injection in instructions** | | | | Tidemark **`hidden-unicode`** |
| **Stubs left as done** | TODO, `NotImplemented`, placeholder text | | | Tidemark **`stubs`** |

---

## 9. Features

The ranking weighs evidence of harm, cost, false-positive risk, and what already
exists. Effort: S is about a day, M is a week, L needs an ADR first.

### 9.1 Tidemark: code and tests

These fit the existing packs and checks; no new dependency.

| # | Feature | Detects | How | FP risk | Effort | From |
|---|---|---|---|---|---|---|
| **T1** (#82) | **`comment-narration`** | comments that narrate history or defend a decision: past-tense change verbs next to an issue number or a date; `#123:` as the predicate of a sentence; "we no longer", "instead of the old" | regular expressions over comment nodes, which every pack already exposes; ratchet the count per file | medium: an upstream-bug reference or a real constraint ("UTC rather than local, the API requires it") is fine, so ratchet, never block on one | **S** | §3 |
| **T2** (#84) | **`test-mocks`** | over-mocking: a test that mocks the module it tests, a mock whose only assertion is about itself (`assert_called_with` alone), mocks of domain code rather than infrastructure | test-file AST beside `test-assertions`, with the patch target resolved against `modules` | medium: needs a role-aware threshold (Spadini et al.) | **M** | §6 |
| **T3** (#85) | **`test-mirror`** | a test whose expected value is computed by the same expression as the code under test; near-identical test bodies; snapshot count and size per file | expression similarity between the assertion's expected side and the function body; AST hash after literal normalisation | medium | **M** | §6 |
| **T4** (#83) | **`error-handling`, extended** | error masking (a handler that returns a literal or default); log-and-rethrow as a handler's only statements | new handler patterns in the `text` capability | low for log-and-rethrow; medium for masking | **S** | §8 |
| **T5** (#93) | **`single-implementation`** | an interface or abstract class with one implementation; a wrapper with one caller | cross-file symbol counts, as `test-only-code` does for imports | medium: seams for tests are legitimate | **M** | §8 |
| **T6** (#94) | **`test-follows-code`** (git) | a test file changed in ≥ 90% of its subject's commits, with assertion literals changed each time: the test follows the code instead of constraining it | the `git/` layer, as hotspots use it; CLI only, like `--base` | low as a report | **M** | §6 |

### 9.2 Tidemark: the document layer

Much of the slop agents leave is here, and nothing checks it. All of it is reading files, so it
is Tidemark's. It needs two decisions first, which is why these are listed after T1–T6 despite
the evidence:
- **A Markdown reader.** A tree-sitter Markdown grammar is a new dependency (ADR-0003 §2.4), or a
  small hand-written reader that only splits headings, fenced code, links and front matter, with
  no dependency. The second is probably enough; an ADR amendment says which.
- **Conventions in config, not code.** Where ADRs live, their status words, what counts as a spec
  and a change: these differ by repository, and nothing in `rust/src/` may name one. Each check
  takes globs and patterns from `.tidemark/config.json`, with real repositories' layouts as
  the planted tests.

| # | Feature | Detects | How | FP risk | Effort | From |
|---|---|---|---|---|---|---|
| **T7** (#87) | **`decision-records`** | the status says one thing and the body another ("superseded by" with an Accepted status); a supersede link that only points one way; a duplicate number; a record over a size or amendment budget; *with git:* Proposed for more than N days, many records accepted in one commit | parse the status line and body; age from the `git/` layer | low for contradictions; age is report-only | **S** after the reader | §4 |
| **T8** (#91) | **`decision-claims`** | packages, config keys, modules, scripts and paths a decision record names that no longer exist | regular-expression extraction (Tan et al.) from the *Decision* section only, matched against manifests and the tree | low to medium | **M** | §4 |
| **T9** (#88, #89, #90) | **`doc-homes`, `doc-overlap`, `spec-folding`** | Markdown outside the declared homes; document pairs that restate each other; fenced code copied from source; orphan documents; live spec changes already ≥ 90% contained in the specs (folded, never archived) or untouched for N days | a closed list of globs; 8-word shingle containment, ratcheted by pair count; a declared-mirrors list that may only shrink; the inbound-link graph | medium: generated mirrors and templates go on the list; an open change overlaps its spec by design, so folding is a candidate, not a failure | **M** | §5 |

A Claude Code hook that stops the write of a Markdown file outside its home is useful but is not
Tidemark (it is not a scan). Tidemark can ship one beside `hook.rs`'s existing hooks, driven by
the same `doc-homes` config, so the list is written once.

### 9.3 Tidemark: imported evidence

| # | Feature | Detects | How | Effort | From |
|---|---|---|---|---|---|
| **T10** (#92) | **Coverage import, by layer** | code covered by no test layer; code covered only by end-to-end tests; padding (lines covered only by tests that assert nothing about them) | read LCOV per layer (unit, integration, e2e, campaign), as `engine/sarif.rs` reads SARIF; the adopter's CI collects it with existing tools (§7: c8/V8, coverage.py contexts, Playwright `page.coverage` with server `NODE_V8_COVERAGE`, merged with monocart); findings ratchet like any other | **M** | §7 |
| **T11** (#95) | **Dead code by SARIF** | unused files, exports, dependencies | no code: document knip, vulture and `cargo udeps` through the existing SARIF import | **S** | §8 |

### 9.5 Order

1. **T1, T4** (small, on existing packs), then **T2, T3**.
2. **The Markdown reader decision** (#86), then **T7, T9, T8**.
3. **T10** before anyone sets a ratio between test layers.
4. **T5, T6, T11** when convenient.

---

## 10. Out of scope

| Idea (first-version number) | Why not | Where instead |
|---|---|---|
| PR description budget (F9) | a PR body isn't a file in the repository, and reading it needs the network | a draft-PR hook in the repository that wants it |
| LLM decision-violation review (F11) | needs a model and the network; Tidemark never reaches it, and its findings must be reproducible | an on-demand review tool, never a gate |
| Feature-switch age (F10) | specific to one repository's switches | that repository's own gates; a generic version can wait for a second adopter |
| Collecting coverage | running tests is the adopter's CI | Tidemark only imports it (T10) |

---

## Sources

**Agent-written code, general**
- GitClear, *AI Copilot Code Quality 2025*: https://www.gitclear.com/ai_assistant_code_quality_2025_research ; coverage: https://www.devclass.com/ai-ml/2025/02/20/ai-is-eroding-code-quality-states-new-in-depth-report/1626250
- GitClear, *The Maintainability Gap* (2026): https://gitclear.com/the_ai_code_quality_maintainability_gap ; https://leaddev.com/ai/code-maintainability-plummets-in-the-ai-coding-era ; https://thenewstack.io/ai-coding-duplication-rose/
- CodeRabbit, *State of AI vs Human Code Generation* (Dec 2025): https://coderabbit.ai/blog/state-of-ai-vs-human-code-generation-report ; https://www.theregister.com/2025/12/17/ai_code_bugs/
- DORA 2024: https://dora.dev/report/2024 ; https://cloud.google.com/blog/products/devops-sre/announcing-the-2024-dora-report ; https://redmonk.com/rstephens/2024/11/26/dora2024/
- METR RCT (2025): https://metr.org/blog/2025-07-10-early-2025-ai-experienced-os-dev-study/ ; https://arxiv.org/abs/2507.09089
- Veracode 2025 GenAI Code Security Report: https://www.veracode.com/resources/2025-genai-code-security-report/
- Spracklen et al., package hallucinations (USENIX Security 2025): https://www.usenix.org/conference/usenixsecurity25/presentation/spracklen ; https://arxiv.org/abs/2406.10279
- AIDev dataset and agent-PR studies: https://arxiv.org/html/2507.15003v1 ; https://arxiv.org/html/2601.15195 ; https://arxiv.org/html/2601.18749v1 ; https://arxiv.org/html/2606.13468
- Sonar, LLM coding personality: https://www.sonarsource.com/blog/llm-coding-personality-traits/
- curl and AI slop: https://daniel.haxx.se/blog/2025/07/14/ ; https://www.theregister.com/2025/05/07/curl_ai_bug_reports/
- Defensive guards (anecdote / catalogue): https://www.lesswrong.com/posts/TsDcAZJB9sdj57KCo/beware-llms-pathological-guardrailing ; https://kenrinzero.github.io/ai-code-audit-taxonomy/taxonomy/patterns/unreachable-defensive-guard/

**Comments**
- Jabrayilzade, Yurtoğlu, Tüzün, *Taxonomy of inline code comment smells*, EMSE 2024: https://link.springer.com/10.1007/s10664-023-10425-5 ; LLM detection: https://arxiv.org/html/2504.18956v2
- Panthaplackel et al., *Deep Just-In-Time Inconsistency Detection Between Comments and Source Code*, AAAI 2021: https://arxiv.org/abs/2010.01625

**Decision records**
- Buchgeher et al., *Using ADRs in Open Source Projects: an MSR study on GitHub*, IEEE Access 2023: https://doaj.org/article/f838f2a538ea48e7a3b15ce99befe612
- ADR adoption and engagement (ICSA 2026): https://conf.researchr.org/details/icsa-2026/icsa-2026-papers/34/Architecture-Decision-Records-Adoption-Impact-and-Developer-Engagement-in-Open-Sou
- Su et al., *Evaluating LLMs for Detecting Architectural Decision Violations* (ICSA 2026): https://arxiv.org/abs/2602.07609
- adr-tools: https://github.com/npryce/adr-tools ; Fowler, ADR: https://www.martinfowler.com/bliki/ArchitectureDecisionRecord.html

**Documentation**
- Tan, Wagner, Treude, *Detecting Outdated Code Element References in Software Repository Documentation*, EMSE 2024: https://link.springer.com/10.1007/s10664-023-10397-6 ; tool: https://arxiv.org/abs/2307.04291
- Khan et al., *Automatic Detection of Five API Documentation Smells*, SANER 2021: https://arxiv.org/abs/2102.08486
- Swimm auto-sync (vendor): https://swimm.io/blog/sync-dont-sink-why-we-built-swimm-for-dev-teams

**Tests**
- Ouédraogo et al., *Test smells in LLM-generated unit tests*: https://arxiv.org/abs/2410.10628 ; JUnit generation: https://arxiv.org/pdf/2305.00418
- Konstantinou et al., *Do LLMs generate test oracles that capture the actual or the expected program behaviour?*: https://arxiv.org/abs/2410.21136
- Spadini et al., *To Mock or Not To Mock?* (MSR 2017; EMSE 2018): https://link.springer.com/article/10.1007/s10664-018-9663-0
- Vera-Pérez et al., Descartes and pseudo-tested methods: https://arxiv.org/abs/1811.03045 ; https://arxiv.org/pdf/1807.05030
- Snapshot testing study: https://arxiv.org/pdf/2610.29549
- Fowler, *Test Coverage*: https://martinfowler.com/bliki/TestCoverage.html

**Test mix and coverage**
- Fowler, *Test Pyramid*: https://www.martinfowler.com/bliki/TestPyramid.html ; Vocke, *The Practical Test Pyramid*: https://martinfowler.com/articles/practical-test-pyramid.html
- Kent C. Dodds, testing trophy: https://kentcdodds.com/blog/the-testing-trophy-and-testing-classifications
- Google: *Code coverage best practices* (2020): https://testing.googleblog.com/2020/08/code-coverage-best-practices.html ; *Measuring coverage at Google* (2014): https://testing.googleblog.com/2014/07/measuring-coverage-at-google.html ; Ivanković et al., *Code Coverage at Google*, FSE 2019: https://research.google/pubs/code-coverage-at-google/ ; test sizes: https://testing.googleblog.com/2010/12/test-sizes.html ; *SWE at Google*, larger testing: https://abseil.io/resources/swe-book/html/ch14.html
- Playwright coverage API (Chromium only): https://playwright.dev/docs/api/class-coverage
- monocart-coverage-reports: https://github.com/cenfun/monocart-coverage-reports ; merging: https://abdul-alhasany.github.io/monocart-coverage-reports/guide/merging-reports.html ; merge pitfalls: https://dev.to/kevinccbsg/two-test-runtimes-two-coverage-reports-one-fragile-merge-1h2a
- coverage.py measurement contexts: https://coverage.readthedocs.io/en/6.5.0/contexts.html
- Codecov flags and carry-forward: https://docs.codecov.com/docs/flags ; https://docs.codecov.com/docs/carryforward-flags

**Dead code**
- knip: https://smashingmagazine.com/2023/08/knip-automated-tool-find-unused-files-exports-dependencies/ ; vulture: https://github.com/jendrikseipp/vulture

*Not verified here:* figures that only secondary coverage relayed (GitClear 2026 percentages; DORA
sample size, which sources give as 3,000 or 39,000), and the 70/20/10 split, which I could not trace
to a primary source.
