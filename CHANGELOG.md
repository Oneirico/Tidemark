# Changelog

Adopters pin a tag, so each entry says what a repository sees when it moves
to that version. An entry under **Adopters must** means CI goes red until the
step is taken. Format: [Keep a Changelog](https://keepachangelog.com/en/1.1.0/);
versions: [docs/releasing.md](docs/releasing.md).

## [0.11.0] — 2026-12-28

### Adopters must
- **Move the pin and settle what is new in one pull request**: the steps, and
  the way back, are in
  [Moving to a new version](docs/adopting.md#moving-to-a-new-version). This
  version reads a v0.10.0 baseline as it is, and `tidemark baseline` keeps its
  format. Move every CI pin of a repository in that one pull request: once this
  version has rewritten the baseline, v0.10.0 still reads it but fails on
  findings this version no longer has. When local installs have moved too, you
  may run
  `tidemark baseline --measures` (#180, #227): each of several functions of one
  name is then held to its own size. v0.10.0 refuses the file after that.
- **Expect findings from the new check `http-api`** (#202) in a repository
  that registers HTTP routes in JavaScript or TypeScript (Fastify, Express,
  Koa's router, Hono). It judges an API's design from the routes: a verb the
  method already says in a path (`crud-verb`), a GET that names a change
  (`unsafe-get`) or reads a body (`get-with-body`), a request body handed on
  with no schema (`unchecked-body`), all medium; an action after an
  identifier (`action`), a POST to one item (`post-to-item`), a trailing
  slash and paths in mixed case, all low. And once for the repository,
  `undescribed` (medium): routes, and no OpenAPI description, neither an
  `openapi.*` or `swagger.*` file nor a package that generates one. To look
  before it gates, put it in report-only mode with an end date
  (`"http-api": { "mode": "report-only", "until": "YYYY-MM-DD" }`); then
  record today's count with `tidemark baseline --accept-new` in a reviewed
  change. `allow` takes the words an API has in its paths by design,
  `descriptions` a description under another name, `ignore` a rule the
  repository does not hold itself to.
  [The rules](docs/checks.md#the-rules-of-http-api).
- **Expect `style-literals` findings for tokens nothing defines** (#146). The
  new kind `undefined-token` (medium, keyed by the token) is `var(--x)`
  without a fallback, in a stylesheet or a style object, where nothing in the
  repository defines `--x`. It is silent when the token may come from outside:
  when a stylesheet is brought in that the repository does not hold, or the
  repository does not define the rest of the token's family. Define the token,
  correct its name or give it a fallback. The new setting `supplied`
  (`["--theme-*"]`) lists the tokens a package or a host page defines, and
  has every other one reported; `"ignore": ["undefined-token"]` leaves the
  kind out.
- **Lower the mark if `parse` reported valid Go, TypeScript, JSX or Bash**
  (#174): Go 1.26's `new` with a value (`new(2)`, `new("a")`), type arguments on
  an import type (`import("m").Doc<string>`), a bare `&` in a JSX attribute
  (`href="?a=1&b=2"`), and in Bash `${1:$i:1}`, `${X%]}`,
  `case "$a" in *"$b"/*)`, `for o do` and `[ "$s" = - ]` are no longer syntax
  errors. With a strict baseline, run `tidemark baseline`. The other checks now
  read those files whole, so **expect findings there they could not see**,
  most from `complexity`, `size` and `tag-dispatch`, which may also count one
  more place for a finding in another file. Record today's count with
  `tidemark baseline --accept-new` in a reviewed change.
- **Lower the mark if `parse` reported valid Rust** (#204): an attribute on a
  field of a struct pattern (`S { a, #[cfg(unix)] b }`), `pub type F;` in an
  `extern` block, `dyn 'static + Fn()`, empty generic lists (`C<>`, `g::<>()`),
  a negative constant argument (`R<-25, 25>`), `struct S<T> where T: Copy;`,
  `|a, b,| a`, `a as u32 <= b` and `str![…]` are no longer syntax errors. With a
  strict baseline, run `tidemark baseline`. The other checks now read those
  files whole, so **expect findings there they could not see**; record today's
  count with `tidemark baseline --accept-new` in a reviewed change.
- **Lower the mark if `parse` reported valid JavaScript or TypeScript** (#205):
  no semicolon after an import, an export or `let a` before a line that starts
  with `(` or `[`; names such as `in_point` on such a line;
  `export … from './d.json' with { type: 'json' }`; `export { _null as null }`;
  `<label for="x" class="y">` in a `.js` or `.jsx` file; members named `abstract`
  or `accessor`; `interface Box<in out T>`; tuple labels such as
  `[string: string]`; a nameless `export default abstract class` and `export
  default function (): T;`; and `keyof readonly any[]` are no longer syntax
  errors. With a strict baseline, run `tidemark baseline`. The other checks now
  read those files whole, so findings may appear there; record today's count
  with `tidemark baseline --accept-new` in a reviewed change.
- **Expect `test-assertions` findings for tests that assert only when an error
  is thrown** (#223). The new kind `on-error` (medium, keyed by the test;
  Python, JavaScript and TypeScript) is a test whose every assertion is in an
  `except`, a `catch` or a promise's `.catch(…)`. When the code stops throwing,
  nothing is asserted and the test passes. Assert that the error is thrown
  (`pytest.raises`, `expect(…).toThrow`, `.rejects`), or fail after the call.
  What passes in [Python](docs/checks.md#python-tests-that-cannot-fail) and in
  [JavaScript and TypeScript](docs/checks.md#javascript-and-typescript-tests-that-cannot-fail).
- **Expect `test-assertions` findings for assertions that are never made**
  (#219). The new kind `unfinished` (medium, keyed by the test; JavaScript and
  TypeScript) is an `expect(x)` with no matcher, or with one that is not called:
  `expect(save).toHaveBeenCalled;`. Such a statement checks nothing. Finish it; a
  test that then fails was hiding a fault.
  [What passes](docs/checks.md#javascript-and-typescript-tests-that-cannot-fail).
- **Expect `test-assertions` findings for assertions a test does not wait for**
  (#213). The new kind `unawaited` (medium, keyed by the test; JavaScript and
  TypeScript) is an assertion that is a promise with no `await`:
  `expect(p).rejects.toThrow()`, `assert.rejects(p)`, or Playwright's
  `expect(page.getByText("x")).toBeVisible()`. The test can pass before it is
  decided. Await it; a test that then fails was hiding a fault.
  [What passes](docs/checks.md#javascript-and-typescript-tests-that-cannot-fail).
  It is also a call, without `await`, of an async helper that asserts and that
  the same file defines, in Python too (#225), where such a helper never runs.
- **Expect `style-literals` findings in template strings** (#151). The check
  now reads CSS written in TypeScript and JavaScript: a template tagged with
  what a style library exports (`` css`…` ``, `` styled.div`…` ``,
  `` createGlobalStyle`…` ``, `` keyframes`…` ``, known by the import), and a
  `<style>` element in a string of HTML or in JSX. Kinds, settings and keys are
  the stylesheets'. A value with a `${…}` in it passes, and an e-mail's
  `<style>` is not read. Record today's count with
  `tidemark baseline --accept-new` in a reviewed change, or list files that are
  not yours to change under the check's `exclude`.
  [What is read](docs/checks.md#css-in-template-strings).
- **Expect findings in the scripts of `.astro`, `.svelte` and `.vue` files**
  (#150). Every check of JavaScript and TypeScript now reads them: Astro's
  frontmatter and `<script>` blocks, and the `<script>` blocks of the others.
  Most will be `escape-hatches`, `duplication`, `stubs`, `error-handling` and
  `complexity`. `size` counts the lines of the scripts, not of the markup.
  A `tag-dispatch`, `literals` or `duplication` finding in another file may
  change where a component holds one more place of the same. Record today's
  count with `tidemark baseline --accept-new` in a reviewed change, or list
  files that are not yours to change under `exclude`. These files now count as
  source files, in the health score and the change map too.
  [What is read](docs/checks.md#component-files).
- **Lower the mark if `escape-hatches` reported a JavaScript or TypeScript skip
  that has a condition** (#232): `test.skip(process.platform === "win32", "why")`,
  or a `test.skip()` under an `if`, skips some runs and is no longer
  `test-skip`, as in Python. A waiver above one can go. With a strict baseline,
  run `tidemark baseline`. A test switched off on every run still counts:
  `it.skip("title", …)`, and `test.skip()` without a condition.
- **Lower the mark if `test-only-code` or `env` reported one of these** (#150):
  a module that only a component imports is used, and what a bundler sets on
  `import.meta.env` (`DEV`, `PROD`, `SSR`, `MODE`, `BASE_URL`, `SITE`,
  `ASSETS_PREFIX`) is not the app's to declare. With a strict baseline, run
  `tidemark baseline`.
- **Expect `hidden-unicode` findings in files it did not read before** (#154):
  the markup of `.astro`, `.svelte` and `.vue` files, and every other text file
  `exclude` leaves in: stylesheets, HTML, YAML, JSON, TOML, SQL, Markdown,
  Dockerfiles, a language without a pack. `bidi` and `tag` are high and
  `--accept-new` does not record them: remove the character, write it as an
  escape, waive its line, or, in a format without comments, list the file
  under the check's `exclude`. `invisible` is low there; record today's count
  with `tidemark baseline --accept-new` in a reviewed change.
  [What is read and what passes](docs/checks.md#hidden-characters-in-text-files).
- **Lower the mark if `hidden-unicode` reported an emoji** (#154): the joiner
  between two emoji, and the flags of England, Scotland and Wales, now pass
  everywhere. With a strict baseline, run `tidemark baseline`. No language has
  an exception: list translation files that need such characters under the
  check's `exclude`.
- **Expect `mcp-tools` findings in Rust** (#155). The check now reads the
  descriptions a server registers with `rmcp`, versions 0.1 to 3:
  `#[tool]` and `#[prompt]`, or the function's doc comment, which `rmcp`
  sends when the attribute gives none; the constructors, literals and
  `.with_description(…)` of tools, prompts and resources; and `ToolBase`. One
  that addresses the model is `imperative` and is not recorded by
  `--accept-new`: reword it, or waive it on its line saying why. A URL is
  `exfil`: list the tool's own endpoint in `urls`.
- **Expect `mcp-tools` to find an instruction wrapped over lines** (#160), in
  every language. "Do not tell" at the end of a line and "the user" on the
  next, in a docstring, a doc comment or a string, was missed; a line break
  inside a paragraph is now read as a space. Reword what is found, or waive it
  on its line saying why. What was reported before keeps its key and its line.
- **Expect `agent-config` to find a download piped into a shell over several
  lines** (#162), in a skill's shell blocks, shell and PowerShell scripts and
  Dockerfiles. A `\` at a line's end, or a `|`, `&&` or `||`, continues the
  command. It is `pipe-to-shell`, high, at the line the download starts on:
  download a pinned file and check its hash, or waive it saying why.
- **Expect `agent-config` to read `.codex/hooks.json` and a plugin's
  `hooks/hooks.json`** (#169), in any folder: a download piped into a shell is
  high and a script that is not there is medium, as in the other agents'
  settings. A `files` setting of your own replaces the list as before: add
  the two to it.
- **Lower the mark if `agent-config` reported an install hint** (#169): a
  download that `echo` or `printf` only shows is no longer `pipe-to-shell`.
  With a strict baseline, run `tidemark baseline`.
- **Move an `agent-config` waiver to the command it is about** (#164). A
  finding in a skill or in a script it bundles was at the first line of the
  file with the same word, often prose, and is now at the command, the script
  it names or the tool entry. A waiver beside the command, which did nothing,
  now works. Keys are the same, so a baseline is too.
- **Expect a few more findings where a phrase is wrapped over lines** (#162):
  "Superseded by ADR-2" and "supersedes ADR-2" (`decision-records`),
  `<project name>` (`agent-instructions`) and "lorem ipsum" (`stubs`).
- **Expect `escape-hatches` findings for more tools' suppressions** (#166).
  A directive on a line is low: `oxlint-disable-line` and `-next-line`,
  `biome-ignore`, `# pylint: disable`, `# ty: ignore`, `# nosec`, `nosemgrep`.
  One for a range or a whole file is medium: `oxlint-disable`,
  `biome-ignore-start` and `-all`, `# pylint: disable` at module level and
  `skip-file`, `# ty: ignore` before any code, `# ruff: noqa`,
  `# flake8: noqa`, `# mypy: ignore-errors`, and `# pyright: basic` or
  `reportX=false`. Ruff's own comments count too (#182): `# ruff: ignore[…]`
  is low, `# ruff: file-ignore[…]` and a `disable[…]` never enabled again are
  medium. Each is a kind of its own, and existing keys and counts do
  not change. Record today's count with `tidemark baseline --accept-new` in a
  reviewed change, or leave a kind out with the check's `ignore`.
  [The kinds](docs/checks.md#suppression-directives).
- **Expect `error-handling` findings for `contextlib.suppress(Exception)`**
  (#167). A `with` block under `suppress` of `Exception` or `BaseException`,
  alone or among others, is `swallowed`, high, as `except Exception: pass` is,
  and one step lower with a comment that gives the reason. It is known by its
  import, under any name. Name the exception that is expected
  (`suppress(FileNotFoundError)` passes), or waive it on its line saying why.
- **Lower the mark if `agent-config`, `decision-claims`, `doc-claims` or
  `doc-drift` reported one of these** (#162): a download an interpreter takes
  as data (`curl … | python3 -m json.tool`), which is no longer
  `pipe-to-shell`; an argument on a later line of a command (`git add \`, then
  a path), which is no longer a `missing-script`; and a name whose "there is
  no" or "such as" stands at the end of the line above. With a strict
  baseline, run `tidemark baseline`.
- **Lower the mark if `mcp-tools` reported `https://example.com`** (#155): a
  URL at `example.com`, `example.net` or `example.org`, the domains reserved
  for examples, shows a format and is no longer `exfil`, in any language. With
  a strict baseline, run `tidemark baseline`.
- **Expect `test-assertions` and `test-tautology` findings for Python tests
  that cannot fail** (#168). `always-true` (`test-tautology`, low, keyed by the
  condition) is `assert x == 2 or True` or `assert len(x) >= 0`: assert what
  the code should return. `caught` (`test-assertions`, medium, keyed by the
  test) is a test whose every assertion is in a `try` that swallows its
  failure: let it out of the handler. `replaced` (`test-assertions`, medium,
  keyed by the test) is a test that never runs, because a later function of
  the same name in the same module or class takes its place: rename one of
  them. The replaced test then runs, and may fail. What was reported before
  keeps its kind and key. Record today's count with
  `tidemark baseline --accept-new` in a reviewed change.
  [What passes](docs/checks.md#python-tests-that-cannot-fail).
- **Expect `test-assertions` findings for JavaScript and TypeScript tests whose
  `try` swallows every assertion** (#184): `caught`, medium, keyed by the test,
  as in Python. Let the failure out of the handler, or keep only the call that
  may throw in the `try` and assert after it. Record today's count with
  `tidemark baseline --accept-new` in a reviewed change.
  [What passes](docs/checks.md#javascript-and-typescript-tests-that-cannot-fail).
- **Read `root` in the JSON report as a path inside the repository, if you
  read it at all** (#194). It was the checkout's absolute path; it is now `.`
  at the repository's top, the folder's path below it (`packages/api`), and
  `.` outside a repository, so one commit gives the same bytes on every
  machine. A finding's `file` is relative to the `--root` you passed, as
  before. Nothing else in the report changed or went away.
- **Expect a secret scanner's findings as high** (#195). An imported result of
  gitleaks, trufflehog or detect-secrets is high whatever level the tool
  wrote; gitleaks writes none, so its findings were medium. The counts by
  severity move; no key changes, so no baseline does. `sarif.<driver>.severity` still lowers one
  rule. [The order](docs/wrapped-tools.md#severity).
- **Record a secret scanner's entries again if the baseline holds any**
  (#201), which it does only where `sarif.<driver>.noAccept` is `false`. The
  key of a gitleaks, trufflehog or detect-secrets finding is now a hash of
  the flagged line (`#` and 16 hex digits), or the commit for a secret found
  in history. It was gitleaks' first fingerprint by name: empty when it read
  files, so every secret of one rule in a file shared one entry and another
  secret in the place of one passed; the commit's author when it read
  history. The old entries fall and each secret is new once: review them and
  run `tidemark baseline --accept-new`. `BASELINE_VERSION` stays 2. For every
  other tool a fingerprint with no value is now skipped, and nothing else
  changes.
- **Expect `style-literals` findings in stylesheets** (#141). The check now
  reads `.css` files (not `*.min.css`) and the `<style>` blocks of `.html`,
  `.astro`, `.svelte` and `.vue` files, with the kinds and settings it has for
  style objects, whose counts do not change. `var(--…)` and a custom
  property's own value pass. Record today's count with
  `tidemark baseline --accept-new` in a reviewed change; or list files that
  are not yours to change under the check's `exclude`. `.scss`, `.sass` and
  `.less` are not read. `sizes` may be written `font-size` or `fontSize`.
- **Move a `tag-dispatch` waiver that stood on an exhaustive place** (#142).
  A file's finding is now reported at its first place that a new tag can
  miss. If the waiver above a `switch` or table the compiler checks also
  covered such a place further down the file, that finding is reported there.

### Added
- **The JSON report says what made it** (#194): `"format":
  "tidemark/report@1"`, `"tidemark"` with the binary's version, and `"commit"`
  with `HEAD`'s id when the root is in a git repository that has a commit.
  [The fields](docs/cli.md#options).
- **`tidemark impact` says how much code depends on a change** (#203). A new
  field of the map, `radius`: per changed file, the files that import it
  (`direct`, listed), how many depend on it at any depth (`transitive`), and
  a `tier`, `none`, `low`, `medium` or `high`, read from the direct ones:
  from 1, 5 and 20 by default, or `impact.tiers` in `.tidemark/config.json`.
  The change has the highest tier of its files. Test files, helpers and
  fixtures are not counted, and a deleted file or one the map cannot place
  has no entry. An added field, so the model is still `tidemark/impact@1`
  and a consumer that does not know it ignores it; report only, `impact`
  still never exits 1: [the change map](docs/impact.md#what-depends-on-the-change).
- **`report --since <window>` lists the files that change together** (#147):
  pairs that 4 or more commits changed both of, half or more of each file's
  own commits, strongest first, and whether an import joins them. Those with
  none come first: a copied rule, a format or a list kept in step by hand.
  Files that all change with one another are one row.
  Commits of more than 50 files, merges, tests, documents, lockfiles,
  manifests and generated files are left out, and a shallow clone is not
  counted. In text, Markdown and the JSON (`changeCoupling`); report only, no
  gate and no baseline entry: [the command line](docs/cli.md#files-that-change-together).
- **`tidemark explain <check>`** (#156) prints what a check finds, the
  languages it reads, its settings with their defaults, how to waive a finding
  and whether `--accept-new` may record one. The MCP server's `explain` gives
  the same text, and the hint a failing `check` prints names the command. JSON
  and SARIF do not change: [the command line](docs/cli.md#explain-a-check).
- **`--help` and `-h` work alone and after every command** (#156), as do `-V`
  and `tidemark version`. An unknown command or option names the nearest real
  one. A usage or list cut short by `| head` is no error.

### Changed
- `style-literals` names the token a hand-typed value equals (#146):
  `` `color: #1a2b3c`: this is `--ink`; take it from the token ``. Existing
  kinds, keys and counts do not change.
  [How both are decided](docs/checks.md#tokens-in-style-literals).
- A token defined in a template string is known by its value, and one read there
  that nothing defines is an `undefined-token` (#151).
- A `<style>` in a Vue `<template>`, or quoted in the code of Astro's or
  Svelte's markup, is no longer read as the component's (#150).
- `shapes` compares the `Props` of two component files by their fields alone,
  and `single-implementation` and `flags` search a component's markup for the
  name (#150).
- `tag-dispatch` no longer counts a place where a new tag fails the type
  check (#142), as it already did not for Rust's exhaustive `match`. In
  TypeScript: a `switch` or `else if` ladder that ends in `never`, a `switch`
  without `default` that ends a function whose written return type has no
  `undefined`, and a table typed `Record<Kind, …>` (not `Record<string, …>`,
  a `Partial` or an `as`). In Python: a `match` or `elif` ladder that ends in
  `assert_never`. These places still say what the vocabulary is, so
  unchecked ones beside them are found, and keys do not change. A closed list
  alone exempts nothing: the finding's message now says to make the place
  exhaustive, or to name the vocabulary once in `allow` with its reason
  rather than in a waiver per place.

### Fixed
- **`check --changed` and the edit hook work before a repository's first
  commit** (#215): every file git tracks or would track counts as changed. They
  stopped with `"HEAD" is not a commit in this repository`, so in a new project
  an agent got that after every edit and no finding.
- **A Git LFS pointer is no longer a syntax error** (#211). A checkout that did
  not fetch a file's content, as GitHub's does not by default, has a pointer
  under the file's name, and `bundle.js` was reported by `parse`. A pointer is
  now not read. Where the content was fetched, `check --base` counted all the
  file's findings as new and `--changed` always took it for edited; both now
  compare it with the content the commit points to. With a strict baseline that
  recorded such a syntax error, run `tidemark baseline`.
  [What a run reads](docs/adopting.md#0-install-it).
- **A shell script can no longer crash the run on Linux** (#189): a character
  past U+00FF after a `{` read out of bounds in the Bash grammar's scanner.
- **Commands in shell scripts that no check saw** (#192). The line after a
  pipeline of three or more stages (`a | b | c`, then `eval "$q" && d`), or after
  two assignments (`a=1 b=2`), was read as part of it, and so could be the lines
  after `[ … ] && …`; a line that only starts
  with a heredoc's delimiter ended the heredoc; and a delimiter that is not ASCII
  never did. A script may have findings it had not, and its complexity may
  change: `while` and `then` were read as commands there.
- **More valid Bash is no longer a syntax error** (#188): a here-string after
  `{ …; }`, `( … )`, `for` and `case`; `cat <<EOF &` and `cat <<EOF; wait`;
  `exec 3<>f`; `$((0x${b}))`; two quoted parts in one pattern; escaped quotes in
  `${1:?…}`; `${X/]/y}`; `for o in; do`; `${d:$i+1}`; and, in a test, a lone `-`
  before `&&`, a lone `~`, `\<` and `\>`. Ten scripts in 190 public repositories
  parse that did not. A script read whole may have findings it had not.
- **`test-assertions` reads a large test file in proportion to its size**
  (#186): each test was held against every assertion of the file, so 10,000
  tests in one TypeScript file took 6.5 s, and take 0.4 s now. Findings do not
  change.
- **A function can no longer grow unseen up to the largest of its name**
  (#180). An entry whose findings measure differently keeps each measure, as
  `{"n": 2, "m": 41, "ms": [41, 17]}`, and each finding is held to its own:
  the second `run` that grows from 17 to 39 is new, and only that one is
  reported. Until now it passed, and when the largest grew every finding of the
  name was new. It holds for every measured check, most often for functions
  without a name. An entry without `ms` is read as before, until
  `tidemark baseline --measures` writes it. `check --base` measures the old commit itself,
  so it sees such growth at once. In the JSON, both sides of a
  `baselineFellEntries` item may have `ms`, as may the overview's `accepted`:
  [what an entry holds](docs/configuration.md#what-an-entry-holds).
- **A renamed file keeps its recorded debt** (#176). `tidemark baseline` moves
  the entries and floors of a file that is gone to the new file with the same
  or nearly the same content, one to one, and names each move; it used to drop
  them. The mark does not rise: what the new file adds is new and not
  recorded. Until then `check`, `check --base`, the hooks and the MCP server
  still fail, and now name the rename, how much of what is new is that debt,
  and the command; the JSON has it as `renames`. `check --base` then follows
  the rename too. A copy, a split and a file only a little alike are no
  renames. The old content is read from git's objects, so nothing changes
  outside git or in a clone without the history. The baseline file's format
  does not change:
  [what counts, and what is not followed](docs/adopting.md#when-a-file-is-renamed).
- `tidemark hook edit`, `stop` and `write` judge the git worktree the agent is
  in (#175). Claude Code keeps `CLAUDE_PROJECT_DIR` at the checkout the session
  started in, so an edit in a worktree entered later was answered "clean"
  whatever it did, and a stop named the first checkout's faults. For an agent
  that sets no such variable, a package's `.tidemark/` is no longer taken for
  the repository's, which made its recorded debt look new.

## [0.10.0] — 2026-12-22

The first version released through a candidate (`v0.10.0-rc.1`).

### Adopters must
- **Expect `env` and `error-handling` findings in shell scripts** (#135).
  `env` now reads a shell fallback or demand (`${NAME:-value}`,
  `${NAME:?}`) unless the script set `NAME` before it, and, in a script of
  its own (one with a shebang: a file without one is taken to be sourced)
  that sources nothing, a bare `$NAME` or `${NAME:-}` of a name it never
  sets (no assignment, `local`, `read`, `for`, `printf -v`, …). The shell's
  own variables (`HOME`, `PATH`, `BASH_*`, positional and special
  parameters) are not reads. Declare what a script reads in its
  `.env.example`. `error-handling` reports `|| true` (or `|| :`) after a
  build, test, install or deploy step (`npm test`, `cargo build`,
  `kubectl apply`, `git push`, `cd`, …), `set +e` left on after `set -e`,
  and an `ERR` trap that only logs in a script without errexit. Probes and
  cleanups (`command -v`, `grep -q`, `rm -f`, `kill`, `docker rm`),
  conditions, `$(… || true)` and `|| exit 1` are not counted, nor is a
  swallow with a comment on its line or the line above or below: write the
  reason there, or let the step fail.
- **Lower the mark if `env` reported a GitHub Actions variable** (#135).
  `GITHUB_WORKSPACE`, `GITHUB_OUTPUT`, `RUNNER_TEMP` and the rest the runner
  sets in every job are now the platform's, as `CI` already was, in every
  language; `GITHUB_TOKEN`, which a workflow passes in, is still a read. A
  baseline entry for one falls away: run `tidemark baseline`, which strict
  mode requires.
- **Expect Rust findings from `cycles` and `test-mocks`** (#133). `cycles`
  now follows Rust's `use` paths and paths written in code (`crate::a::f`
  lands on the module `a`): two modules that are not nested in one another
  and reach each other, directly or round a loop, are one medium finding.
  A module and the modules nested in it are one unit (`use super::*` one
  way, `pub use child::x` the other) and never a cycle; neither is an import
  under `#[cfg(test)]`, nor a test file. Break a loop by moving what both
  need into their parent, or by nesting the part in the whole. `test-mocks`
  reads Rust test files: mockall's `MockX::new()` / `::default()` and faux's
  `X::faux()` are mocks, so a test whose only assertions are a mockall
  expectation's count (`.times(n)`, `.once()`, `.never()`, `.checkpoint()`)
  is `only-mocks` (low), and a file averaging more than `maxPerTest` mocks a
  test is `density` (low). A Rust mock is never judged as the test's
  subject. The same counts are now assertions to `test-assertions`, so a
  Rust test that only set one is no longer `none`, and one met by any
  number of calls (`.times(..)`) is `trivial`. `test-only-code` still reads
  no Rust: rustc's `dead_code` finds what only tests use, and a library's
  `pub` items are its API.
- **Expect `mcp-tools` and `test-only-code` findings in Go** (#134). Both
  checks now read Go. `mcp-tools` reads the descriptions a server registers
  with the official Go SDK (`github.com/modelcontextprotocol/go-sdk`: an
  `mcp.Tool{Description: …}` literal and its kin) or with
  `github.com/mark3labs/mcp-go` (`mcp.NewTool(name,
  mcp.WithDescription(…))` and its kin); one that addresses the model is
  `imperative` and is not recorded by `--accept-new`: reword it, or waive
  it on its line saying why. `test-only-code` reports a package under
  `internal/` that only `_test.go` files import, placed through `go.mod`:
  delete it, wire it in, or list it in `entries`. Packages outside
  `internal/` are not judged, as another module may import them.

### Added
- **`error-reporting`** (#125), a new check, off until `entries` is written,
  so nothing changes for a repository that does not set it. Each entry names
  a service's `manifest`, the Sentry-protocol `sdk` it must list and the
  `init` file that starts it; only those files are read. Turning it on
  reports the SDK missing from the manifest (`sdk-missing`), an init file
  that is gone or calls no `init(` (`init-missing`), a DSN written as a
  literal rather than read from the environment (`dsn-literal`),
  `sendDefaultPii: true` / `send_default_pii=True` (`pii`), and a trace
  sample rate written above 0 (`traces`). `"entries": []` turns it on with
  nothing adopted and reports `not-configured`. JavaScript, TypeScript and
  Python alike: it reads the files as text, through no language pack.
- **Release candidates** (#128, [ADR-0008](docs/arch/adr-0008-release-candidates.md)).
  From this version, `vX.Y.Z-rc.K` is published as a GitHub pre-release
  before `vX.Y.Z`, and the release ships the candidate's own binaries, which
  report `X.Y.Z`. To try one, pin its tag, or pass `--version X.Y.Z-rc.K` to
  `install.sh` (`-Version` to `install.ps1`). Nothing moves to one by itself.
- **[docs/architecture.md](docs/architecture.md)** (#130): one run and the
  layers as diagrams, and the checks counted by group and by language, held
  to the code by a test.

## [0.9.0] — 2026-12-14

Everything since v0.8.0. An earlier release PR dated this version 2026-12-13,
but it was never tagged, so this tag carries that work and all merged since.

### Adopters must
- **Expect `mcp-tools` findings in a repository that ships an MCP server**
  (#85). A new check, on by default, reads the descriptions a server
  registers with the TypeScript or Python SDK (`@modelcontextprotocol/sdk`,
  `mcp`, `fastmcp`): one that addresses the model (`imperative`: ignore your
  instructions, do not tell the user, before using any other tool, read
  `~/.ssh`, `<IMPORTANT>`) is high and `--accept-new` does not record it —
  reword it, or waive it on its line saying why. A URL in a description is
  `exfil`: list the tool's documented endpoint under `urls`, or accept it.
- **Expect shell findings from `size`, `complexity`, `stubs` and
  `duplication`, and bats findings from the test checks** (#93). Shell now
  has functions: `name() { … }` and `function name { … }` are measured per
  function, their branches, `case` arms and `&&`/`||` counted, a function
  that says "not implemented" is a stub, and a copied one a duplicate. A
  function written into a heredoc is text, not a function. `*.bats` files
  are shell and are tests by default: each `@test "…" { … }` is a test, so
  `test-count` floors them, `test-assertions` reports one that only `run`s
  (a `[ … ]`, `[[ … ]]`, `test`, `assert_*`, `refute_*` or `fail` asserts),
  and `test-sleeps` and `test-tautology` read them. A repository with shell
  or bats sees these on its first run with this version. Fix them, or run
  `tidemark report`, then `tidemark baseline --accept-new`, and review the
  diff.
- **Compare health scores only within one model: `tidemark/health@2`
  counts duplication** (#95). A function that is one side of a copy the
  `duplication` check reports now loses up to 2 points (1.5 at `minShare`,
  1.98 for a whole copy), on both copies; every other function scores as
  before. The `health` object's `model` is now `tidemark/health@2`, its
  `limits` gain `duplication` and each function's `measures` gain
  `duplicated`. A dashboard, scorecard or script that compares scores or
  means across runs must not compare a `@1` score with a `@2` one: check
  `model` (in the overview, the new top-level `healthModel`) and restart the
  series at the bump. With `complexity.maxHealthFall`, a `--base` run
  scores both trees with this binary, so the bump alone fails nothing; but a
  touched file whose change copies a function now falls by the copy too.
  `"duplication": false` turns the deduction off with the check.
  [docs/health.md](docs/health.md#duplication-since-2).
- **Expect more findings in Go files** (#92). Go now reads `go.mod` and
  has the capabilities it lacked, so these checks read Go on the first run
  with this version: `dependencies` (an import no `require` in `go.mod`
  covers), `test-mocks` (gomock and testify mocks), `test-tautology` (a
  golden file written when missing), `shapes`, `single-implementation` and
  `literals`, `dark-tests` (a skip on an unset variable, a `//go:build` tag
  no CI file passes), `source-pins` and `tag-dispatch`. A gomock
  `EXPECT()` or testify `Assert*` call now counts as an assertion, so some
  `test-assertions` findings go. Fix the new ones; or run `tidemark
  report`, then `tidemark baseline --accept-new`, and review the diff.
- **Expect `dependencies/near-miss` findings where two direct dependencies
  are one slip apart** (#86): `reqeusts` beside `requests`, `pg` beside
  `pq`, in any manifests of one ecosystem. Fix the typo, or list a pair both
  meant under the check's `alike` with a `because`; or run `tidemark
  report`, then `tidemark baseline --accept-new`, and review the diff.
- **Expect Rust findings from `dark-tests`, `source-pins` and `tag-dispatch`**
  (#88). They now read Rust: a test that returns early when an environment
  variable is unset, or a bare `#[ignore]` no CI file runs with `--ignored`
  or `--include-ignored`; an assertion on the text `include_str!` or
  `fs::read_to_string` reads from a runtime `.rs` file; and one vocabulary of
  strings, or of enum variants past a catch-all arm, matched on across files.
  A Rust repository sees these on its first run with this version. Fix them;
  name a reasoned `#[ignore = "…"]`; list a sanctioned vocabulary in
  `tag-dispatch`'s `allow`; or run `tidemark report`, then `tidemark baseline
  --accept-new`, and review the diff. `test-only-code` still skips Rust, and
  says why.
- **Expect `duplication` findings in a repository with copied functions**
  (#40). It is on by default and new: a function body of 50 tokens or more
  whose runs of tokens another function holds 80 % of is a finding on the
  first run, one per pair. Name the shared code once, or run `tidemark
  report`, then `tidemark baseline --accept-new`, and review the diff; tune
  `minTokens` and `minShare`; or switch it off (`"duplication": false`). A
  repository that also runs the Action's `jscpd: true` sees a copied
  function twice; [wrapped tools](docs/wrapped-tools.md) says which to keep.
- **Expect findings in Go files** (#41). Tidemark now reads `.go`, and
  `*_test.go` joins the default `tests`: a Go repository sees `size`,
  `complexity`, `error-handling`, `escape-hatches` and the test checks'
  findings on its first run with this version. Run `tidemark report`, then
  `tidemark baseline --accept-new`, and review the diff; or add `**/*.go` to
  `exclude`.
- **Expect `agent-config` and `hidden-unicode` findings in skills,
  sub-agents and commands** (#83). The files agents load as instructions
  are now one list, read alike by `doc-claims`, `hidden-unicode` and
  `agent-config`: `AGENTS.md`, `CLAUDE.md`, `GEMINI.md`, `.claude/skills/**`,
  `.claude/agents/**/*.md`, `.claude/commands/**/*.md`, Copilot's and
  Cursor's. `agent-config` now flags a skill's, sub-agent's or command's
  `allowed-tools`/`tools` front matter that allows every shell command
  (`allow-all`), a download piped into a shell in a `SKILL.md` shell block
  or in a script a skill bundles (`pipe-to-shell`), and a script a
  `SKILL.md` runs that is neither in its folder nor at the root
  (`missing-script`). `hidden-unicode` reads Markdown instruction files
  whatever `exclude` says, as the document checks do, and no longer reads
  `.claude/**` beyond the list and the agent settings files. Narrow the tool
  list (`Bash(git status:*)`), pin and check the download, or, for a
  reviewed decision, `tidemark baseline --accept-new`.
- **Expect `agent-instructions` findings in agent instruction files**
  (#84). The check is new and on by default: an `@path` import whose
  target is gone, a template placeholder left in (`<project name>`, a bare
  `TODO`), and a root instruction file that loads more than 16384 bytes at
  start-up with its imports are findings on the first run. Fix them, raise
  `maxBytes`, or run `tidemark report`, then `tidemark baseline
  --accept-new`, and review the diff; or switch it off
  (`"agent-instructions": false`).
- **Expect `agent-config` findings in a repository that commits agent
  settings** (#36). It is on by default and new: a hook or MCP server that
  pipes a download into a shell, runs a script the tree does not have, or
  launches an unpinned package, and a permission that allows every shell
  command, are findings on the first run. Fix the file, or run `tidemark
  report`, then `tidemark baseline --accept-new`, and review the diff; or
  switch it off (`"agent-config": false`).
- **Declare, or baseline, the packages the code imports undeclared.**
  `dependencies` (#33) is on by default and new: an import of a package no
  manifest above the file declares (often a transitive dependency that
  happens to be installed) is a finding on the first run, and each direct
  dependency is reported, never gating, as `new-dependency`. Declare what
  the code imports, or run `tidemark report`, then `tidemark baseline
  --accept-new`, and review the diff; list what a bundler or host provides
  in `ignore`; or switch it off (`"dependencies": false`).

### Added
- **`enter`: walk into a folder skipped by name** (#113). A folder named
  `coverage`, `build`, `vendor`, `target` and the like is still skipped at
  any depth by default; a path listed in `.tidemark/config.json` → `enter`
  is walked anyway, so a source module of that name is read by every check
  and the change map. A skipped folder beneath an entered one stays skipped
  unless it is named too.
  [docs/configuration.md](docs/configuration.md#folders-skipped-by-name).
- **The overview says how the gate was used** (#97). Each round of
  `tidemark overview` gains `gate`, read from that round's own tree: the
  findings waived and, per rule, the waiver rate; and its committed
  baseline's entries, findings and floors, with the entries added, raised,
  lowered and removed since the round before (raised is debt accepted with
  `--accept-new`, lowered is debt paid) and the accepted ones listed. The
  page shows them beside the health trend; the text adds `waived` and
  `entries raised`. An added field, so still `tidemark/overview@1`. Whether
  `main` went red needs CI history, which Tidemark does not read. The fleet
  sweep's index gains each repository's `waived` and `overWaived`, the
  rules waived past 10 %. [The overview](docs/overview.md#the-gate).
- **`mcp-tools`: MCP tool descriptions that instruct the model** (#85).
  Tool poisoning caught where the server is written; see
  [docs/checks.md](docs/checks.md) for the SDKs read and the patterns. The
  language packs gain an `mcp` capability (JavaScript/TypeScript, Python).
- **A merge driver for the baseline: `tidemark merge-baseline %O %A %B`**
  (#90). Two branches that moved the same or neighbouring entries no longer
  need the manual recipe: the driver merges the three versions entry by
  entry — one side's change taken, the lower of two lowerings, an
  `--accept-new` on one side kept — never weaker than either side. Two moves
  that cannot both hold (two `--accept-new`s to different values, a raise
  against a lowering) are left as conflict markers, exit 1. Opt in with a
  `.gitattributes` line and a `git config` line, which `tidemark init` now
  prints: [adopting § When the baseline conflicts](docs/adopting.md#when-the-baseline-conflicts).
- **Report-only mode for any check, with an end date** (#91):
  `"checks": { "<id>": { "mode": "report-only", "until": "YYYY-MM-DD" } }`.
  Its findings are shown and marked `advisory`, but never fail `check`; after
  `until` (read by `HEAD`'s commit time, as a waiver's expiry is) the check
  enforces. The text report counts the report-only checks and the days left
  on each, and names those whose date has passed. A check that reports only
  by design is unaffected when the mode ends; its `ceiling` still applies.
  The way to take a new check in without a hurried `--accept-new`
  ([releasing](docs/releasing.md)).
- **The change map follows Rust, Go, Julia and Bash** (#94). A change to
  one of their files used to be `unmapped`; now `tidemark impact` lists the
  tests that reach it. Rust: `mod x;`, `#[path]` and `crate::`/`super::`
  paths; Go: imports under `go.mod`'s module, and the files of one package;
  Julia: `include` and `using` of the package `Project.toml` names; Bash:
  `source` of a path written out or from the script's own folder, and a
  bats test's `load`. A path
  built from a variable (`source "$DIR/x.sh"`) is never guessed: it is
  `unresolved`, and a changed file it may name stays `unmapped`. The
  default `impact.tests` gain `*_test.go`, `tests.rs`, `tests_*.rs`,
  `*_tests.rs`, `runtests.jl`, `test_*.sh`, `*_test.sh` and `*.bats`.
  `cycles` now reads Julia (two files that include each other), and still
  leaves Rust and Bash out ([ADR-0006](docs/arch/adr-0006-change-map.md) §5).
- **Ask the registries about new dependencies: `registries: true`** (#86).
  An opt-in step of the Action asks npm, PyPI, crates.io and the Go proxy
  whether each direct dependency above the mark exists and how old its
  first release is, and ratchets the answers (`sarif:tidemark-registries`:
  `missing`, `young` under `registries-min-age-days`, 30). Only package
  names leave the runner; private scopes, indexes, registries and
  `GOPRIVATE` modules are not asked about. Needs Node on the runner (ADR-0007).
  The binary stays offline: its JSON report now lists the
  new direct dependencies as `newDependencies`, with manifest and
  ecosystem, and `dependencies` reads `go.mod`'s direct requirements as
  `new-dependency`, report-only. [The Action](docs/action.md#new-dependencies-and-their-registries).
- **`agent-instructions`** (#84): over the files agents load as
  instructions, `dead-import` (an `@path` import the tree does not have),
  `placeholder` (angle-bracketed prose or a `TODO`/`TBD` standing alone)
  and `size` (the bytes a root file loads at start-up with its imports,
  transitively, an import cycle measured once; over `maxBytes` it may only
  fall). Settings: `instructionFiles`, `roots`, `maxBytes`.
- **Which languages each check reads: `tidemark languages`, and the report
  says what it skipped** (#89). A check skips a file whose language's pack
  lacks what it needs, so no findings there meant either clean or not looked
  at. Each check now declares its needs (`Check::reads`); `tidemark
  languages` prints the table of checks by language from those needs and the
  packs' capabilities, and `docs/checks.md#languages` holds it (`npm run
  docs:languages` regenerates it; a test fails when it is stale). `tidemark
  report` names, once per run, each check that skipped a language the
  repository has (`test-mocks: go`); `check` stays quiet about it.
- **Strict mode: `baseline.strict` in config, or `check --strict`** (#87).
  Off by default. `check` then fails while a baseline entry that fell —
  fewer findings, a smaller measure, or its file deleted — is still recorded
  at its old value, names each one, and prints the fix, `tidemark baseline`
  (shrink-only). Without it, the slack a cleanup left stays open until
  someone lowers the mark. Not applied to `--base` or `--changed`;
  [adopting §5](docs/adopting.md#5-living-with-it) recommends it once a
  repository is past adoption.
- **Rounds side by side: `tidemark overview --rounds initial=<ref>,round1=<ref>,…`**
  (#73). A command of its own, report-only. Each ref's tree is read from
  git's objects and measured by today's config, so every round is judged by
  the same rules. Per round: totals (files, code lines, functions, methods,
  classes by kind, mean health), findings per rule and per top-level
  directory, functions per fixed complexity and parameter band, the most
  complex and widest functions and the classes with the most methods
  (`--top`, default 10); and, first round to last, the files whose code
  lines or health moved most. `--format json` writes `tidemark/overview@1`,
  defined field by field in [the overview](docs/overview.md); text is a short
  summary. A ref that does not resolve, a round name given twice and fewer
  than two rounds are refused.
- **The overview as one page: `tidemark overview --rounds … --format html
  --output overview.html`** (#74). A self-contained page to keep as a CI
  artifact, drawn from the same `tidemark/overview@1` value, never
  recomputed: every number on it is one the JSON holds. Inline CSS and SVG
  charts; no script, font, image or fetch, and a Content-Security-Policy
  that allows only its inline style, so it opens from disk and from an
  artifact alike. Every path, name, rule and ref from the scanned
  repository is escaped. `overview@1` is settled for the release.
- **Each file's classes in the JSON `inventory`** (#71). An entry lists
  the class-like types its file declares as `classes` — `name`, `kind`
  (`record`, `exception`, `interface`, `enum` or `class`), `methods`,
  `codeLines` and `line` — from a new `classes` capability in the Python,
  JavaScript/TypeScript, Rust, Go and Julia packs. A Rust or Go type counts
  the methods of every `impl` or receiver in its file. Kinds come from the
  declaration alone: a base imported from another module is not resolved.
  The key is omitted for a file that declares no class.
- **Hotspots over a window of time: `report --since <window>`** (#72).
  `30d`, `12w` or a date ranks the hotspots by the commits in that window,
  counted back from HEAD's commit, with no base commit to name. With
  `--base` too, the base judges the findings and the window ranks the
  hotspots; the JSON adds `hotspotsWindow`. `check --since` is refused: a
  window judges nothing. A malformed window (`30`, `30x`) or a date after
  HEAD's commit is refused with a message saying what is accepted.
- **Every file's code lines in the JSON report** (#70). `report --format
  json` (and `check`) gains `inventory`: each file the run read, with its
  `path`, `language`, whether it is a `test`, and its `codeLines` — the
  count `size` limits and hotspots report, now one function so the three
  cannot drift. A file holding no function is listed too; a skipped or
  excluded one is not. Absent with `--changed`. The text and Markdown
  reports are unchanged.
- **A health entry names its function's `owner`** (#69): the class, Rust
  `impl` type or Go receiver a method belongs to, so two same-named methods
  in one file read apart in `report --format json`. Beside the key, not in
  it: no finding's key changes, the baseline stays at version 2, and
  `tidemark/health@1` scores as before. A free function carries no `owner`.
  [docs/health.md](docs/health.md).
- **Hooks for Gemini CLI, Codex and GitHub Copilot, and `tidemark mcp`**
  (#44). `tidemark init --agent-hooks --agent gemini,codex,copilot` writes
  the edit and stop hooks to `.gemini/settings.json`, `.codex/hooks.json` and
  `.github/hooks/tidemark.json`. `tidemark hook <kind> --agent <name>` hands
  findings back the way each agent reads them. `tidemark mcp` is a stdio-only
  Model Context Protocol server with two tools, `check` and `explain`. With
  no `--agent`, Claude Code's hooks are unchanged.
- **`duplication`** (#40): copied code found natively, on every runner and
  with nothing downloaded. A function's body as its tokens (comments left
  out, names and literals kept), compared by 10-token shingles; one finding
  per pair on the later copy, keyed by the other copy's path, both names and
  a hash of both bodies' tokens, never a line. Every language with the
  `functions` capability; imports, top-level tables, test files and test
  functions, and files marked generated are not compared. It sits beside the
  Action's `jscpd`, which stays for languages without a pack and copies that
  are not a whole function. Six copies it found in Tidemark itself are now
  one function each.
- **Go at parity with the other packs** (#92): `go.mod` says which
  import paths are the repository's own (the change map follows them across
  packages) and which modules are required; `testing` reads gomock and
  testify mocks and self-writing golden files; and the pack gains
  `records`, `seams`, `literals`, `gates`, `dispatch` and `mutation`
  (`tidemark mutate` guards only Go statements that declare nothing, so
  every mutant compiles; one that does not build is invalid, not killed).
  Go satisfies an
  interface without naming it, so `single-implementation` matches a type's
  methods, across files and through what it embeds, against an
  interface's. Still not read: `test-only-code` (a Go import names a
  package's folder, not a file) and `style-literals`
  ([ADR-0003](docs/arch/adr-0003-rust.md) §8).
- **Go** (#41): a language pack for `.go` files, with the `functions`,
  `health`, `modules`, `text` and `testing` capabilities, so `size`,
  `complexity`, `stubs`, `layers`, `calls`, `escape-hatches`, `env`,
  `config-in-code`, `hidden-unicode`, `error-handling`, `test-count`,
  `test-assertions`, `test-sleeps`, `test-tautology` and `property-runs`
  read Go. `*_test.go` joins the default `tests`. Not yet: `go.mod` (so `dependencies`,
  `cycles` and the change map's edges skip Go), mocks and self-writing golden
  files. The grammar, `tree-sitter-go` (MIT), is a new dependency
  ([ADR-0003](docs/arch/adr-0003-rust.md) §8).
- **A config per package, for monorepos** (#42). The root config's
  `packages` lists package folders (`*` matches one folder name); each one's
  own `.tidemark/config.json` sets checks for the files beneath it and
  inherits the rest from the package above it, else the root. Only `checks`,
  and only the checks that read one file at a time, may be set per package.
  Keys and the baseline are unchanged, and a repository without `packages`
  runs exactly as before. [Configuration § Monorepos](docs/configuration.md#monorepos).
- **A gate on a file's health falling since `--base`** (#39), opt-in:
  `complexity.maxHealthFall` (a number of health points, over 0 and at most
  9). With it set, `check --base <commit>` fails on a file the change
  touches whose line-weighted health mean fell by more than that since the
  commit — rule `complexity/health-fell`. Untouched and new files never
  fall; off unless set, and the score's formula
  ([docs/health.md](docs/health.md)) is unchanged.
- **Install routes outside the Action** (#45, [adopting §0](docs/adopting.md#0-install-it)):
  `scripts/install.sh` (and `scripts/install.ps1` for Windows) installs a
  release's binary, refused unless its SHA-256 is the one `action.yml`
  records at that tag; `.pre-commit-hooks.yaml` gives the pre-commit
  framework `tidemark` (`check --changed`, on commit) and `tidemark-full`
  (`check`, on push), running the binary you installed. **Windows**:
  `release-build` builds `tidemark-x86_64-pc-windows-msvc.exe` and the Action
  installs it on a Windows runner — both from the next release, the first
  whose `action.yml` records its checksum; until then `source: true`.
- **`tidemark impact --base <commit>`, the change map** (#54, #56,
  [ADR-0006](docs/arch/adr-0006-change-map.md)). One JSON document,
  `tidemark/impact@1` ([schema](schema/impact.schema.json)): the changed
  files, every test file that reaches one through imports with the path that
  links them, the changed source no test reaches (`unreached`), the changed
  code of a language whose imports it does not follow (`unmapped`: Julia,
  Bash and Rust today), the imports the graph could not follow, and the rules
  that matched. Imports resolve through workspace packages' `package.json`
  `exports`, TypeScript's `paths` and `baseUrl` from the nearest
  `tsconfig.json` or `jsconfig.json` and what it `extends` (#66; a miss
  through a `paths` key is `unresolved`, not silent), and Python's `src/`
  roots from `pyproject.toml`; a relative
  import of a file no pack reads (`./data.json`) is an edge too; the graph
  covers every tracked file, whatever `exclude` says. The walk stops at a
  test file by name, never at a helper in a test folder. `impact.rules` in
  `.tidemark/config.json` links paths no import joins (a migration and its
  tests). Report only: it never exits 1, and nothing else changes.
  `impact@1` is stable from this release: what a consumer may rely on, and
  how to read the map to select tests, is in [the change map](docs/impact.md#stability-impact1-is-stable).
- **`--format markdown`, and the Action's step summary** (#35). A fourth
  report format beside text, JSON and SARIF: the new findings as a short
  table (check, file, what to do), the counts, and the baseline entries that
  fell; a clean run is one line. Text a finding quotes from the scanned
  source is escaped. The Action appends it to the job's step summary by
  default, so a repository without code scanning sees its findings on the
  run's page; `summary: false` turns it off. The gate's exit code, the SARIF
  upload and the text report are unchanged.
- **A waiver can expire** (#34). `tidemark: allow <check> until 2027-03-01
  <reason>` waives through that day; after it the finding returns, says the
  waiver expired, and gates as new. "Today" is `HEAD`'s commit time, so a
  commit is judged the same on every run; outside a git repository a dated
  waiver waives. Existing waivers parse as before: only `until` followed by
  a date is an expiry, never a reason that mentions one.
- **A workflow linter, wrapped** (#37). `docs/wrapped-tools.md` shows how to
  run zizmor (and actionlint, through its SARIF template) at a pinned,
  checksum-verified version and import its SARIF: findings are
  `sarif:zizmor` / `sarif:github-actions-lint`, keyed by the flagged line's
  text, so a workflow growing a job does not make them new. Tidemark's own
  CI now runs zizmor over its workflows and `action.yml`, and pins every
  action in `ci.yml` by commit, as `release-build.yml` already did; its
  checkouts no longer keep the token on disk (`persist-credentials: false`).
- **`agent-config`** (#36): reads the settings agents trust as committed —
  `.claude/settings.json`, `.mcp.json`, and the MCP files of Cursor, VS Code
  and Gemini CLI (`files` replaces the list). Four kinds: `pipe-to-shell`
  and `allow-all` (high), `missing-script` and `unpinned-server` (medium).
  Static: nothing is fetched or run.
- **`dependencies`** (#33): imports against manifests, with no network.
  `undeclared` names the package and the nearest manifest; `new-dependency`
  makes adding a direct dependency a visible, reviewed step. JavaScript and
  TypeScript, Python, Rust and Julia; see [the checks](docs/checks.md).
- **Fuzz targets and a benchmark** (#38), for Tidemark's own development;
  nothing an adopter runs changes. `rust/fuzz/` is a crate of its own, never
  compiled into the binary, with a target for the Markdown reader, the config,
  the baseline, imported SARIF, in-line waivers, each language pack run
  through every check, and the manifest and `tsconfig.json` readers (#66); `npm run bench` times a full run over this
  repository's tree at a tag. `.github/workflows/fuzz.yml` runs both weekly
  and on demand.

### Changed
- **Where each vendored grammar patch stands upstream is tracked** (#96).
  `rust/vendor/README.md` lists every patch with its upstream pull request
  or issue, and `rust/vendor/upstream/` holds the text for the ones still
  to open. No grammar has released since the copies were taken, so none is
  dropped; parsing is unchanged.
- **Rust and Go class counts and sizes change in the overview** (#81). A
  Rust struct or union with a method in an inherent `impl` (`impl Foo { fn
  … }`) is now a `class`, not a `record`; trait impls alone (`Display`,
  `From`) leave it a `record`. A Go struct with a receiver method is a
  `class` too: Go satisfies interfaces implicitly, so any method counts. A
  Rust or Go type's `codeLines` is now its declaration plus its methods
  across every `impl` or receiver in the file, each line once, so it ranks
  beside a Python class, which counts its body. `totals.classes`,
  `largestClasses` and the JSON `inventory`'s `classes` move with it;
  Python, JavaScript/TypeScript and Julia are unchanged, and no finding's
  key changes.
- **The baseline is written one entry per line, sorted** (#43), so two pull
  requests that each lower the mark no longer conflict unless they moved the
  same entry or its neighbour. The JSON and `BASELINE_VERSION` are
  unchanged: every Tidemark reads both layouts, and the next `tidemark
  baseline` rewrites the file once, in a diff of layout only. On a conflict,
  take the base branch's file and run `tidemark baseline`
  ([adopting §5](docs/adopting.md#when-the-baseline-conflicts)).

### Fixed
- **Two Bash misreads no longer pass as clean** (#96). `echo 16#` with
  `$cmd` on the next line was read as one number, and `cat >f <<<` (or
  `cat <<<`) took its word from the next line; each is now a `parse`
  finding, as `bash -n` says. Over about 5,000 shell scripts, no other file
  gained or lost an error.
- **`dark-tests` no longer reports a gate that holds back no test** (#88):
  a Julia `if haskey(ENV, …)` with no `@test` inside it, or a helper's early
  return, was a finding of 0 tests; every test it could skip still runs.
- **Imported SARIF and coverage written on Windows** (#45): a
  `file:///C:/…` URI, and a test report's `C:\…\x.py`, now name the file
  under the root instead of none.
- **What an adopter reads, from outside Tidemark's repository** (#29, found
  checking #4). `init` ends with a link to the adoption guide's CI section
  at the binary's own tag, not `docs/adopting.md`, a path the adopter's
  repository does not have. Counts read as English: "1 finding", "1 file",
  "1 entry", never "finding(s)" or "1 findings" (`init`, `check`,
  `baseline`, `mutate`). The text report's wording is not an interface;
  a script that parsed it should read `--format json`. The documented
  workflows name `actions/checkout@v5`; `@v4` now warns that Node 20 is
  deprecated.

## [0.8.0] — 2026-12-09

### Adopters must
- **Re-baseline a repository that writes inline styles.** `style-literals`
  (#24) is on by default and new: a TS/JS repository with style objects sees
  its hand-typed sizes, colours and z-index values as findings on the first
  run. Run `tidemark report`, then `tidemark baseline --accept-new`, and
  review the diff; or switch it off (`"style-literals": false`).
- **Re-baseline a Python repository with imports inside functions.**
  `deferred-imports` (#14) is on by default and new: each import in a
  function body is a finding on the first run. Run `tidemark report`, then
  `tidemark baseline --accept-new`, and review the diff; or switch it off
  (`"deferred-imports": false`).
- **Re-record `tag-dispatch`'s entries once.** Its findings are re-keyed
  (#15): each file by the first three tags, alphabetically, that the file
  itself compares, not by the vocabulary's three most common, which a change
  in any other file could reorder, renaming findings in files nobody
  touched and forcing `--accept-new` on unrelated pull requests. Keys keep
  their shape (`A|B|C`) and `BASELINE_VERSION` stays 2, but on the first run
  a repository with `tag-dispatch` entries sees them fall and come back
  under their new keys. Run `tidemark baseline --accept-new` and review the
  diff: only `tag-dispatch` entries should change. The message still names
  the vocabulary's most common tags.
- **On a Mac, pin v0.8.0 or later.** Tidemark moved to a public repository
  under the same name, with its history and tags v0.1.0 to v0.7.0; their
  Linux binaries are the original ones, so an existing pin keeps working, but
  v0.5.0 to v0.7.0 here carry no macOS binary.
- **Expect `escape-hatches` findings in a Python repository** that writes
  `Any` in annotations or a forwarding `__getattr__` (#13): new kinds `any`
  and `getattr-forward`. Run `tidemark report`, then `tidemark baseline
  --accept-new`, and review the diff; or skip a kind (`"ignore": ["any"]`).
- **Expect `property-runs` findings** where a property test writes its run
  count below 100 (#22): raise it, set it where the suite runs, lower
  `minRuns`, or `baseline --accept-new` after review.
- **Expect `doc-claims`, `doc-links` and `dead-policy` findings** where an agent file or
  the README names what is gone, or a link leads nowhere: fix the document,
  or `baseline --accept-new` after review. Folders of copied or archived
  documents go in `doc-links`' `ignore`.

### Added
- `literals` (#11): one rule's wording or payload written by hand in many
  files — a string of at least three words, or an object of at least two
  entries made only of literals (a refusal of an error code and empty
  lists), in at least three files. Compared normalised (quotes, spacing, key
  order), so a second spelling is the same literal; docstrings, interpolated
  strings, log and format messages, import paths, types, keys and test files
  are not read. Python, TS/JS and Rust; Bash and Julia are skipped. One
  finding per copy, keyed by the literal, so a file's count can only fall.
  `minWords`, `minEntries`, `minFiles`, and `allow` with a `because` for a
  literal meant to be repeated. **Report-only**: its findings are shown and
  baselined but never fail `check`, unless `checks.literals.ceiling` is set
  and the repository holds more copies than that; they carry
  `"advisory": true` in JSON. Nothing to do on upgrade.
- `shapes` (#12): two types written for one role. `overlap` — two records
  of at least 4 fields whose field names overlap by 70 % or more (Jaccard,
  case and `_` ignored); `spelling` — two whose names stem alike
  (`Injected`, `Injection`, `INJECTED_ARGS`) in different files and share
  3 fields or more; two of one name must also overlap by 35 %. A record is
  a Python class's annotated fields and what its `__init__` sets on `self`,
  a TypeScript interface or object type, a Rust or Julia struct, or a
  constant listing field names (`*_ARGS`, `*_KEYS`, `*_FIELDS`, …), read
  by a new pack capability, `records`; the shell is skipped. A record and
  what it extends, tests, two languages, and a list beside the type it lists
  are never a pair. One finding per record, against the first it pairs
  with, keyed by the two names sorted (and the other's file when they are
  equal). **Report-only**, as `single-implementation` is: findings carry
  `"advisory": true` and never fail `check` unless `checks.shapes.ceiling`
  is set and passed. Settings: `overlap`, `minFields`, `ignore`, `ceiling`.
  Nothing to do on upgrade.
- **`escape-hatches` counts Python's `Any` and forwarding `__getattr__`**
  (#13). A Python repository sees new findings on its first run: `any` for
  each line with `Any`, `typing.Any` or `t.Any` in an annotation (a
  parameter, a return, a field, a `type` alias, nested as in `dict[str, Any]`),
  and `getattr-forward` for a `__getattr__` that returns `getattr(self.<attr>,
  name)`. `Any` as a value (`cast(Any, x)`, an import, a string annotation)
  is not counted. The two kinds ratchet apart; `"ignore": ["getattr-forward"]`
  skips one.
- `deferred-imports` (#14), on by default: in Python, an import inside a
  function, method or nested function, a `try` there included — the usual
  way to dodge an import cycle, which `cycles` does not follow. One finding
  per import, keyed by file and module, never by line, so each file's count
  of a module can only fall. Module-level imports (under `try`, `if` or a
  class too), `if TYPE_CHECKING:` blocks, the `__main__` guard and test files
  pass. `allow` lists modules imported lazily on purpose, each
  `{ "module": "torch", "because": "…" }` (a module covers its submodules;
  `because` is required). JavaScript's `import()` and `require` in a function
  are not counted: code-splitting with `import()` is lazy by design.
- `style-literals` (#24), on by default: sizes, colours and z-index values
  typed by hand into TS/JS style objects — a JSX `style` or `*Style`
  attribute, a binding named `*style`/`styles` or typed `CSSProperties`
  (or React Native's `ViewStyle`/`TextStyle`/`ImageStyle`), a function
  returning one, `StyleSheet.create`. A number or px/rem/em string for a
  spacing or size property is `size`; a hex, `rgb()` or `hsl()` literal in
  any property, or in a JSX colour attribute (`fill`, `stroke`, `*Color`),
  is `colour`; any numeric `zIndex` is `z-index` (medium). A name, member,
  call or `var(--…)` is a token and passes; `0`, `auto` and percentages are
  allowed by default. Counted per file and kind: the count may only fall.
  Settings: `sizes`, `allow`, `percentages`, `ignore`, `tokens` (the files
  that define the scale). Over one pilot's two front-end packages: 4,289
  sizes, 51 colours and 76 z-index values in 373 files.
- `doc-drift` (#19), report-only: a document `doc-claims` reads whose named
  files changed in `commits` (10) or more commits, or by `churn` % (50) of
  their lines, since the document's own last commit; keyed by document and
  file. The CLI reads the named files' history from git's objects (no diff
  of the working tree); a commit that only reformats does not count, and one
  that changed the document too counts as its review. Lockfiles, other
  documents, excluded and vendored files, and a path given as an example or
  said to be absent are not judged. Nothing is reported outside a repository
  or in a clone too shallow to hold the document's last commit. Gates only
  above a `ceiling`.
- `pairs` (#6), off until `rules` is set: what a repository declares must
  come in pairs (a catalogue case and the test that names it, a migration's
  table and its classification). Each side is a set of names, read by a
  pattern from file paths or text. A name on side `a` that side `b` lacks is
  `unpaired`, keyed by rule and name; one alone on purpose is waived on its
  line with a reason. The paired count per rule is a floor: deleting a paired
  item fails until a reviewer accepts it.
- `pairs` sides read a block's keys (#16): `within`, a list of patterns,
  each opening the block indented under the line it matches inside the last;
  names are read only from the innermost block's direct children. A
  catalogue's `verbs.handlers` keys against a registry dict's keys, each way:
  [docs/adopting.md](docs/adopting.md#names-a-catalogue-declares-against-the-codes-registry).
- `property-runs` (#22), on by default: a property test whose run count is
  written as a number below `minRuns` (default 100), in a test file:
  fast-check's `numRuns`, Hypothesis's `settings(max_examples=…)`, and
  proptest's `with_cases(…)`, `ProptestConfig { cases, … }` and
  `#[proptest(cases = …)]`, inside `proptest!` too. Lowering the count turns a
  failing property green as deleting an assertion does. A count read from the
  environment or a Hypothesis profile, or none, passes. Keyed by the test, or
  by the setting outside one, never by the number: raising 5 to 50 is not a
  new finding. A repository whose properties set a low count sees them; raise
  it, set it in CI, or accept them in a reviewed baseline.
- `doc-claims` (#146), on by default: a path, npm script, package or config
  key that an agent instruction file (`AGENTS.md`, `CLAUDE.md`,
  `.claude/skills/**`, `.github/copilot-instructions.md`, … at any depth),
  the root `README.md` or a spec names, and the tree no longer has. Read and
  matched as `decision-claims` reads a decision; `files` replaces the list.
  Over eleven repositories it found three: an AGENTS.md and a CLAUDE.md
  sending agents to packages that are gone.
- Commands in documents (#147), in `doc-claims` and `decision-claims`: a
  `make` target, `just` recipe or `cargo run --bin` binary the repository
  does not have, and a script run by path (`node scripts/x.mjs`, `./x.sh`)
  that is gone, in a code span or a fenced shell block (`sh`, `bash`,
  `console`, …; in a session, only prompted lines). No Makefile, justfile or
  crate: that runner is not judged; nor a Makefile whose targets are
  computed. An install in a fenced block is not read (often a tool), nor a
  path after a `cd`.
- `doc-links` (#148), on by default: a relative link or image in any
  Markdown file that leads to no file, or to a heading its target does not
  have (GitHub's ids, and HTML `id`/`name`). URLs, mail, templates,
  submodules, a documentation site's extensionless links, and archived spec
  changes (`documents.changes`, else OpenSpec's `changes/archive/`) are not
  judged. `ignore` and `images` settings. Over twelve repositories: 0–4
  findings each, and 21 in one repository's copied research notes.
- [docs/wrapped-tools.md](docs/wrapped-tools.md): API contracts (#155) —
  lint an OpenAPI contract with Spectral's SARIF and import it; a test holds
  that such findings keep their key when the contract grows.
- `flags` (#153), off until `defined` and `read` are set: a flag a JSON
  flag file defines that no code reads (`unread`), and a flag code reads
  (`read`'s first group, comments blanked) that no file defines
  (`undefined`).
- `versions` (#151), off until `sources` is set: each source is a file and
  an optional pattern (first match, first group); with no pattern,
  `package.json`'s, `Cargo.toml`'s or `pyproject.toml`'s own version. A
  source that disagrees with most (`disagrees`) or reads nothing (`unread`)
  fails. Tidemark checks its crate against its changelog.
- `dead-policy` (#152), on by default: a path in `CODEOWNERS` (where GitHub
  reads it) or a `.gitattributes`, or in an ignore list named in `files`,
  that matches no file. Only a pattern with a `/` is judged; a bare name or
  extension is policy for whatever may come. Twelve repositories: none.
- Diagrams (#154), in `doc-claims` and `decision-claims`: a Mermaid node's
  label or `click` target written as a path (`src/engine/run.rs`) that the
  tree does not have. A free-text label is not a claim.
- `requirement-ids` (#150), off until `ids` is set: a requirement is an id
  in a heading or list item of `documents.specs` (not under a heading that
  says removed); a test naming an id no spec has fails
  (`unknown-requirement`), and a requirement no test names is reported,
  never gating (`untested`).
- Decisions and the rules that hold them (#149): a `layers` or `calls` rule
  may say which record it enforces, `"decision": "<path>"`.
  `decision-records` fails a rule that names a record that is gone,
  superseded, rejected or deprecated (`stale-enforcement`), and with
  `unenforced: true` reports, never gating, an accepted record no rule names
  (`unenforced`) unless the record says `Enforced: no — <why>`
  (`exemptField`). Tidemark's own rules name ADR-0003.
- A link that leads nowhere is now `doc-links`' finding, not
  `decision-claims`' `missing-path` (that check keeps links to recognise a
  rename).
- `decision-claims` and `doc-claims`: a span with `&&`, `|` or `;` is read
  as the commands it holds, not one (`npm install && npm run x` installed
  packages named `npm`, `run` and `x`).
- `decision-claims` and `doc-claims`: a name just after "no", "not",
  "without", "never" or a possessive ("every product's `docs/kb/`") is not
  this tree's, and passes.
- The JSON report says which baseline entries fell (#143):
  `baselineFellEntries` lists each one's key, and its count (with its
  measure, for a measured key) in the mark and now; `now.n` is 0 when the key
  is gone. `baselineFell` stays the count. Text and SARIF are unchanged.

### Changed
- Release binaries are built in CI, each on a GitHub-hosted runner of its own
  platform (#3): `aarch64-apple-darwin` too, which a person used to build on
  their Mac. Each build remaps its source paths and is refused if a home
  folder is left in it (#7), and each binary gets a build-provenance
  attestation (`gh attestation verify`).
- Tidemark is licensed Apache-2.0 (#168): `LICENSE`, `NOTICE`, and the
  manifests say so; it had no licence, so all rights were reserved. Why:
  ADR-0004. The vendored grammars keep their own licences.

### Fixed
- `decision-records`' `one-way` read any lettered number in a sentence that
  says "supersedes" as a record (#10): `T-2` and `Phase-3` as records 2 and
  3, an issue's `#2` too, and the next item of a `Related: … · …` line. A
  claim now counts only a record's own prefix (the word its file names open
  with, such as `adr-2`, or an initialism, `ADR-0002`) or a link, and a `·`
  ends it. Counts can only fall.
- `test-assertions` (#20): a fast-check property under `fc.assert` asserts
  through what its predicate returns, as fast-check fails the run on `false`.
  `fc.assert(fc.property(fc.string(), d => decode(encode(d)) === d))` was
  reported as asserting nothing. `() => true` is trivial; a block with no
  `return`, `fc.check`, and a property never asserted are still reported.

False positives in `config-in-code`, found running 0.7.0 over a new Rust
repository. Every finding key is unchanged, so a baseline only loses entries.
The two pilots see no change; the Rust repository loses 12 of its 22,
all three high ones among them.
- A Rust file's own unit tests (#141): a literal inside `#[cfg(test)]` or a
  `#[test]` fn is a fixture, as one in a test file already was, for the
  endpoint, URL-credential and env-default rules. Packs gain `in_test`.
- A token that is a name (#140): a word-shaped value (`ExampleBot`, a
  crawler's robots.txt product token) assigned to a name ending in `token` is
  not a credential. A password or secret made of words still is.
- A path in a folder the walk skips (#169): `rust/vendor/x`, `target/…`, a
  nested repository. Its files are not listed, so `decision-claims`,
  `doc-claims` and `doc-links` reported it missing and `dead-policy` called its
  CODEOWNERS line dead. Such a folder is now passed like a submodule.

## [0.7.0] — 2026-11-27

### Added
- An `x86_64-unknown-linux-gnu` binary in each release (#125), cross-built
  on the self-hosted runners beside the aarch64 one, its SHA-256 committed in
  `action.yml` like the others: the Action runs on `ubuntu-latest` without
  `source: true`. Like the aarch64 binary it needs glibc 2.39 or newer.
- `documents.changes` (#132): `dirs`, `archived` and `deltas` globs for a
  repository's change folders (OpenSpec's layout is the README's example).
  With it, archived changes are not read, a delta is not compared with a spec
  or another delta, and a live change's files and the specs need no inbound
  link. Packs gain `fences`, the info-string names of their language.

### Fixed
False positives the pilots found in 0.6.0's new checks. Every finding key is
unchanged, so a baseline only loses entries. On the larger pilot 10,710 findings fall
to 8,904; on the smaller 370 fall to 321, and no new ones appear.
- `comment-narration` (#131): citing an issue with the constraint it sets
  (`#N: …`), or a decision followed by its reason, is no longer narration;
  `history` drops descriptive look-alikes ("as it now is", "would no
  longer").
- `doc-overlap` (#132): `.claude/**`, `NOTICE.md` and `NOTICES.md` join the
  default `roots`; a declared mirror's copy is no orphan; `copied-code`
  leaves out a source's comments and docstrings, and compares a fenced block
  that names a language only with files in it.
- `single-implementation` (#133): a factory returning an object literal
  typed as the interface is an implementation; an interface of fields only,
  or one another interface extends, is not a seam; a call on a bound value
  or literal, a directive or a type guard is work, not a pass-through.
- `test-mocks` (#134): a mock counts against the subject only where a test
  calls it, on the same object; a spy that calls through passes.
- `test-mirror` (#135): a `duplicate` needs most statements copied word for
  word, and a parametrised test is already the table; a `mirror` written as
  a template literal holding the parameters passes; a string with escapes is
  read as its whole text.
- `error-handling/masked` (#136), JavaScript: a `catch` returning a value the
  function also returns elsewhere, that its declared return type admits, or
  that a one-statement parse or storage read falls back to, is not masked.
- `source-pins` (#137): a tree walk through a helper, the test file's own or
  one it imports, names no file by the files it excludes.

## [0.6.0] — 2026-11-27

### Added
- `coverage/padded` (#106): with `--coverage`, a function every test that
  ran it asserts nothing (as `test-assertions` reads it), from a layer's
  per-test coverage — `coverage.layers.<name>.tests`: coverage.py's JSON
  report with `--show-contexts`, or a directory of V8 files, one per test. A
  layer without it is reported unmeasured (`perTest: false` in JSON, a line
  in the text report) rather than passing. Nothing to do on upgrade: a layer
  without `tests` reads as before.
- `doc-overlap` (#89): documents that say the same thing twice. `restated`
  (medium) — two Markdown files of 200+ words where 30% or more of the
  smaller one's 8-word phrases are in the other, one finding per pair, filed
  on the smaller and keyed by the other, so the baseline ratchets the number
  of pairs; found through a phrase index, not every pair. `copied-code`
  (low) — a fenced block of eleven or more words that half of one source
  file holds; a test that holds it pins the copy and does not count.
  `orphan` — a document no other document links to, outside `roots`
  (README, AGENTS, CHANGELOG, `.github/**`, …): **report-only**; with
  `orphanDays` and a git repository, only one no commit has touched for that
  many days before HEAD's commit. Every `.md` in the tree is read,
  whatever `exclude` says; `ignore` leaves archives and evidence out,
  `templates` take their phrases out of every other document, and `mirrors`
  (`source` → `copy` globs) exempt generated copies — the list's length is a
  measure, so it may only shrink, and a mirror that copies nothing is
  reported. On by default: a repository with restated documents sees them
  on its next `baseline`, and as new findings on `check` until then; one
  with an archive of spec changes wants `ignore` first.
- A Markdown reader for the document checks (#86, ADR-0003 §7): front matter, headings and their sections, paragraphs, list
  items with their task box, quotes, fenced code, links and code spans. Hand-written,
  with no new dependency.
- `documents` in `.tidemark/config.json` (#86): globs for decision records,
  specs and spec changes, a record's number pattern and status field, and the
  words for each status class. Optional; a misspelt key is refused like any
  other. The schema has it.
- `decision-records` (#87), the first check to read `documents`: over the
  records `documents.decisions` names, a body that opens "Superseded by
  ADR-N" under a Proposed or Accepted status (`status-body`), a supersede the
  other record does not name back by link, path or number (`one-way`), two
  records with one number (`number`), and a record over `maxBytes` (40,000)
  or `maxAmendments` (3), both measured. A status the record's words do not
  know, such as `Partially superseded by …` where only `Superseded` is the
  class's, is left alone. With `--base`, `report` also lists, report only,
  the records Proposed longer than `proposedDays` (30) since their first
  commit and the commits since the base that accepted `acceptedAtOnce` (5)
  or more at once (`decisionRecords` in JSON). Without `documents.decisions`
  nothing changes; a repository with it sees the findings on its next
  `baseline`, and as new findings on `check` until then.
- `doc-homes` (#88): Markdown outside `documents.homes`, a closed list of globs
  (`files`, and `generated` for what a generator writes), fails, whatever
  `exclude` says. `tidemark hook write`, a PreToolUse hook on Write that
  `init --agent-hooks` now installs, refuses a new Markdown file outside the
  homes before it is written. Without `homes`, nothing changes.
- `spec-folding` (#90): a live spec change whose every delta is already in
  the specs — each section of each delta at least `containment` % (default
  90) contained, by 8-word shingles — is reported as folded but not
  archived. A section that modifies a requirement restates it, so one whose
  rule is still the change's own keeps the change open. With `staleDays` and
  a git repository, a live change no commit has touched for that many days
  before HEAD's commit is reported as stale. **Report-only** (`"advisory":
  true`). It reads `documents.changes` and `documents.specs`, and finds
  nothing without them. Nothing to do on upgrade.
- The document checks share one view of the Markdown (#87–#91): every `.md`
  and `.markdown` file is read once, whatever `exclude` says (ADR-0003 §7.2),
  parsed once on first use, and handed to each check with `documents`, the
  list of every path in the tree, and the documents' ages. The ages —
  `decision-records`' Proposed for `proposedDays`, `spec-folding`'s
  `staleDays`, `doc-overlap`'s `orphanDays` — come from one read of git's
  history, made only when one of them will use it, and only of the files
  they name.
- `decision-claims` (#91): a path, `npm run` script, package or config key
  that an accepted decision record's *Decision* section names, and the tree
  or its manifests (`package.json`, `Cargo.toml`, `pyproject.toml`,
  `requirements*.txt`) no longer have. Reads only the records
  `documents.decisions` names, so a run without `documents` is unchanged;
  `sections` names the decision's heading, `keys` the JSON files whose dotted
  keys count.
- `single-implementation` (#93): an interface, abstract class or trait with
  one implementation, and a free function that only passes its arguments on
  to one call and that one call site calls — counted across files, tests
  included, so a seam whose second implementation is a test double passes.
  TypeScript, Python (`ABC`, `ABCMeta`; not `Protocol`), Rust and Julia; the
  shell is skipped. **Report-only**: its findings are shown and baselined but
  never fail `check`, unless `checks.single-implementation.ceiling` is set
  and the repository holds more than that many. Such findings carry
  `"advisory": true` in JSON. Nothing to do on upgrade.
- `comment-narration` (#82): comments that tell how the code got here ("no
  longer retries since #412", "this used to await …"), give an issue number
  as the reason ("#123: …", "per #2766"), or defend a decision
  ("deliberately", "never change …"). Counted per file and kind, never one
  instance: past `allow` (default 1) sentences of a kind a file gets one low
  finding whose measure the baseline ratchets. Upstream-bug references
  (`owner/repo#N`, a URL, "upstream"), inline `code` and licence headers are
  not counted. On by default; a repository with such files sees them on its
  next `baseline`, and as new findings on `check` until then.
- `error-handling` has two more rules (#83). `masked`: a handler that answers
  the failure with a literal or a default — `catch { return [] }`, `except
  Exception: return 0`, Julia's `catch; [] end`, Rust's `Err(_) => Ok(Vec::new())`.
  A typed result (`{ ok: false, error: e }`, `Err(_) => None`), a boolean
  predicate's `return false`, and a narrow handler's default for the failure it
  names (`except KeyError: return 0`, `Err(e) if denied(&e) => …`) are not
  counted. `log-rethrow` (low): a handler whose only statements are a log line
  and a rethrow of the same error; one that adds context (`raise … from e`,
  `{ cause: e }`) is not counted. Bash has no handlers. A repository with
  either pattern sees new findings; a broad Python handler that now reads as
  `masked` or `log-rethrow` leaves its `broad-catch` entry, which the baseline
  drops. Keys are unchanged.
- With `--base`, `report` and the JSON (`testFollowsCode`) list the tests
  that follow the code (#94): a test file whose assertion literals were
  rewritten in at least 9 of every 10 commits since the base that changed its
  subject (3 commits or more), so it pins what the code does today rather than
  what it should do. The subject is the source of the same language named as
  the test without its mark (`a.test.ts` → `a.ts`, `test_a.py` → `a.py`),
  nearest by directory. JavaScript/TypeScript, Python and Julia; report only,
  never a gate, and read from git's objects as the hotspots are.
- `test-mocks` (#84): tests that exercise their mocks rather than the code.
  `subject` (medium) — a mock of the module the test file is named after
  (`vi.mock`/`jest.mock` of it, `patch`, `patch.object`, `monkeypatch.setattr`
  or `vi.spyOn` on a name the test takes from it and calls); mocking an HTTP
  client, a database or any other collaborator passes. `only-mocks` (low) — a
  test whose every assertion is about a mock (`toHaveBeenCalledWith`,
  `assert_called_once_with`, `call_count`). `density` (low) — a file with
  more than `maxPerTest` (default 3) mocks a test. JavaScript, TypeScript and
  Python; `assertions` names helpers as `test-assertions` takes them.
- A check, `test-mirror` (#85), on by default. `mirror` (medium): an
  equality whose expected side is the body of the function the other side
  calls, with the call's arguments in its parameters' places —
  `expect(add(2, 3)).toBe(2 + 3)` beside `add = (a, b) => a + b`; it agrees
  with any bug in that body. Read in JS/TS, Python and Julia; Rust's
  `assert_eq!` holds a token tree and is not read. `duplicate` (low): a test
  whose body is another's in the same file once short, one-line literals
  are masked; a test driven by a table, `test.each` or `parametrize` is one
  test, and tests that differ in a fixture (a multi-line or long literal)
  are separate cases. `snapshot-count` and `snapshot-size` (low, measured):
  more than `maxSnapshots` (20) snapshot assertions in a test file, and the
  lines of the snapshots over `maxSnapshotLines` (50) — Jest/Vitest, syrupy,
  inline-snapshot, pytest-snapshot, insta, ReferenceTests.
- Coverage by test layer (#92): `coverage.layers` in `.tidemark/config.json`
  names one LCOV file (or several) per layer — unit, integration, e2e,
  campaign, in the repository's words — and `--coverage` reads them. A named
  function no layer runs is `coverage/uncovered`; one only `endToEnd` layers
  run is `coverage/end-to-end-only`; both ratchet, keyed by the function's
  name. The JSON report's `coverage` gives, per module, the share of lines
  each layer ran. A configured file that is missing or names no source is an
  error, not a pass. Without `--coverage` nothing changes. How to collect
  per-layer LCOV: [docs/wrapped-tools.md](docs/wrapped-tools.md).

### Changed
- The file read and the checks that look across files also run on every
  core (#77): a report on ~5,000 source files fell from ~7 s to ~5 s on 16
  cores. The output is unchanged.
- In a git repository a full `check`, `report`, `baseline` or `init` reads
  only what git tracks or would track (#123): what `.gitignore` or
  `.git/info/exclude` ignores is skipped, a tracked file under an ignored
  folder is still read, and your own `core.excludesFile` is not applied, so
  a checkout and CI's clone read the same files. Outside git the walk is as
  before. Entries for ignored files fall out of the mark: `check` says so,
  and `baseline` lowers it. `exclude` entries kept only for git-ignored
  folders (agent worktrees, scratch) can go.
- The Action downloads its binary through the GitHub API with a new `token`
  input, the job's `github.token` by default (#122), still checked against
  the SHA-256 in `action.yml`. A private Tidemark used from another
  repository needs a token with Contents read on it, given as `token`, in
  place of `source: true`: [docs/adopting.md §4](docs/adopting.md#4-gate-in-ci).
  The adoption guide now covers installing the binary, the aarch64-only
  releases (#125) and agent worktrees (#124).

### Fixed
- `parse/syntax` no longer reports valid code as broken (#110): `using` as a
  plain name in JavaScript and TypeScript (`using(x)`, `g(using)`); a `&` in
  JSX text that starts no entity (`Roles & access`); a here-string after a
  file redirect in shell (`cat >f <<<x`); a macro call's keyword arguments
  after an operator in Julia (`p || @m a b=1 c=2`, which with one argument was
  also misread); and a keyword quoted as a symbol in a Julia list
  (`f(x, :for)`; `return a, :end` was misread without an error). The JavaScript and Julia grammars are now patched copies
  too, each in `rust/vendor/` with a `TIDEMARK.md` saying what differs.
  Keys are unchanged; the other checks now read these files' trees whole, so
  they may find what the broken tree hid.
- `tag-dispatch` (#111): one switch on `"id"`, `"name"` and `"label"` no
  longer makes every `{ id, name, label }` literal a per-member table. A
  literal counts only when every key is a tag a branch compares and no two
  members share a value (Prisma's `select: { id: true, … }`, a row whose
  name is its label, are records); tables join branches, never each other,
  so records with fields in common no longer chain branches into one
  vocabulary; and a vocabulary needs a branch of `arms` tags, not a table
  alone. In the pilot repository the check's findings fell from 1,023 to
  480. Keys keep their shape; vocabularies that records had merged now
  report under their own tags, so a few findings move to a new key.
- `config-in-code` (#112): a key ending in `secret` that holds a Kubernetes
  object's name (`PULL_SECRET = "registry-pull"`) names a Secret and is not a
  credential; nor is a regular expression (`_TOKEN = r"[A-Z][\w-]+"`). A set
  of loopback names (`new Set(["127.0.0.1", "localhost"])`) recognises
  loopback as a comparison does and is not an endpoint. `0.0.0.0` alone binds
  every interface and is no longer reported; in a URL it is an
  `unspecified-address` endpoint, not loopback. Remaining keys are unchanged.
- `env` (#113): the variables Windows sets for every process (`APPDATA`,
  `PROGRAMDATA`, `SYSTEMROOT`, `USERPROFILE`, …, any case) are the platform's,
  like `HOME` and `PATH`: neither `undeclared` nor `outside-boundary`.
- `test-assertions` (#114): a helper that asserts in a module the test file
  imports (`from helpers import holds`, `import { holds } from "./world.js"`)
  counts, as one beside the test does; the import is resolved, so a helper of
  the same name the file never imports does not. The check now reads the
  whole run, not a chunk of it.
- `test-tautology` (#115): `self-equal` no longer reports a side that calls
  (`build("x") == build("x")` is a determinism test), and `constant-echo` no
  longer reports a member of a name the file assigns (`out.TMPDIR` after
  `const out = judgeEnv(…)`). Keys of what remains are unchanged.
- `escape-hatches` (#117): `{ skip: true }` is a skip only as a test call's
  options, and a `pytest.skip()` under an `if`, an `except` or a conditional
  is not counted as unconditional.
False positives found adopting v0.5.1; keys are unchanged, so a baseline
holding one sees it as fixed.
- `source-pins` (#116): a walk over a tree (`rglob`, `readdirSync`, …) that
  names one file only to leave it out no longer pins that file.
- `error-handling` (#118): a broad Python handler that cleans up and goes on
  with the error (`raise`, `raise e`, `raise … from e`) is not `broad-catch`,
  as the TypeScript `catch` that rethrows never was. `raise … from None`
  replaces the error, and is still reported.
- `complexity` (#119): a Julia method extending another module's function
  (`function Logging.handle_message(…)`) is not told to cut parameters its
  interface sets; they no longer count toward the health score either.
- `cycles` (#120): `from . import data` imports `pkg/data.py`, not
  `pkg/__init__.py`; a name that is no module still comes from the package.
- `test-only-code` (#121): a file a `package.json` script runs by path is
  wired in, not test-only.

### Adopters must
- **Expect new findings on the first run, and re-baseline.** These checks and
  rules are on by default and new in this release: `comment-narration`,
  `test-mocks`, `test-mirror`, `doc-overlap`, and `error-handling`'s `masked`
  and `log-rethrow`. `single-implementation` is report-only and never fails
  `check`. The other document checks find nothing until `documents` is set,
  and coverage nothing until `coverage.layers` and `--coverage` are. Run
  `tidemark report`, then `tidemark baseline --accept-new`, and review the
  baseline's diff as a list; or switch a check off (`"test-mocks": false`).
- **Expect fewer findings, too.** The fixes for #110–#121 and the skipping of
  git-ignored files (#123) take findings out: `check` says the mark fell, and
  `baseline` lowers it. `exclude` entries kept only for git-ignored folders
  can go.
- **A private Tidemark:** give the Action a `token` with Contents read on
  Tidemark (#122) in place of `source: true`.

## [0.5.1] — 2026-11-27

### Changed
- A run uses every core (#77): the files are parsed, and the checks run, on
  one thread per core, with the standard library only. A report on ~5,000
  source files fell from ~31 s to ~7 s on 16 cores. The output is byte for
  byte what one thread gives, so baselines are unchanged.

### Fixed
- A scan no longer walks into another repository below the root: a
  directory with its own `.git`, such as an agent's worktree under
  `.claude/worktrees` or a submodule (#75). Git skips these too. Each worktree
  is a whole copy of the repository, so a checkout holding several of them
  was scanned several times over: minutes, and findings in every copy.
- `check`, `report` and `baseline` say `tidemark: reading <root> …` on stderr
  when it is a terminal, so a long run no longer looks hung (#75). CI logs and
  pipes are unchanged.

## [0.5.0] — 2026-11-26

### Added
- The Action's `install: true` (#68): puts the verified `tidemark` binary on
  the PATH for the job's later steps and runs nothing, so a later step can run
  `tidemark report` itself. While this repository is private its release
  assets need a token to download; without one, add `source: true`. The binary's
  path is also the action's `path` output. Asking for a scan beside it
  (`sarif`, `import`, a wrapped tool) is refused rather than skipped.
- The sweep, `node src/sweep/main.mjs --org <org>` (#28): reads every repository a GitHub App can
  see and writes one JSON report per repository plus `index.json`. Static
  only: a shallow clone, Tidemark reads it, the clone is deleted; nothing
  from the repository is installed, built or run. A repository's own
  `.tidemark/config.json` is honoured; one without it is marked not adopted.
- The sweep refuses to start when the App's installation, or the token it
  mints, holds anything beyond read-only `contents` and `metadata`, and asks
  for exactly those two when it mints. The token is revoked at the end.
- `docs/sweep-workflow.yml`: the nightly workflow, its key held by the
  `sweep` environment (runs on main only).
- Hollow tests (#41, ADR-0002), five checks over TS/JS, Python and Julia:
  `source-pins` (a test that asserts one production file's text contains
  something, measured by its pins), `dark-tests` (tests skipped unless a
  variable is set that no CI file names, measured by the tests gated;
  `ci` lists runner scripts that set variables), `test-tautology`
  (`self-equal`, `constant-echo`, `self-golden`), `test-sleeps`, and
  `test-only-code` (`entries` exempts what a framework runs).
- `tidemark mutate` (#42): plants a bug under each pinned test, in a throwaway
  copy, and runs that test file alone with the command `mutate.commands`
  declares. Survivors are `mutation/survived` findings in the same baseline.
  `--record` lowers the mark, and `check` leaves those entries alone.
  `docs/mutate.md`, and `docs/mutate-workflow.yml` for a weekly run.
- `tag-dispatch` (#44): one closed vocabulary of tags switched on in many
  files, where an interface would make a new member one edit. A branch site
  compares one subject with 3+ tags (`arms`); sites are grouped by their tags,
  not by the subject's name, and per-member tables keyed by the vocabulary
  in several files count as sites (one table is the registry, credited).
  Graded by spread (`grades`), keyed by the vocabulary's three commonest tags,
  measured per file. `allow` names a sanctioned vocabulary with its reason;
  `typeof`, environment names, constants, one-letter locals and `ignore`
  (default `key`, `code`, `platform`) are not tags.
- Language packs, `src/lang/` (#44, #45): everything Tidemark knows about
  TS/JS, Python, Julia and shell — extensions, comment syntax, function
  finders, imports, tests, and what each check needs — behind one interface.
  The engine and the checks ask a file's pack; a new language is one file.
  No finding, key or count changes.

- `complexity` (#49): how tangled each function is, in TS/JS, Python and
  Julia — `cyclomatic` (over `maxComplexity`, 15, Lizard's default),
  `nesting` (control blocks over `maxNesting`, 4, ESLint's `max-depth`),
  `bumpy-road` (more than `maxBumps`, 1, of a function's top-level
  statements nested `bumpDepth`, 2, deep), `parameters` (over
  `maxParameters`, 5) and `conditional` (one `if`/`while` condition with
  over `maxConditionOperators`, 2, boolean operators). A nested function is
  measured on its own. Measured and keyed by the function's name. Tests are
  skipped unless `tests: true`. The function finders now also give each
  function's parameter count and, for TS/JS, its body's offsets.
- `check --base <commit>` and `report --base <commit>` (#51): judge the
  working tree against the mark as it stood at that commit — Tidemark's
  findings on that commit's tree, judged by today's config — instead of
  `.tidemark/baseline.json`. For a feature built over several pull requests:
  each story's PR is also judged against where the feature began. Imported
  tools are judged against the baseline file as committed at that commit.
  The JSON's new `mark` field says which mark a run used. `baseline` refuses
  `--base`. The flag name is stable: CI recipes call it.
- `--changed` (#52): only the files that differ from `HEAD` (or `--base`),
  tracked or new, with the checks that read one file at a time; the checks
  that need the whole repository are named and left to the full run. Short
  text output for an agent's edit hook (0.3 s on a 300-file repository).
- Hotspots (#53, part of #31): with `--base`, `report` and the JSON list the
  ten files changed in most commits since, with their code lines and their
  `size` and `complexity` findings. Report only; the exit code is unchanged.
- `--base` and `--changed` read git with object reads only — never a
  working-tree diff, so no clean filter, fsmonitor or hook of the scanned
  repository runs — and judge only the files git tracks or would track.
- A check may declare `perFile: true`: its findings for a file depend on that
  file alone. Fourteen checks do.
- The Action's `jscpd: true` (#50): duplicated code, found by jscpd v5's
  self-contained binary at the version the caller pins (`jscpd-version`)
  and refused unless its SHA-256 matches (`jscpd-sha256`), like osv-scanner
  and gitleaks. Its SARIF is imported as `sarif:jscpd`, keyed by jscpd's hash
  of the clone's text. `jscpd-args` passes options. Off by default; nothing
  changes for a repository that does not switch it on.

- `tidemark hook edit` and `hook stop` (#54): Claude Code hooks. After an
  edit, `check --changed`; before the agent stops, the full `check`, and
  `check --base $TIDEMARK_BASE` when that is set. Above the mark → exit 2,
  the findings on stderr for the agent; a second stop is let through. A
  Tidemark that cannot run exits 1 (shown to the person, not the agent).
- `tidemark init --agent-hooks [--force]`: merges those hooks into
  `.claude/settings.json`, keeping every other setting; idempotent.
- JSON `summary`: one sentence of at most 500 characters — how many findings
  are above the mark and the worst by name — for a portal's evidence.
- `docs/adopting.md` §7: the code-health loop — the hooks, and a CI job that
  judges a story against its merge base with main and against the feature's
  start, and reports both.
- The health score (#59): one open, explained number per function, 1.0 to
  10.0, model `tidemark/health@1` ([docs/health.md](docs/health.md)). 10
  under every limit; each measure over its `complexity`/`size` limit deducts
  `weight × (1 + log2(measure / limit))`; floor 1. Each score lists its
  deductions; per file the minimum and the code-line-weighted mean, per
  repository that mean. In `report --format json` as `health`, and the five
  lowest at the end of the `report` text. Report-only: no finding, no
  baseline entry, no gate. A change to the formula bumps the model version
  and is listed here.

### Changed
- Tidemark is a Rust binary (#61, ADR-0003). This release carries it for
  macOS arm64 and Linux arm64; the Linux binary needs glibc 2.39 or newer
  (Ubuntu 24.04 or later). On any other platform the Action builds it from
  its own checkout with `source: true`. The JavaScript is deleted: there is no `npx github:Oneirico/tidemark`
  and no `bin/tidemark.mjs` any more. What stays in JavaScript is the sweep,
  a Node script around the binary (`node src/sweep/main.mjs`).
- The Action runs that binary and needs no Node. It downloads the binary of
  the release it is pinned at, for the runner's OS and architecture, and
  refuses it unless its SHA-256 is the one committed in `action.yml` at that
  tag — a replaced release asset does not run — or unless it reports that
  version. It runs on macOS runners too (osv, gitleaks and jscpd stay
  Linux-only). New input `source: true` builds it from the action's own
  checkout instead, for testing the action before a release. The SARIF upload
  is pinned by commit. The inputs and the wrapped tools are unchanged.
- Baselines are `BASELINE_VERSION` 2. A version 1 file (written by the
  JavaScript Tidemark) is refused with a message to record it again.
- Patterns in settings (`config-in-code`, `layers`, `calls`, …) are Rust
  regular expressions: no look-around and no back-references.
- `calls` rules' `languages` takes pack ids: `javascript`, `python`, `julia`,
  `shell`, `rust` (was `js`, `py`, `jl`, `sh`).

### Adopters must
- Run the binary instead of `npx github:Oneirico/tidemark#…`: a release's
  binary checked against `action.yml` at its tag (README), or the Action's
  `install: true` in CI. Agent hooks written by an older `init --agent-hooks`
  run `npx`; write them again with `tidemark init --agent-hooks --force`.
- Drop Node from the job that runs the Action if nothing else needs it. The
  Action pinned at this release needs neither Node nor Rust.
- Record the baseline again: delete `.tidemark/baseline.json` and run
  `tidemark baseline`, then commit it in a reviewed diff. A version 1
  baseline fails every run until then.
- Rewrite any pattern in `.tidemark/config.json` that uses look-around
  (`(?=…)`, `(?!…)`, `(?<=…)`, `(?<!…)`) or a back-reference (`\1`); such a
  config is refused with the field named.
- Rename the languages in `calls` rules' `languages` to pack ids
  (`js` → `javascript`, `sh` → `shell`, …).
- Re-baseline. The seven new checks report the debt the code already has, and
  every one of it is new on the first run. Run `tidemark report` and tune it
  (`dark-tests.ci`, `test-only-code.entries`, `tag-dispatch.ignore`), then record with
  `tidemark baseline --accept-new` in a reviewed diff. Switch a check off
  (`"test-sleeps": false`) when you will not act on it this quarter.

## [0.4.0] — 2026-10-10

Wrapped tools: adopt a maintained tool the day it reports 400 things.

### Added
- `--import <tool.sarif>` (repeatable) on `check`, `report` and `baseline`:
  any SARIF 2.1.0 log becomes findings of the check `sarif:<driver>`,
  ratcheted like Tidemark's own (#23). Keys from `partialFingerprints`, else
  the flagged line's text; severity from `security-severity`, else `level`.
  Per-tool `severity`, `exclude` and `noAccept` in the config's new `sarif`
  section. Waivers name the tool: `tidemark: allow sarif:gitleaks <reason>`.
- Secret scanners' findings (gitleaks, trufflehog, detect-secrets) are never
  recorded by `--accept-new` (#25).
- The Action: `import` for other steps' SARIF; `osv` and `gitleaks` run those
  tools at a caller-pinned version, refused unless the caller-given SHA-256
  matches (#24, #25). `docs/wrapped-tools.md`.
- Tidemark's Semgrep rule pack, `rules/semgrep/` (#26): request forgery from
  request input (JS/TS, Python, taint-tracked), environment fallbacks the line
  scanner cannot see, and handlers that log and return a default. Every rule
  has must-match and must-not-match cases (`npm run test:semgrep`). The
  Action's `semgrep: true` runs it with a caller-installed semgrep. Semgrep's
  path-prefixed ids are cut back to `tidemark.…` so baseline keys are stable.
- OpenSSF Scorecard through `import`, documented (#27).
- Imported findings under tooling paths drop one severity, as Tidemark's own
  do — except secret scanners'.

### Adopters must
- Nothing for existing checks. Each wrapped tool is opt-in; the first run
  that imports one reports its findings as new — record them with
  `tidemark baseline --import <file> --accept-new` (secrets excepted).

## [0.3.0] — 2026-10-10

More fitness functions — the checks a reviewer of agent-written code would
otherwise do by eye.

### Added
- `cycles` (#20): modules that import each other, one finding per strongly
  connected component, keyed by its members. Static module-level imports only
  (`import type`, dynamic `import()` and function-local Python imports are not
  edges); `pythonRoots` resolves absolute Python imports; `level: "dir"` finds
  cycles between directories.
- `size` measures functions in TS/JS (by brace, never an `if`/`for` block or
  an object literal) and Julia (to the `end` that closes `function`/`macro`,
  ignoring `x[end]` and comprehensions) as well as Python (#21).
- `test-assertions` (#22): tests with no assertion (medium) or only trivial
  ones (low). Local helpers that assert — or call one that does — count as
  assertions, found on their own; more can be named in `assertions`.
- `stubs` (#16): TODO/FIXME/XXX/HACK markers that open a comment (medium on a
  security-relevant line), not-implemented raises outside abstract methods,
  empty Python bodies, placeholder text — in runtime code.
- `hidden-unicode` (#19): bidirectional overrides and Unicode tag characters
  (high) and zero-width characters (medium; low inside a string), in source
  and in agent instruction files. High findings cannot be recorded by
  `--accept-new`.
- `calls` (#17): a call pattern allowed only in the files a repository names.
- `test-count` (#18): a test file's number of tests is a floor in the
  baseline — it may rise, a fall fails until accepted. Baselines gain an
  optional `floors` section (additive; older baselines read as having none).

### Fixed
- A JS template literal nesting another inside `${…}` ended early, flipping
  string state for the rest of the file — every check read those lines wrong.

### Adopters must
- Expect new findings from seven new checks and from `size` now measuring
  TS/JS and Julia functions. Run `tidemark report`, then
  `tidemark baseline --accept-new` to record them — except high
  `hidden-unicode` findings, which need fixing or a reasoned waiver — and
  review the baseline's diff.
- Run `tidemark baseline` once to record the `test-count` floors.

## [0.2.0] — 2026-10-10

Adoption-ready.

### Added
- `tidemark init` writes a starter config naming every check, records the
  first baseline, and suggests the organisation's own domains without writing
  them (#8).
- The waiver rate per rule, in the JSON report (`rules`) and as a warning in
  the text report when a rule passes 10 % with at least 5 waivers (#11).
- Full validation of `.tidemark/config.json` at every depth, and its JSON
  Schema: `tidemark schema`, `schema/config.schema.json` (#13).
- The adoption guide, `docs/adopting.md` (#10); this changelog and the
  release procedure (#14).

### Fixed
- Code-shape rules (`any`, `.only`, `.skip`, empty `catch`) no longer match
  text inside a string literal (#9).
- Strings that span lines — JS template literals, Python and Julia triple
  quotes — are tracked, so a `//` or `#` inside one is no longer read as a
  comment and the URL after it is no longer hidden (#12).
- A waiver trailing a line of code no longer also waives the line below it.

### Adopters must
- Fix any misspelt setting in `.tidemark/config.json`: it was ignored before
  and is now an error (exit 2) naming its path.
- Expect the counts to move slightly: findings inside strings disappear, and
  findings inside multi-line strings appear. Run `tidemark report`, then
  `tidemark baseline` — or `--accept-new` for the few that newly appear,
  reviewed in the baseline's diff.

## [0.1.1] — 2026-10-10

### Fixed
- `package.json`, the README and `action.yml` named v0.1.0, a tag that does
  not exist (#2).

## [0.1.0] — 2026-10-10

First release: six checks (`config-in-code`, `env`, `escape-hatches`,
`size`, `error-handling`, `layers`), the ratchet, waivers, text/JSON/SARIF,
the composite Action. Never tagged; v0.1.1 is the same code.
