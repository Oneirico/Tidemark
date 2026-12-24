# Architecture

Tidemark is one binary with no runtime to install. It reads a repository's
files, runs 48 checks over them, and fails on what is above the mark the
repository recorded for itself. Why it is built this way is in the
[decision records](arch/); this page is what it is. A test holds every count
here to the code.

## One run

```mermaid
flowchart LR
  config["config.json"] -->|"which checks, what limits"| run["engine: one run"]
  files["the repository's files"] -->|"read once"| run
  sarif["other tools' SARIF"] -->|"--import"| run
  packs["language packs"] -->|"syntax trees"| checks["48 checks"]
  run -->|"files"| checks
  checks -->|"findings"| waivers["waivers with a reason"]
  waivers -->|"what is left"| compare{"above the mark?"}
  mark["baseline.json"] -->|"the mark"| compare
  compare -->|"no"| pass["exit 0"]
  compare -->|"yes"| stop["exit 1"]
```

1. **Read.** The config is checked first: an unknown key is an error, never a
   silent default. Then each file is read once and parsed by its language's pack.
   A file that does not parse is a finding, not a pass.
2. **Check.** A check is a pure function of the files it is given. It asks a
   language pack for what it needs and skips a language that does not offer it.
3. **Compare.** A finding's key says what was found, never on which line, so
   moving code changes nothing. `.tidemark/baseline.json` holds the keys and
   measures the repository has accepted: the mark. With `--base <commit>`, the
   mark is that commit's own findings.
4. **Answer.** Exit 0 is clean, 1 is above the mark, 2 is a usage or config
   error. The report is text, JSON, SARIF or Markdown.

The mark only falls: `tidemark baseline` lowers it, and raising it takes
`--accept-new`, which a reviewer sees in the diff.

## The layers

Each layer may use the ones below it, and never one above. Tidemark's own
`layers` check holds this on every pull request ([`config.json`](../.tidemark/config.json)).
An arrow goes to the nearest layer used: the command line may also call the engine
directly. `git/` and `mutate/` sit beside the stack, reached only from the command
line. `git/` ends there, because it uses nothing of Tidemark's; `mutate/` uses the
engine and what is below it, to find the tests and the code they pin.

```mermaid
flowchart TB
  cli["cli: commands, options, exit codes"] --> report["report: text, JSON, SARIF, Markdown"]
  report --> engine["engine: config, baseline, waivers, the run, health score"]
  engine --> checks["checks: one module each"]
  checks --> lang["lang: one pack per language"]
  cli --> git["git: reads history, uses no other layer"]
  cli --> mutate["mutate: plants bugs under tests"]
  mutate --> engine
```

| Layer | In `rust/src/` | Knows |
|---|---|---|
| Command line | `cli/` | Arguments, commands, agent hooks, exit codes |
| Reports | `report/` | How a result is shown |
| Engine | `engine/` | Files, config, the baseline, waivers, imported SARIF, the [health score](health.md) |
| Checks | `checks/` | One practice each, and nothing of how it is run or shown |
| Languages | `lang/` | One [tree-sitter](https://tree-sitter.github.io/) grammar per language, and what can be asked of it |
| History | `git/` | Commits, for `--base`, `--changed`, hotspots and change coupling; it reads objects and never runs the repository's hooks or filters |
| Mutation | `mutate/` | The repository's own test command, run in a throwaway copy ([mutate](mutate.md)) |

Only `git/` and `mutate/` start a process, and nothing in the binary reaches
the network. Around it, outside the crate:

- **[The Action](action.md)** downloads the binary its tag names and refuses
  it unless its SHA-256 is the one committed at that tag.
- **[The fleet sweep](sweep.md)** runs the binary over every repository a
  GitHub App can see. It is the only part that holds a credential.

## The checks

48 checks, in five groups. [The checks](checks.md) says what each finds.

| Group | Checks |
|---|---|
| Code: configuration and boundaries | 7 |
| Code: health | 18 |
| Tests | 9 |
| Documents | 9 |
| Repository consistency | 5 |

## The languages

Of the 48, 34 read source through a language pack. The other 14 read documents,
policy files and agent settings, whatever the code is written in.

| Language | Of the 34 |
|---|---|
| JavaScript and TypeScript (`javascript`) | 33 |
| Python (`python`) | 33 |
| Go (`go`) | 32 |
| Rust (`rust`) | 30 |
| Julia (`julia`) | 26 |
| Shell (`shell`) | 20 |

Some gaps are the language's own: Go has no style objects for `style-literals`
to count. Others are work not done yet. The scripts of `.astro`, `.svelte` and
`.vue` files are the JavaScript pack's
([component files](checks.md#component-files)). Two kinds of file have a reader of their
own and no pack: Markdown, for the document checks, and stylesheets, which
`style-literals` reads beside style objects; the same reader takes the CSS in
template strings that the JavaScript pack finds.
[Which check reads which language](checks.md#languages) is the full table, and
`tidemark report` names the checks that skipped a language it met.
