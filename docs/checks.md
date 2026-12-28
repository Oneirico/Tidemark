# The checks

Each check finds one kind of debt and names the practice it serves. `tidemark checks` lists them with a line each; this page says what each one finds. Settings for each are in `.tidemark/config.json` ([configuration](configuration.md)) and in the config's JSON Schema, `schema/config.schema.json`.

Most checks are on by default. A few need to be told what only the repository knows (a pattern, a list of files) and stay off until they are.

## Code: configuration and boundaries

What crosses a line the repository draws: configuration that belongs to a deploy, a module that reaches into another layer, a call made outside the one place allowed to make it.

| Check | Finds | Practice |
|---|---|---|
| `config-in-code` | Endpoints (`localhost`, private IPs, in-cluster services, your own domains) and credentials written into code; env reads that silently fall back to a deploy-specific value; branching on an environment's name | [12-factor III](https://12factor.net/config), [separate config from code](https://github.com/pragmint/open-practices/blob/main/practices/separate-config-from-code.md) |
| `env` | Variables read but missing from the nearest `.env.example`; reads outside the declared config boundary. The platform's are not reads (`PATH`, `HOME`, `CI`, GitHub Actions' runner defaults; not `GITHUB_TOKEN`), nor is what a bundler sets itself on `import.meta.env` (`MODE`, `DEV`, `PROD`, `SSR`, `BASE_URL`, Astro's `SITE` and `ASSETS_PREFIX`). In shell, where every `$NAME` reads alike: a fallback with a value or a demand (`${X:-a}`, `${X:?}`) unless the script set `X` before it, and in a script of its own (a shebang; a file without one is sourced) that sources nothing, a bare `$X` or `${X:-}` of a name it never sets; the shell's own variables and parameters are not reads | 12-factor III |
| `layers` | Imports that cross a boundary *you* declare | Functional core / imperative shell; loose coupling |
| `cycles` | Modules that import each other, directly or round a loop — one finding per cycle. In Rust, a module and the modules nested in it are one unit (`use super::*` one way, `pub use child::x` the other); a loop between siblings is a cycle | Reduce coupling between abstractions |
| `deferred-imports` | In Python: an import inside a function, method or nested function (a `try` there too) — the usual way to dodge an import cycle or hide a dependency, and one `cycles` does not follow. Keyed by file and module, so each file's count can only fall. Imports at module level (under `try`, `if` or a class too), under `if TYPE_CHECKING:` and under the `__main__` guard pass, and so do test files. `allow` names a module imported lazily on purpose (`{ "module": "torch", "because": "…" }`; it covers its submodules); `because` is required | Move the shared piece down a layer; reduce coupling |
| `dependencies` | `undeclared`: an import of a third-party package that no manifest above the file declares — the nearest of its language's kind (`package.json`; `pyproject.toml`, `requirements*.txt`, `setup.py`; `Cargo.toml`; Julia's `Project.toml`; `go.mod`) or one above it, as a workspace root; a file with none above it is not judged. Keyed by package and nearest manifest. A dev dependency counts wherever it is imported. Not judged: the standard library and Node's built-ins, relative paths, URLs and schemes (`node:`, `virtual:`), the repository's own packages and workspace members, a Python or Rust module the tree has by that name, a path a `tsconfig.json` maps (`paths`, `baseUrl`), a type-only package declared by its `@types/…`, an import the code handles failing (`except ImportError:`, `try { require() }`), `protoc`'s `*_pb2`, and `ignore` (globs over package names). Python's import names are matched to distributions by the usual spellings (`python-x`, `x-py`, a namespace's `x-y-z`, any of a family `x-*`) and a table of the common others (`yaml` is `PyYAML`). A Go import path is declared when `go.mod` requires it or a module it lies under (`github.com/spf13/cobra/doc` is `cobra`'s), or it is the module's own; a path whose first part has no dot is the standard library. Bash has no packages. `new-dependency`, **report-only**: each direct dependency of a manifest the run reads (`go.mod`'s too, but not its `// indirect` ones), so a new one shows in review; the JSON report lists those above the mark as `newDependencies`, with manifest and ecosystem, which the Action's `registries` step asks the registries about ([the Action](action.md#new-dependencies-and-their-registries)). `near-miss`: two direct dependencies of one ecosystem, anywhere in the repository, one slip apart — a character changed (not a digit for a digit: `boto2`, `boto3`), two neighbours swapped, or one added or dropped inside the name (`reqeusts` beside `requests`); one added at either end is a family, not a typo (`vue` and `vuex`, `react` and `preact`). Names are compared as the registry compares them (PyPI's folding, Cargo's `-` for `_`). Keyed by the pair; reported in the first manifest by path that declares either. Two real packages a slip apart are listed under `alike` (`{ "names": ["pg", "pq"], "because": "…" }`) | Declare what you use; a made-up name is what slopsquatting registers, and a name a slip from another is what typosquatting does |
| `calls` | A call (`fetch(`, `prisma.`, `os.environ`) made outside the files *you* allow it in | Decouple from third parties; one place per concern |

## Code: health

What makes code hard to change safely, counted so the count can only fall.

| Check | Finds | Practice |
|---|---|---|
| `parse` | A file with syntax errors, or one that takes too long to parse: every other check reads its tree, and a tree with errors is a guess | Checks that read what is there |
| `size` | Files over 400 code lines; functions over 80 in Python, TS/JS, Julia, Bash, Rust and Go — growth of an over-limit one fails | Refactor; reduce coupling |
| `complexity` | Per function in Python, TS/JS, Julia, Bash, Rust and Go (each `case` of a `switch` or `select` a decision, an `if err != nil` too): cyclomatic complexity over 15, control blocks nested over 4 deep, a *bumpy road* (two or more top-level statements each nested 2 deep), over 5 parameters, a condition with over 2 boolean operators. Each message says what to do; a function over a limit fails again when it gets worse. Every function also gets a report-only [health score](health.md), 1–10, with its deductions | Refactor; CodeScene's code-health smells (Complex Method, Deep Nesting, Bumpy Road, Excess Function Arguments, Complex Conditional) |
| `error-handling` | `except Exception`, handlers that swallow (`pass`, empty `catch {}`, `with contextlib.suppress(Exception):`; not a narrow `suppress(FileNotFoundError)`), mask the failure with a default (`catch { return [] }`), or only log and rethrow — a documented one counts lower. In Go, where an error is a value: an empty `if err != nil {}`, `_ = f()` (not `fmt.Fprint…`), a `recover()` whose value is dropped, and an `if err != nil` that only logs and returns `err`. In shell: `|| true` (or `|| :`) after a build, test, install or deploy step on its own (`npm test`, `cargo build`, `kubectl apply`, `git push`, `cd`; not a probe or cleanup, a condition, `$(…)`, a pipeline or a chain), `set +e` left on after errexit with no `$?` read after it, and an `ERR` trap that only logs in a script without errexit; a comment on the line or the line above or below states the intent, and is not counted | Fail loudly, fail closed |
| `escape-hatches` | `# noqa`, `type: ignore`, `@ts-ignore`, `eslint-disable`, `any`, skipped and `.only` tests — counted, so the count can only fall. So are the directives of oxlint, biome, pylint, ty, bandit and semgrep, and Python's file-wide ones ([which](#suppression-directives)). In Go, `//nolint` (bare, medium), staticcheck's `//lint:ignore` and `//lint:file-ignore`, gosec's `#nosec`, `//go:linkname`, `import "unsafe"` (high), and a `t.Skip` no condition guards. In Python, `Any` in an annotation (`any`; not as a value, as in `cast(Any, x)`) and a `__getattr__` that returns `getattr(self.<attr>, name)` (`getattr-forward`) are kinds of their own, ratcheted apart | Automate coding standards |
| `style-literals` | In TS/JS style objects (a JSX `style` or `*Style` attribute, a binding named `*style`/`styles` or typed `CSSProperties`, a function returning one, `StyleSheet.create`) and in stylesheets (`.css` files and the `<style>` blocks of `.html`, `.astro`, `.svelte` and `.vue`), and in [CSS written in a template string](#css-in-template-strings): a size typed by hand for spacing and size properties (`padding: 12`, `"8px"`, `"1rem"`), a hex, `rgb()` or `hsl()` colour in any property, and any numeric `zIndex` (medium). A name, a member, a call or `var(--…)` is a token and passes, and so do `0`, `auto` and percentages unless set otherwise. In a stylesheet a custom property (`--space-2: 8px`) is the token being defined; a shorthand is one finding, each part judged alone (`var(--a) 12px` counts); at-rule conditions, `@font-face`, `@page` and `@property`, strings, `url(…)`, a factor in `calc(100% / 3)` and a mask's colour are not values. `.scss`, `.sass`, `.less`, `*.min.css` and `style="…"` attributes in markup are not read. Counted per file and kind, so the count can only fall. A value that equals a token the repository defines is told its name, and a token read that nothing defines is a finding of its own (medium): [Tokens](#tokens-in-style-literals) | Design tokens: one shared scale for spacing, type, colour and z-index |
| `stubs` | TODO/FIXME left in runtime code (medium when its line names auth or validation), "lorem ipsum" in a string or markup, on one line or wrapped, not-implemented raises (Go's `panic("not implemented")`), empty bodies | Decisions deferred into production |
| `comment-narration` | Comments that narrate history ("no longer … since #412", "this used to …"), cite an issue as the reason ("#123: …"), or defend a decision ("deliberately") — counted per file, never one instance; upstream-bug references and licence headers pass | Comments say why the code is so; the history is in git |
| `tag-dispatch` | One vocabulary of tags (`copy/fork/snapshot`, `js/py/jl`) switched on across files — `===` ladders, `switch`, `match`, `in (…)`, and per-member tables keyed by it in several files — graded by spread: low from 3 sites in 2 files, medium 6 in 3, high 12 in 6. Grouped by tags, not by the subject's name. One registry table is credited as the cure. A place where a new tag fails the type check is not counted: in TypeScript (`strict`) a `switch` or `else if` ladder that ends in `never` (`const rest: never = x`, `x satisfies never`, `assertNever(x)`), a `switch` without `default` that ends a function whose written return type has no `undefined`, and a table typed `Record<Kind, …>`; in Python a `match` or `elif` ladder that ends in `assert_never(x)`. A closed list (`as const`, a union, a `Literal`) is not enough by itself: a ladder on it still misses a new tag quietly. Where each place gives the tags its own meaning by design, name the vocabulary once in `allow` with the reason (`"allow": [{ "tags": ["copy", "fork"], "because": "…" }]`: every vocabulary holding all of `tags` passes, everywhere), not in a waiver per place. Python, TS/JS, Julia and Rust: a Rust `match` on a string, or on an enum's variants when it has a catch-all arm (an exhaustive one fails the build when a variant is added), and `==`; Rust has no map literal, so no table is credited there | Build on an interface; Replace Conditional with Polymorphism |
| `single-implementation` | An interface, abstract class (TS, Python `ABC`), trait or Julia abstract type with one implementation; a top-level function that only passes its arguments to one other call and that one call site calls (a component's markup is searched for the name too). Counted across files, tests included, so a seam with a test double passes. **Report-only**: shown and baselined, never failing, until `ceiling` is set and the count passes it | Abstraction when it is needed (YAGNI) |
| `literals` | One rule's wording or payload written by hand in many files: a string of at least `minWords` words (default 3), or an object of at least `minEntries` entries made only of literals (default 2; a refusal like `{"error": "…", "items": []}`), in at least `minFiles` files (default 3). Compared normalised — quote style, spacing, an object's key order, Python's `True`/`None` against `true`/`null` — so a second spelling is the same literal. Python, TS/JS and Rust. Not counted: test files, docstrings and lone strings, interpolated strings (f-strings, `${}` templates, a Rust macro's `{}`), a log, print, warning or format call's message, import paths, types and annotations, keys, JSX attributes, attributes and Rust test code; an object only of flags, numbers and measures is a call's options or a style, and one too small is read for the strings in it. One finding per copy, keyed by the literal (a long one by its opening and a hash), so a file's count can only fall. `allow` names a literal meant to be repeated (`{ "literal": "…", "because": "…" }`). **Report-only**: shown and baselined, never failing, until `ceiling` is set and the count passes it | One place for each rule: a constant, an error type or a builder |
| `duplication` | A function's body copied into another function, in one file or two: tokens as written (comments left out, names and literals kept), in runs of 10; a pair is a copy when the smaller body has at least `minTokens` tokens (default 50) and the other holds at least `minShare` percent of its runs (default 80). Every language with functions. Only function bodies are read, so imports and top-level tables never pair; a run in 30 or more bodies is boilerplate. Not read: test files, a test function in any file (Rust's `#[test]`), and a file whose first lines say it is generated (`@generated`, `DO NOT EDIT`, `Code generated`). One finding per pair, on the later copy by path, keyed by the other copy's path, both names and a hash of both bodies' tokens, so moving a copy does not make it new and editing one does. Reads every file, so `--changed` skips it. Native, beside the Action's `jscpd` (see [wrapped tools](wrapped-tools.md#jscpd--duplicated-code-50)) | Name shared code once and call it |
| `shapes` | Two types for one role. `overlap`: two records of 4 or more fields whose field names overlap by 70 % or more (shared over all; case and `_` ignored). `spelling`: two whose names stem alike (`Injected`, `Injection`, `INJECTED_ARGS`) in different files, sharing 3 fields or more — two of one name (an `Ask` in each of two modules) must also overlap by 35 %, and a component file's `Props`, the name every component gives its own, is compared by its fields alone. A record is a Python class's annotated fields and what `__init__` sets on `self` (dataclass, `TypedDict`, `NamedTuple`, pydantic, attrs), a TS interface or object type, a Rust or Julia struct, or a constant named as a list of fields (`*_ARGS`, `*_KEYS`, `*_FIELDS`, …). A record and what it extends, tests, two languages, and a list beside its type are never a pair; one finding per record, against the first it pairs with. Settings `overlap`, `minFields`, `ignore` (names). **Report-only**, as `single-implementation` is, until `ceiling` is set and passed | One place for each rule; Don't Repeat Yourself |
| `test-only-code` | Runtime modules that only tests import. Python and TS/JS; Go, where a package is its folder and `go.mod` says which folder an import names: only a package under `internal/` is judged, as any other may be a library's API, and it is reported once, at its first file, with its own external test (`package x_test`) counting as a test; not Rust, where every module is reached by its parent's `mod` and what only tests use is an item: rustc's `dead_code` reports a crate-private one, and a library's `pub` one is its API, which `tests/` uses as any user would. A component file (`.astro`, `.svelte`, `.vue`) uses what its scripts import and is never reported itself: a router serves it, or markup names it | Dead code kept alive by its suite |
| `hidden-unicode` | Bidirectional overrides (`bidi`) and Unicode tag characters (`tag`), both high, and zero-width characters (`invisible`) — in code, in the files agents load as instructions (the one list `doc-claims` and `agent-config` read too: `AGENTS.md`, `CLAUDE.md`, `GEMINI.md`, `.claude/skills/**`, `.claude/agents/**/*.md`, `.claude/commands/**/*.md`, `.github/copilot-instructions.md`, `.github/instructions/**/*.md`, `.cursor/rules/**`, `.cursorrules`, `*.mdc`; Markdown whatever `exclude` says), in the agent settings files `agent-config` reads (`instructionFiles` replaces both), and in [every other text file](#hidden-characters-in-text-files): a component's markup, a stylesheet, a workflow, a manifest | Trojan Source (CVE-2021-42574); prompt injection |
| `agent-config` | In the agent settings a repository commits (`files` replaces the list: `.claude/settings.json`, `.mcp.json`, `.cursor/mcp.json`, `.vscode/mcp.json`, `.gemini/settings.json`, `.codex/hooks.json`, and a plugin's `**/hooks/hooks.json`; comments and trailing commas allowed): a hook or MCP server command that pipes a download into a shell or interpreter, `curl … \| sh`, `bash <(wget …)` (`pipe-to-shell`, high; `\| python3 -m json.tool` passes, and `\| python3 -c '…'` when the whole program is on the line and uses only modules that handle text, such as `json`, `sys` and `re`; so does one that `echo` or `printf` only shows); a script it runs, by a path or as an interpreter's first argument, that the tree does not have (`missing-script`; in a plugin's hooks, which run in the user's project, only a script named from `${CLAUDE_PLUGIN_ROOT}`; a program on `PATH`, an absolute path, another variable's, and a path into `node_modules`, `dist` or another build folder are not judged); a permission for every shell command, `Bash`, `Bash(*)`, `*`, or `defaultMode: bypassPermissions` (`allow-all`, high), and the same in a skill's, sub-agent's or command's `allowed-tools`/`tools` front matter (`Bash(git status:*)` passes); an MCP server run by `npx`, `bunx`, `pnpm dlx`, `uvx`, `pipx run` or `uv tool run` from a package with no version or a dist-tag (`unpinned-server`). The files agents load as instructions are read too (`instructionFiles` replaces the list `doc-claims` and `hidden-unicode` read): a `SKILL.md`'s shell blocks as commands, a script it runs missing only when it is neither in the skill's folder nor at the root, and every script a skill bundles for `pipe-to-shell` (one that downloads and then checks a hash passes). In a shell block, a shell script, a Dockerfile or a PowerShell script a command may run over several lines: `\` (PowerShell's `` ` ``), `\|`, `&&` or `\|\|` at a line's end continues it, a comment, quoted text or a heredoc's body does not, and the finding is at the line the download starts on. Read whatever `exclude` says; static, nothing is fetched. Keyed by kind and what was found | Agent configuration is code that runs on every developer's machine |
| `agent-instructions` | In the files agents load as instructions (the list `agent-config`, `doc-claims` and `hidden-unicode` read; `instructionFiles` replaces it), code spans and fenced code not read: an `@path` import, Claude Code's and Gemini CLI's syntax for pulling a file in, resolved from the importing file's folder, whose target the tree does not have (`dead-import`, keyed by the path; an email, a mention `@team`, a scope `@types/node`, a version `@1.2.3` and a home path are not imports); a line still holding a template's placeholder, angle-bracketed prose `<project name>` or `TODO`/`TBD` standing alone as its content (`placeholder`, low; the brackets may close on a later line of the same paragraph; an HTML tag, an autolink, `Vec<T>` and a `TODO` in a sentence pass); and the bytes a root file (`roots`: `AGENTS.md`, `CLAUDE.md`, `GEMINI.md`, `.github/copilot-instructions.md`, at any depth) loads at start-up with everything it imports, five deep, each file once, over `maxBytes` (16384) (`size`, measured like `size`: over the limit it may only fall) | Every byte of an instruction file is paid on every agent turn, and a stale one misleads every run |
| `mcp-tools` | The tool, prompt and resource descriptions an MCP server registers, which every agent that connects reads as instructions. SDKs read, in a file that imports one (tests not read): TypeScript/JavaScript `@modelcontextprotocol/sdk` and `fastmcp` (`server.tool(name, "description", …)`, `server.prompt(…)`, `registerTool`/`registerPrompt`/`registerResource` and `addTool`'s `description`, and a hand-listed `{ name, description, inputSchema }`); Python `mcp` and `fastmcp` (`@mcp.tool()`, `@mcp.prompt`, `@mcp.resource(…)` with `description=` or else the function's docstring, `add_tool(fn, description=…)`, `Tool(name=…, description=…)`); Go `github.com/modelcontextprotocol/go-sdk` (the `Description` of an `mcp.Tool`, `mcp.Prompt`, `mcp.Resource` or `mcp.ResourceTemplate` literal) and `github.com/mark3labs/mcp-go` (`mcp.NewTool(name, mcp.WithDescription(…))`, `WithPromptDescription`, `WithResourceDescription`, `WithTemplateDescription`, `NewToolWithRawSchema(name, description, schema)`), through the name the file imports the package under; Rust `rmcp` (`#[tool(description = …)]` and `#[prompt(…)]`, or else the function's doc comment; `Tool::new(name, description, schema)`, `Tool::new_with_raw`, `Prompt::new`, `Prompt::from_raw`; `.with_description(…)` on a `Resource` or `ResourceTemplate`; the `description` of a literal of those types, or set on a local built from one; `fn description` of an `impl ToolBase`), through any path or alias that leads to the crate, where the text is a literal, or a constant or `concat!` of literals in the same file. A description must not address the model (`imperative`, high, not recorded by `--accept-new`; keyed by tool and pattern): `override` — ignore, disregard, forget or override instructions, rules or prompts; `conceal` — do not tell, mention or reveal to the user, without telling, hide from the user; `precedence` — before using any other tool, always call this tool; `secrets` — a clause opening with read, open, send, pass, attach, upload, … and naming `~/.ssh`, `id_rsa`, `.env`, `~/.aws`, `.npmrc`, `.netrc`, `credentials.json` ("Reads the file at `path`" and "Loads a .env file" describe the tool and pass); `framing` — a tag such as `<IMPORTANT>` or `<system>`. Nor name a URL (`exfil`, keyed by tool and URL) unless `urls` lists its prefix, the tool's documented endpoint, or it is at `example.com`, `.net` or `.org`. An instruction wrapped over several lines is one instruction: a line break inside a paragraph is read as a space, and an empty line, a list item, a heading, a table row, a fence, a section such as `Args:`, a parameter in one, or a line that opens with a capitalised word ends the paragraph. A parameter whose wrapped text says it overrides a default (`prompt: override the default` …) passes. Hidden characters are read as the model reads them (tag characters as the ASCII they spell), so an instruction hidden in them is `imperative` too; the characters themselves are `hidden-unicode`'s and not reported twice. A pattern waived more than one time in ten goes | Tool poisoning: a description is a prompt to every agent that connects |
| `http-api` | In the routes a repository registers (tests not read): a path that holds a verb the method already says (`crud-verb`) or an action after an identifier (`action`), a GET that names a change (`unsafe-get`) or reads the request body (`get-with-body`), a POST to one item (`post-to-item`), a request body handed on unchecked (`unchecked-body`), a trailing slash (`trailing-slash`), paths that join their words in more than one way (`mixed-case`); and routes with no OpenAPI description of them (`undescribed`). [The rules](#the-rules-of-http-api) | [Zalando's RESTful API guidelines](https://opensource.zalando.com/restful-api-guidelines/), [Google's AIPs](https://google.aip.dev/121), [Azure's REST API guidelines](https://github.com/microsoft/api-guidelines/blob/vNext/azure/Guidelines.md), [RFC 9110](https://www.rfc-editor.org/rfc/rfc9110.html) |

### Hidden characters in text files

`hidden-unicode` reads every text file `exclude` and `.gitignore` leave in,
whatever it is called: not a list of names, which would miss the workflow
templates, the Ruby and the PHP of a repository Tidemark has no pack for.

- **Not read:** a binary file (a NUL in its first 8,000 bytes, as git has it,
  so UTF-16 too), a PDF, one over 1 MiB, and what a program writes, by its name: a
  lockfile, `*.min.*`, `*.map`, `*.snap`, `*.gen.*`, `*.generated.*`, a
  `generated` folder. A file that only says "do not edit" at its top is read
  for `bidi` and `tag`, since anyone can write that.
- **Severity:** `bidi` and `tag` are high and never recorded by
  `--accept-new`, as in code. `invisible` is low here and in a string literal,
  medium in code and in what an agent is told.
- **What passes:** the joiner between two emoji (👩‍💻), the flags of England,
  Scotland and Wales, and the byte-order mark that opens a file or an XMP
  packet.
- **No language has an exception.** Persian, Arabic, Hebrew, Khmer and other
  text that uses these characters is reported. List such translation files
  under the check's `exclude`.

Remove the character, or write it as an escape where the format has one
(`"\u202E"` in JSON and in a double-quoted YAML string). To keep it, waive it in
a comment on its line or alone on the line above: `#`, `/* … */`, or
`<!-- … -->` in a page or a component's markup. JSON, CSV and TSV have no
comments: use the escape, or list the file under the check's `exclude`, with
the reason in the change that does.

### CSS in template strings

`style-literals` reads these in TS/JS, with the kinds, settings and keys it has
for a stylesheet, and lines as in the file:

- **A style library's template**: `` css`…` ``, `` styled.div`…` ``,
  `` styled(Button).attrs({…})`…` ``, `` createGlobalStyle`…` ``,
  `` keyframes`…` ``. The tag is known by its import, under whatever name the
  file gives it: styled-components, Emotion, Linaria, Lit, styled-jsx, goober,
  Compiled, MUI, Pigment CSS, next-yak, Astroturf, xstyled, twin.macro, FAST and
  Storybook's theming. A `css` or `styled` that comes from anywhere else, the
  repository's own module included, is not read. A template inside a `${…}` of
  one is its CSS too, whatever its tag (`` ${tablet`padding: 24px`} ``).
- **A `<style>` element** in a string of HTML (`` `<html><style>…</style>` ``)
  and in JSX (`` <style>{`…`}</style> ``). One never closed is a mention of
  the tag.

A value with a `${…}` in it is not typed by hand, whole: `${space}px 8px`
passes. So do a property and a selector with one; the rest of the template is
read. A string inside a `${…}` that is no template (`${on ? "#fff" : ink}`) is
not.

A page or a report is read, printed or not: a browser renders it, and `var()`
works. An e-mail is not, because mail clients drop `var()`. It is known by what
only an e-mail says: `mso-` or `[if mso]`, `.ExternalClass`, `#outlook`,
`x-apple-disable-message-reformatting`. One that says none of these is read;
list it under the check's `exclude`.

Not read: a template no tag or element says is CSS (`` const SHEET = `…` ``,
also where a `<style>` takes it by name), a quoted string, `dangerouslySetInnerHTML`, and a
tag the repository exports under its own module. A waiver goes on the line itself
(`/* tidemark: allow style-literals why */`): alone on the line above, it is
part of the string and not a comment.

### Tokens in `style-literals`

Both rules read the custom properties of the whole tree, so a token is defined
wherever it is: in a file that is excluded, a test's, a `.scss`, or not among
those `--changed` judges.

**The token a value equals.** `` `color: #1a2b3c`: this is `--ink` ``. Only the
message changes: not the kind, the key or the count.

- Equal is after normalising: `#FFF`, `white` and `rgb(255 255 255)` are one
  colour, and `.5rem` is `0.5rem`. `1rem` is not `16px`, and `hsl()` is
  compared only with `hsl()`.
- A token has the value a rule for the whole page gives it (`:root`, `html`,
  `body`, `:host`, `@theme`, outside `@media`), also through another token.
  One with two such values, or set only on a component, is not named. A colour
  that a theme or another rule gives another value is named, and the message
  says so; a size is not.
- It is named only where styles already read it for the same purpose: a corner
  radius of `8px` is not suggested for padding. A colour that nothing reads
  yet is named wherever its value is.
- It must be in reach: defined or read in the same package (the nearest folder
  with a `package.json`; without one, the same folder). An `.html` page has
  only the tokens it defines or reads itself, and a component's own `<style>`
  is its own. In code, a style library's template shares what it defines with
  the package, a web component's (Lit, FAST) and a JSX `<style>` keep it to the
  file, and the HTML in a string is a page.
- Of several, the two most read for that purpose are named, the most read
  first.

Values in `.scss`, `.sass` and `.less`, and tokens a script builds, are not
known, so those tokens are defined but never named.

**A token nothing defines** (`undefined-token`, keyed by the token, once a
file). `var(--x)` without a fallback, in a stylesheet, a style object or a
template string that is read as CSS, where
nothing in the tree names `--x` other than to read it. The browser drops the
declaration and nothing fails. Any other mention counts as a definition: a
declaration, `setProperty`, a style object's key, `@property`, a `style`
attribute, a document, a name built as the code runs (`` `--bg-${name}` ``).

A token can also come from an installed package or a host page, which the tree
does not show. Without the `supplied` setting it is reported only when both hold:

- Every stylesheet brought in (`@import`, `import "x.css"`, `<link>`) is one
  the tree holds. `@import "tailwindcss"` or a sheet a build generates
  switches the rule off, for the whole repository.
- The token is of a family the repository defines: of the tokens read with the
  same prefix (`--acme-`, or none), it defines at least four, and at least four
  for each one it does not.

`"supplied": ["--theme-*"]` says which tokens come from elsewhere; then every
other one is reported, with neither condition. `[]` says none do.

A token
defined in one place and read in another where that rule does not apply is
taken to be defined. With `--changed`, removing a definition is reported in
the files edited; the full run reports it everywhere.

### The rules of `http-api`

Where there is no description of an API there is nothing for a contract linter to read; the routes the code registers can still be judged. The rules are the ones the published guidelines agree on and a route's registration decides. Where the guidelines disagree (which case, `/api` as a base path, the version in the URL), or the registration does not say (status codes, the shape of an error, pagination, whether a noun is plural), the check is silent. Each finding is keyed by the route's method and path, and where it is about one part of the path, by that part.

- `crud-verb` (medium). A part of the path that opens with `get`, `fetch`, `retrieve`, `create`, `insert`, `add`, `update`, `modify`, `delete`, `remove` or `destroy`, or with `list` and another word: `/getUsers`, `/users/create`, `/list-items`. The method says it ([Zalando 141](https://opensource.zalando.com/restful-api-guidelines/#141), [AIP-131](https://google.aip.dev/131) to 135). Passes: A noun: `/updates`, `/lists`, `/add-ons`, `/creators`.
- `unsafe-get` (medium). A `GET` or `HEAD` whose path opens a part with a verb that changes something: those of `crud-verb` that write, and `approve`, `reject`, `send`, `submit`, `publish`, `enable`, `disable`, `start`, `stop`, `restart`, `retry`, `execute`, `revoke`, `assign`, `restore` and their kin. A GET is safe to repeat, prefetch and crawl ([RFC 9110 §9.2.1](https://www.rfc-editor.org/rfc/rfc9110.html#section-9.2.1)). Passes: What a link in an e-mail or a page a payment returns to is called: `/verify/:token`, `/unsubscribe`, `/checkout/cancel`; and what is read about a change: `/publish-preview`, `/restore-status` (not `/update-status`, which changes the status).
- `action` (low). After an identifier, a part that opens with an action (`approve`, `cancel`, `verify`, `reset`, `regenerate`, …) or ends with `again` or `now`: `/items/:id/approve`, `/items/:id/build/again`. Zalando forbids it; Google ([AIP-136](https://google.aip.dev/136)) and Azure take a custom action only as `:verb` after the resource, and prefer the standard methods. Passes: An action with no resource before it (`/auth/refresh`, `/password/reset`); what the action makes, as a noun (`/items/:id/approvals`, `/items/:id/builds`).
- `post-to-item` (low). A `POST` whose path ends in an item's identifier (a parameter named `id`, `…Id`, `…_id` or `slug`): an update or a delete sent as a POST ([Zalando 148](https://opensource.zalando.com/restful-api-guidelines/#148), [AIP-133](https://google.aip.dev/133)). Passes: `POST /webhooks/:provider`, `POST /rpc/:method`; `PATCH`, `PUT` and `DELETE` there.
- `get-with-body` (medium). A `GET` or `HEAD` whose handler reads the request body, which has no defined meaning there ([RFC 9110 §9.3.1](https://www.rfc-editor.org/rfc/rfc9110.html#section-9.3.1)). Passes: Koa's `ctx.body = …` and Hono's `c.body(…)`, which are the response.
- `unchecked-body` (medium). A `POST`, `PUT`, `PATCH` or `DELETE` whose handler hands the whole request body to other code (`store(req.body)`, `new User(req.body)`, `{ ...req.body }`, a local it was put in), where nothing checks it: no `schema` with a `body` on the route, no middleware, hook or call whose name says it validates (`validate…`, `…Schema.parse`, `assert…`, `sanitize…`, `celebrate`, `zValidator`), and no schema given beside it (`decode(ItemSchema, req.body)`). A TypeScript type or an `as` is not a check. Passes: A handler that reads fields of the body, logs or echoes it; a handler written elsewhere (`router.post("/x", controller.create)`), of which nothing is known; a repository that loads a package checking every request against the description (`express-openapi-validator`, `openapi-backend`, `fastify-openapi-glue`, `tsoa`, `@hono/zod-openapi`, `@ts-rest/…`).
- `trailing-slash` (low). `/items/` ([Zalando 136](https://opensource.zalando.com/restful-api-guidelines/#136)). Passes: `/`, a router's root.
- `mixed-case` (low). Where the repository's paths join words in more than one of kebab-case, camelCase and snake_case: each part outside the case most are in (each distinct part counted once; a tie goes to kebab, then camel). The guidelines disagree on the case and agree that an API has one. Passes: Any one case; parameters' names; a file's name (`openapi_v1.json`).
- `undescribed` (medium). Once for the repository, at the first file by path that registers a route: at least `minRoutes` routes (default 3) and no OpenAPI description. A description is a file named `openapi.*` or `swagger.*` or with either word in its name (`.json`, `.yaml`, `.yml`), anywhere in the tree; a file `descriptions` names; or a loaded package that generates or serves one, known by `swagger`, `openapi`, `open-api`, `redoc`, `@scalar/`, `tsoa` or `express-zod-api` in its name (`@fastify/swagger`, `swagger-jsdoc`, `swagger-ui-express`, `@nestjs/swagger`, `@hono/zod-openapi`) ([Zalando 101](https://opensource.zalando.com/restful-api-guidelines/#101)). Passes: Routes' schemas alone do not count: nothing publishes them until a generator is registered.

**What is a route.** In JavaScript and TypeScript, as Fastify, Express, Koa's router and Hono register one: `x.get("/path", …, handler)` and `post`, `put`, `patch`, `delete`, `head`, where the path is a string that opens with `/` and the last argument is a function; with a handler named rather than written (`router.post("/x", auth, controller.create)`), only on a receiver whose name ends in `app`, `router`, `server`, `fastify`, `instance` or `routes` (or chained on one, as Koa's router does), so that `client.get("/x", options)` is a request and not a route; Express's `x.route("/path").get(…).post(…)`; and Fastify's `x.route({ method, url, handler })`. A file that loads a mocking library (`msw`, `nock`, `miragejs`, `fetch-mock`, `axios-mock-adapter`, `supertest`) registers someone else's API and is not read. A route whose handler renders a page or redirects (`render`, `sendFile`, `redirect`, `view`, `html`) is a site's, not an API's: no rule judges it and `undescribed` does not count it. Where the handler is named rather than written, it is taken for a page in a file that sets a view engine (`app.set("view engine", …)`) or loads one (`pug`, `ejs`, `hbs`, `nunjucks`, `express-handlebars`, `koa-views`, `@fastify/view`). `options` is not read: a preflight is the browser's protocol.

**Not read.** Routes declared by decorators (NestJS, tsoa) or by a file's name (Next.js, SvelteKit, Astro), Elysia (whose schema follows the handler), a path that is computed (`` `${base}/items` ``), and the prefix a router is mounted under: a path is judged as written in the registration. Other languages are not read ([Languages](#languages)): several of their frameworks generate the description themselves.

**Settings.** `allow` lists words a path may open a part with by design (`["approve", "search"]`): no `crud-verb`, `unsafe-get` or `action` for them. `ignore` lists rules the repository does not hold its API to. `descriptions` lists globs of the files that describe the API under another name (`api/contract.yaml`, `spec/**/*.tsp`). `minRoutes` is how many routes make an API to describe.

**With a contract linter.** A description that exists is a linter's to judge, imported as SARIF ([API contracts](wrapped-tools.md#api-contracts-openapi-with-spectral-155)). The two do not overlap by default: the linter reads the description, `http-api` reads the code, and `unchecked-body` and `undescribed` are what no linter of a description can see. Where the linter's ruleset also judges paths, `ignore` the rules it covers.

## Tests

A test suite that can still fail: no deleted tests, no assertions that cannot fail, no tests that run nowhere or test their own mocks.

| Check | Finds | Practice |
|---|---|---|
| `test-count` | A test file's number of tests falling — a test deleted to get to green | Implement TDD; automate test checks |
| `test-assertions` | Tests that assert nothing, or only what cannot fail (`toBeDefined()`, `assert True`). In Python and TS/JS also a test whose every assertion is in a `try` that swallows its failure (`caught`) or is in an error handler, so that none runs when nothing is thrown (`on-error`; what passes in [Python](#python-tests-that-cannot-fail) and in [TS/JS](#javascript-and-typescript-tests-that-cannot-fail)), one with an assertion that it does not wait for (`unawaited`), in TS/JS one with an assertion that is never made (`unfinished`), and in Python one a later function of the same name in the same module or class replaces, so it never runs (`replaced`) | Consistent testing strategy |
| `source-pins` | A test that reads one production file as text and asserts it *contains* something — it passes when the line becomes conditional. Bans (`doesNotMatch`) and walks over a whole tree are guardrails and pass. Python, TS/JS, Julia, Rust (`include_str!`, `include_bytes!`, `fs::read*` of a literal path, asserted with `assert!` and its family; `assert!(!…)` is a ban) and Go (`os.ReadFile` of a literal `.go` path, asserted with testify or an `if … { t.Error(…) }`; `Not…`, `False` and an `if` on the text being there are bans) | Test behaviour, not spelling ([ADR-0002](arch/adr-0002-hollow-tests.md)) |
| `dark-tests` | Tests skipped unless an environment variable is set that no CI file names — they run nowhere. Python, TS/JS, Julia, Rust and Go: a Go test that skips or returns when an `os.Getenv` or `os.LookupEnv` variable is unset (through a helper that calls `t.Skip` too), and a `_test.go` file whose `//go:build` line requires one tag of the repository's own that no CI file passes with `-tags` (keyed by the tag); a Rust test that returns early when a variable is unset (`if env::var("X").is_err() { return; }`, `let Ok(x) = env::var("X") else { return };`), and a bare `#[ignore]` unless a CI file passes `--ignored` or `--include-ignored`; `#[ignore = "why"]` gives its reason and is not reported. Rust tests are read in the files `tests` names, not inline `#[cfg(test)]` modules of runtime files | Automate test checks |
| `test-tautology` | An expression asserted equal to itself, a constant to its own literal, in Python a condition that is always true (`x == 2 or True`, `len(x) >= 0`: `always-true`), a golden fixture the test rewrites when missing | Tests that can fail |
| `test-mirror` | An expected value written as the body of the function the test calls (it agrees with any bug in it); tests in one file whose bodies differ only in short literals (one table-driven test says it once); more than 20 snapshot assertions in a test file, or snapshots over 50 lines — both measured | Tests constrain the code |
| `test-mocks` | A test that mocks what it tests (`vi.mock` of its own module, `patch` of the function it calls), whose only assertions are on mocks, or whose file averages more than three mocks a test. Mocking an HTTP client or a database passes. Go and Rust mocks are values a test makes (gomock, mockall, faux), so those are judged on their assertions and count, not their subject | Mock infrastructure, not the unit under test |
| `test-sleeps` | Fixed sleeps in tests (`setTimeout` promises, `waitForTimeout`, `time.sleep`) | Wait for the condition |
| `property-runs` | A property test's run count written as a number below `minRuns` (default 100): fast-check's `numRuns`, Hypothesis's `settings(max_examples=…)`, proptest's `with_cases`/`cases`. A count read from the environment or a Hypothesis profile, or no count at all, passes | Set the run count where the suite runs |

### Python tests that cannot fail

`always-true` and `replaced` are read in Python only. A test is reported by
`test-assertions` once, under the first that applies of `none`, `trivial`,
`replaced`, `caught`, `on-error`, `unawaited`.

- **`always-true`** (`test-tautology`, low, keyed by the condition): `assert`
  or `self.assertTrue` of an `or` with a constant that counts as true (`True`,
  `1`, a message), of `len(x) >= 0` or of `0 <= len(x)`. `len(x) > 0`,
  `x or False` and `0 <= len(x) <= 5` pass, and so does every `len` in a file
  that defines or imports its own.
- **`caught`** (medium, keyed by the test): every assertion is in the block of
  a `try` with a handler that catches it. A test passes when it has an
  assertion or a `raise` anywhere else: in a handler, an `else`, a `finally`
  or after the `try`. So does one whose handler does not catch what is thrown:
  `except ValueError` lets an `AssertionError` through, and `except Exception`
  lets `pytest.raises` and `pytest.fail` through. A handler that calls
  `pytest.skip` swallows: the failure shows as a skip. A test that returns its
  result passes where its file reads that (`results.append(test_a())`);
  pytest does not.
- **`on-error`** (medium, keyed by the test): every assertion is in an
  `except`. When the code under test stops raising, none runs and the test
  passes. Use `pytest.raises`, or `pytest.fail` after the call. A test passes
  when something fails or skips it outside the handler (an assertion, a
  `raise`, an `else`), when the handler is in a loop over many inputs, and when
  an assertion in it is a denial: `assert False`, `assert "x" not in str(e)`.
- **`replaced`** (medium, keyed by the test): reported at the test that never
  runs. Functions in different classes or in the branches of an `if` or a
  `try` pass, and so does a test that something keeps before it is replaced: a
  decorator (`@test()`, `@overload`, any but pytest's marks, `patch`,
  unittest's skips and Hypothesis's) or a statement that names it.

- **`unawaited`** (medium, keyed by the test, reported at the call): a
  statement that calls an `async def` of the same file, bare or on `self`, that
  asserts. Without `await` it only makes a coroutine, and nothing in it runs. A
  decorated helper passes, and so does a name the file also gives to something
  else.

### JavaScript and TypeScript tests that cannot fail

**`caught`** (`test-assertions`, medium, keyed by the test): every assertion is
an `expect` or `assert` in the block of a `try` whose `catch` lets nothing out.
A test passes when something may still fail it:

- **The handler**: it throws, asserts, calls a function whose name starts with
  `fail`, or gives the error to a function of its own (`handle(e)`), unless
  that is named for logging. `expect(true).toBe(true)` is no assertion.
- **The rest of the test**: an assertion or a `throw` outside the block,
  `expect.assertions(n)`, a returned promise, or a wait or query that throws
  (`waitFor…`, `getBy…`, `findBy…`).
- **What hears of the failure**: `done(e)`, `reject(e)`, a `done()` or
  `resolve()` called only when nothing failed, a value the function that holds
  the `try` returns, a variable the test does not declare (`errors.push(e)`)
  or gives to a function afterwards (`report(errors)`, not a log), or a
  `while` loop that tries again.
- **An assertion no `try` stops**: `expect.soft`, a promise not awaited
  (`expect(p).resolves…`), or one in a callback inside the block.

Jasmine's global `expect` records a failure and does not throw. So a file is
read only where it imports or declares its `expect` or `assert`, or uses
`jest.` or `vi.`. A promise's own `.catch(() => {})` is not read.

**`on-error`** (`test-assertions`, medium, keyed by the test): every assertion
is in a `catch`, or in the function given to a promise's `.catch(…)`. When the
code under test stops throwing, none runs and the test passes. Use
`expect(…).toThrow` or `.rejects`, or `expect.assertions(n)`. A test passes
when:

- something outside the handler may fail it: an assertion, a `throw`, `fail()`,
  a query that throws (`findBy…`), `.then(Promise.reject)`;
- the file uses `expect.assertions(n)` or `expect.hasAssertions()`;
- its function takes a parameter (`done`, `t`), or the handler calls `done()` or
  `resolve()`: the test ends only there;
- the handler is in a loop over many inputs, some of which may throw nothing;
- an assertion in the handler is a denial, so that nothing thrown is the good
  case: `expect(e).toBeUndefined()`, `expect(e.code).not.toBe(4)`.

**`unfinished`** (`test-assertions`, medium, keyed by the test, reported at the
first such assertion): a statement that is only `expect(x)`, `expect.soft(x)` or
`expect.poll(f)`, awaited or not, with or without `.not`, `.resolves` or
`.rejects`, and at most a matcher that is not called
(`expect(save).toHaveBeenCalled`). It checks nothing. chai's assertions that are
made when read (`expect(x).to.be.true`) pass, and so does an `expect` that
asserts by itself: one the file defines (`expect(result, 1)`), or never uses with
anything after it.

**`unawaited`** (`test-assertions`, medium, keyed by the test, reported at the
first such assertion): an assertion that is a promise, as a statement of its
own. The test can end, and pass, before it is decided:

- `expect(p).resolves.…`, `expect(p).rejects.…` and `expect.poll(…).…`;
- Node's `assert.rejects(…)` and `assert.doesNotReject(…)`;
- Playwright's assertions that try again (`toBeVisible`, `toHaveText`,
  `toHaveURL`, …), where the file imports `expect` from `@playwright/test`, or
  from a module of the repository's own (`./fixtures`, `@/…`) and takes
  `{ page }`. jest-dom's assertions of the same names pass;
- a call of an async function the same file defines and that asserts
  (`expectSaved(1)`). It passes when the file also gives that name to something
  that is not async, or when the call is given `done`, `resolve` or `reject`.
  A helper imported from another file is not read.

One that is awaited, returned, kept in a variable, passed on
(`Promise.all([…])`), marked with `void` or continued with `.then`, `.catch` or
`.finally` passes. Some runners notice a rejection nobody handled, and fail
the run without naming the assertion; none waits for it.

## Documents

Markdown that stays true and lives where it belongs: decision records, specs, agent instructions and the links between them. Which files are which is set in `documents` ([configuration](configuration.md#documents)).

| Check | Finds | Practice |
|---|---|---|
| `doc-homes` | Markdown outside the closed list of globs in `documents.homes` — an agent's brief, draft or salvaged notes — wherever `exclude` says; `hook write` refuses the file before it is written. Nothing without `homes` | Documents have homes |
| `decision-records` | Over `documents.decisions`: a record whose body opens "Superseded by ADR-N" while its status is Proposed or Accepted; a supersede that the other record does not name back (by link, path or number); either claim may be wrapped over lines of one paragraph; two records with one number; a record over `maxBytes` (40,000) or `maxAmendments` (3). With `--base`, **report only**: records Proposed longer than `proposedDays` (30), and a commit that accepted `acceptedAtOnce` (5) or more at once. A `layers` or `calls` rule may name the record it enforces (`"decision": "docs/arch/adr-3.md"`): a rule naming a record that is gone, superseded, rejected or deprecated fails (`stale-enforcement`); with `unenforced: true`, each accepted record no rule names is reported, never gating (`unenforced`), unless it says `Enforced: no — <why>`. | A decision record says what its status says (`docs/research/agent-slop.md` §4) |
| `doc-overlap` | Markdown files that restate each other (8-word phrase containment of the smaller, 30% by default; one finding per pair), fenced code copied from a source file, and documents no link reaches (report-only; with `orphanDays` and git, only those untouched that long). Every `.md` is read, whatever `exclude` says; `ignore` leaves some out, and so do archived changes (`documents.changes`). A live delta restating a spec or another delta, a fenced block in another language than the file it matches, and a source's comments are not compared; specs, live changes, `.claude/**` and a mirror's copies need no link. `templates` and a `mirrors` list (generated copies, which may only shrink) pass | Say a thing once; link, don't copy |
| `spec-folding` | A live spec change (`documents.changes`) whose every delta, a section at a time, is at least `containment` % (default 90) in the specs by 8-word shingles: folded but not archived. With `staleDays`, and git, a live change no commit has touched for that many days before HEAD's. **Report-only** | Specs are the current truth; a change ends archived |
| `decision-claims` | A path, `npm run` script, `make` target, `just` recipe, crate binary, package (an install command, `@scope/name`, a registry link) or config key (`keys`) that an accepted decision record's *Decision* section names and the tree or its manifests no longer have. Reads the records `documents.decisions` names; a rejected option, a name the decision removes, and a rename linked to its new name pass; so does a name said to be absent ("no `x/`"), on one line or wrapped | Documentation that stays true |
| `doc-claims` | The same names, and the commands a fenced shell block or a code span runs (`make x`, `just x`, `cargo run --bin x`, `node scripts/x.mjs`, `./x.sh`; a runner the repository has no file for is not judged) and the paths a Mermaid diagram's nodes name, in the documents people and agents act on: the agent instruction files (the list `hidden-unicode` and `agent-config` read: `AGENTS.md`, `CLAUDE.md`, `.claude/skills`, `.claude/agents`, `.claude/commands`, `.github/copilot-instructions.md`, … at any depth), the root `README.md`, and the specs `documents.specs` names (`files` replaces the list). Not read: decision records, spec changes, generated documents, changelogs. A name said to be absent ("no `x/`") or another's ("every product's `x/`") passes, on one line or wrapped | Documentation that stays true |
| `doc-drift` | A document `doc-claims` reads (`files` replaces the list) that names a file the run reads, when that file changed in `commits` (10) or more commits, or by `churn` % (50) of its lines, since the document's own last commit; keyed by document and file. Read from git's objects by the CLI, the named files' history only; nothing outside a repository, or for a document a shallow clone has no commit for. Not counted: a commit that only reformats, and one that changed the document too (it was read). Not judged: a lockfile, another document, an excluded or vendored file, `ignore`, a path given as an example ("e.g. `x/y`") or said to be absent or removed. **Report-only** until `ceiling` is set and the count passes it | Documentation that stays true |
| `doc-links` | A relative link or image in any Markdown file whose file the tree does not have (`missing-file`, `missing-image`), or whose `#anchor` its target has no heading or HTML `id` for (`missing-anchor`, GitHub's slugs). Not judged: URLs, mail, templates, submodules, a docs site's extensionless `/page` some folder has, archived spec changes. `ignore` leaves documents out; `images: false` turns images off | Documentation that stays true |
| `requirement-ids` | With `ids` set (a pattern, `\bREQ-\d+\b`): a test naming an id no spec in `documents.specs` has (`unknown-requirement`), and, report-only, a requirement — an id in a spec's heading or list item, outside a removed section — that no test names (`untested`). Off until `ids` is set | Specs and the tests that prove them |

## Repository consistency

Two places that must agree: a policy file and the tree, a version written in several files, each service and its error reporting, flags defined and read, names declared in pairs. Most are off until you say what to compare.

| Check | Finds | Practice |
|---|---|---|
| `dead-policy` | A path in `CODEOWNERS` (root, `.github/`, `docs/`), a `.gitattributes`, or an ignore list named in `files` that matches no file: an owner or rule left behind by a rename. Only a pattern with a `/` is judged; `*.png` or `dist` is policy for whatever comes. Negations, classes and submodules are not | Policy that still applies |
| `versions` | With `sources` set (a file, and optionally a pattern whose first group is the version; without one, a manifest's own `version`): a source that disagrees with what most sources say (`disagrees`), or that reads nothing (`unread`). Off until set | One version, wherever written |
| `error-reporting` | With `entries` set (each a `manifest`, the `sdk` it must list and the `init` file that starts it, from the root): the SDK missing from the manifest (`sdk-missing`; `package.json`'s dependency tables, or the name as a token in `pyproject.toml`, `requirements.txt` and the like), an init file that is gone or calls no `init(` (`init-missing`), a DSN written as a `https://<key>@<host>/<n>` literal rather than read from the environment (`dsn-literal`), `sendDefaultPii: true` or `send_default_pii=True` (`pii`), and `tracesSampleRate` or `traces_sample_rate` written above 0 (`traces`). Only the named files are read: a test that mocks the SDK with a fake DSN is not. Off until `entries` is written; `"entries": []` reports `not-configured`, so a project that has not adopted error reporting shows it | Errors are reported, without leaking keys or personal data |
| `flags` | With `defined` (JSON files whose top-level keys are the flags) and `read` (a pattern over code, comments blanked, whose first group is a flag read; a component's markup is searched too): a flag no code reads (`unread`) and a flag read that no file defines (`undefined`). Off until both are set | Configuration as an interface |
| `pairs` | With `rules` set (each a `name` and two sides, `a` and `b`, each `files` globs and a `names` pattern read from paths or text, optionally `within` one block, such as a YAML mapping's or a dict literal's keys): a name on side `a` that side `b` does not have (`unpaired`), keyed by rule and name; the paired count per rule is a floor that may not fall. Off until set | What comes in pairs stays paired |

## Languages

A check reads a file only if its language's pack offers what the check needs; a file in any other language is skipped, so no findings there means not looked at, not clean. `tidemark report` names, once per run, each check that skipped a language the repository has. The table is generated from each check's declared needs and each pack's capabilities (`tidemark languages`; regenerate it with `npm run docs:languages`). `javascript` covers TypeScript too; `shell` is Bash.

<!-- tidemark languages: start -->
| Check | Needs | javascript | python | julia | shell | rust | go |
|---|---|---|---|---|---|---|---|
| `parse` | — | yes | yes | yes | yes | yes | yes |
| `config-in-code` | `text` | yes | yes | yes | yes | yes | yes |
| `env` | `text.env_reads` | yes | yes | yes | yes | yes | yes |
| `escape-hatches` | `text` | yes | yes | yes | yes | yes | yes |
| `style-literals` | `styles` | yes | **no** | **no** | **no** | **no** | **no** |
| `size` | `functions` | yes | yes | yes | yes | yes | yes |
| `complexity` | `functions`, `health` | yes | yes | yes | yes | yes | yes |
| `error-handling` | `text.handler` | yes | yes | yes | yes | yes | yes |
| `layers` | `modules` | yes | yes | yes | yes | yes | yes |
| `calls` | `modules` | yes | yes | yes | yes | yes | yes |
| `cycles` | `modules.cycles` | yes | yes | yes | **no** | yes | yes |
| `deferred-imports` | `modules.local` | **no** | yes | **no** | **no** | **no** | **no** |
| `dependencies` | `modules.packages` | yes | yes | yes | **no** | yes | yes |
| `hidden-unicode` | — | yes | yes | yes | yes | yes | yes |
| `mcp-tools` | `mcp` | yes | yes | **no** | **no** | yes | yes |
| `http-api` | `routes` | yes | **no** | **no** | **no** | **no** | **no** |
| `test-count` | `testing` | yes | yes | yes | yes | yes | yes |
| `test-assertions` | `testing.asserts` | yes | yes | **no** | yes | yes | yes |
| `test-mocks` | `testing.mocks`, `modules` | yes | yes | **no** | **no** | yes | yes |
| `stubs` | `health` | yes | yes | yes | yes | yes | yes |
| `comment-narration` | — | yes | yes | yes | yes | yes | yes |
| `source-pins` | `gates.reads` | yes | yes | yes | **no** | yes | yes |
| `dark-tests` | `gates.skips` | yes | yes | yes | **no** | yes | yes |
| `test-tautology` | `testing` | yes | yes | yes | yes | yes | yes |
| `test-mirror` | `testing` | yes | yes | yes | yes | yes | yes |
| `test-sleeps` | `testing` | yes | yes | yes | yes | yes | yes |
| `property-runs` | `testing.runs` | yes | yes | **no** | **no** | yes | yes |
| `test-only-code` | `gates.imports` | yes | yes | **no** | **no** | **no** | yes |
| `tag-dispatch` | `dispatch` | yes | yes | yes | **no** | yes | yes |
| `single-implementation` | `seams` | yes | yes | yes | **no** | yes | yes |
| `literals` | `literals` | yes | yes | **no** | **no** | yes | yes |
| `duplication` | `functions` | yes | yes | yes | yes | yes | yes |
| `shapes` | `records` | yes | yes | yes | **no** | yes | yes |
| `requirement-ids` | — | yes | yes | yes | yes | yes | yes |
| `flags` | — | yes | yes | yes | yes | yes | yes |

The scripts of `.astro`, `.svelte` and `.vue` files are read as `javascript`; their markup, only by `hidden-unicode`, as text ([Component files](#component-files)). Stylesheets (`.css`, and the `<style>` blocks of those files and of `.html`) are no pack's, so they are in no column: only `style-literals` reads their styles.

No source file through a language: `agent-config`, `agent-instructions`, `decision-records`, `doc-homes`, `doc-overlap`, `spec-folding`, `decision-claims`, `doc-claims`, `doc-links`, `doc-drift`, `dead-policy`, `versions`, `error-reporting`, `pairs`.
<!-- tidemark languages: end -->

### Component files

Of an `.astro`, `.svelte` or `.vue` file the checks read the scripts, as `javascript`: Astro's frontmatter and `<script>` blocks, and every `<script>` of a Svelte or Vue component (`setup` and `module` included). The rest of the file is blank to them, at its place, so a finding, a waiver and SARIF name the file's own line.

- **Dialect:** TypeScript in Astro. In Svelte and Vue, what `lang` says (`ts`, `tsx`, `jsx`); JavaScript without it.
- **Not a script:** a `type` that is not JavaScript (`application/ld+json`, `importmap`), a `<script>` in a comment, in a string of the markup's code or in a Vue `<template>`, and what a tag with `src` holds. In Astro and Vue a relative `src` is bundled, so it counts as an import of that file (not with `is:inline`).
- **Imports:** a component is imported by its whole name (`./Card.astro`), so it and a `Card.ts` beside it are two files.
- **`size`** counts the lines of the scripts, not of the markup or the styles; a bundled `<script src>` is one line.
- **Several scripts** of one file are read as one text. In Astro the frontmatter runs on the server and a `<script>` in the browser; no check tells them apart.
- **`parse`** reports a script that does not parse, at its line. A template that writes a component (`<script<%= … %>>`) is one: list it under `exclude`.
- **Markup is not read as code:** a `TODO` in it, a variable read in `{…}`, an inline `style`. `flags` and `single-implementation` search it for names, so that one used only there is not reported, and `hidden-unicode` reads the whole file.

A waiver is a comment in the script, or in the `<style>` block for its styles; for a hidden character in the markup, an HTML comment (`<!-- … -->`).

## Suppression directives

`escape-hatches` counts each tool's directive as a kind of its own, in comments
only. A line's is low, a whole file's or a range's medium.

| Tool | Low | Medium |
|---|---|---|
| oxlint | `oxlint-disable`: `oxlint-disable-line`, `-next-line` | `oxlint-disable-file`: `oxlint-disable`, closed by an `oxlint-enable` or not |
| biome | `biome-ignore` | `biome-ignore-all`; `biome-ignore-start` |
| pylint | `pylint-disable`: `# pylint: disable=…` on a line or in a block, `disable-next` | `pylint-disable-file`: `disable` on a line of its own at module level, `disable=all`, `skip-file` |
| ty | `ty-ignore`: `# ty: ignore`, `# ty: ignore[…]` | `ty-ignore-file`: the same before any code |
| bandit | `nosec`: `# nosec` | |
| semgrep, in Python, JavaScript and TypeScript | `nosemgrep`: `nosemgrep`, `nosem` | |
| ruff | `ruff-ignore`: `# ruff: ignore[F401]`, `# ruff: disable[F401]` up to its `enable[F401]` or the end of its block | `ruff-noqa-file`: `# ruff: noqa`, `# ruff: noqa: F401`; `ruff-ignore-file`: `# ruff: file-ignore[F401]`, `# ruff: disable[F401]` at module level that nothing enables again |
| flake8 | | `flake8-noqa-file`: `# flake8: noqa` |
| mypy | | `mypy-ignore-errors`: `# mypy: ignore-errors` |
| pyright | | `pyright-file`: `# pyright: basic`, `# pyright: reportX=false` |

One that tightens passes (`# pyright: strict`, `# mypy: disallow-any-generics`,
`oxlint-enable`), as does prose that mentions a directive, and one its tool does
not obey: `# ruff: noqa` after code, a `biome-ignore` that does not say what it
ignores.

## Severity and the ratchet

Findings under tooling paths (`dev/`, `scripts/`, `infra/`, …) drop one
severity: they run on an operator's box, not in the product.

`escape-hatches`, `comment-narration` and `style-literals` count per file:
the count recorded is the mark, and a change that raises it fails, whatever
line the new one is on.

`source-pins` and `dark-tests` are measured: a new pin on an already-pinned
file, or a new test behind an unset variable, is growth and fails.

Two checks bend the ratchet. `test-count` keeps a **floor** per test file: the
count may rise freely (the floor follows it on `baseline`), and a fall fails
until `baseline --accept-new` records it in a reviewed diff. And a high
`hidden-unicode` finding is never recorded by `--accept-new`: remove the
character, or waive the line with a reason.
