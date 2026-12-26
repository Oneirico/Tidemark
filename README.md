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
hatches counted, layers kept apart, errors that fail loudly, tests that cannot
fail, documents that no longer tell the truth. It reads TypeScript/JavaScript
(the scripts of `.astro`, `.svelte` and `.vue` files too), Python, Julia, Bash,
Rust and Go, and is one binary with no runtime to install.

Why it exists: [ADR-0001](docs/arch/adr-0001-tidemark.md). What changed:
[CHANGELOG.md](CHANGELOG.md). What comes next: the
[issues](https://github.com/Oneirico/Tidemark/issues), viewed on the project board.

## How it works

1. `tidemark init` writes `.tidemark/config.json` and records every finding
   the repository has today in `.tidemark/baseline.json`. You commit both.
2. `tidemark check` runs on every pull request and fails only on what is
   **new**: a finding the baseline does not have, or a measured one (a file's
   length, a count of suppressions) that grew. Old debt does not block you.
3. When debt is paid, `tidemark baseline` lowers the mark. It never rises
   without `--accept-new`, which shows in a diff a reviewer reads.

A finding's key names *what* was found, never the line, so moving code does
not make old debt look new.

## Install

Each release carries `tidemark-x86_64-unknown-linux-gnu` and
`tidemark-aarch64-unknown-linux-gnu` (glibc 2.39 or newer: Ubuntu 24.04 and
later). Download one and check it against the SHA-256 that `action.yml`
records *at that tag*, not the one beside it on the release:

```bash
V=X.Y.Z T=x86_64-unknown-linux-gnu      # or aarch64-unknown-linux-gnu
curl -fsSLO "https://github.com/Oneirico/Tidemark/releases/download/v$V/tidemark-$T"
curl -fsSL "https://raw.githubusercontent.com/Oneirico/Tidemark/v$V/action.yml" | grep -Eo "[0-9a-f]{64}  tidemark-$T\$" | shasum -a 256 -c
chmod +x "tidemark-$T" && mkdir -p ~/.local/bin && mv "tidemark-$T" ~/.local/bin/tidemark
```

Apple-silicon macOS binaries ship from v0.8.0. On an Intel Mac, or anywhere
without a release binary, build it from a checkout of
the tag: `cargo build --locked --release` in `rust/` (the toolchain is pinned
in `rust/rust-toolchain.toml`; a C compiler is needed for the grammars).
More, including what a run reads: [adopting §0](docs/adopting.md#0-install-it).

## First run

```bash
tidemark report            # everything, never fails — look before you record
tidemark init              # adopt: starter config + today's debt in .tidemark/
tidemark check             # the gate: exit 1 on anything above the mark
tidemark explain size      # what a check finds, its settings, how to waive
tidemark --help            # every command and option
```

In a monorepo, a package can keep its own limits and layers in its own
`.tidemark/config.json`, listed from the root's `packages`:
[configuration § Monorepos](docs/configuration.md#monorepos).

Adopting it in a repository, step by step — what to configure first, how to
commit the first baseline, living with it: [docs/adopting.md](docs/adopting.md).

## In CI

```yaml
- uses: actions/checkout@v5
- uses: Oneirico/tidemark@vX.Y.Z       # pin a release tag; let Dependabot move it
```

The Action verifies the binary against the checksum committed at its tag and
needs no Node and no Rust. It can upload SARIF to code scanning and wrap
osv-scanner, gitleaks, jscpd and Semgrep: [docs/action.md](docs/action.md).

## In the agent

The same gate while a coding agent edits: after each edit, and before it
says it is done. `init --agent-hooks` writes the hooks where each agent
reads them, keeping every other hook and setting:

| Agent | Command | Writes |
|---|---|---|
| Claude Code | `tidemark init --agent-hooks` | `.claude/settings.json` |
| Gemini CLI | `tidemark init --agent-hooks --agent gemini` | `.gemini/settings.json` |
| Codex | `tidemark init --agent-hooks --agent codex` | `.codex/hooks.json` |
| GitHub Copilot (cloud agent, CLI, VS Code) | `tidemark init --agent-hooks --agent copilot` | `tidemark.json` in Copilot's repository hooks folder |

Any other agent that speaks MCP can start `tidemark mcp`, a local stdio
server with the tools `check` and `explain`:

```json
{ "mcpServers": { "tidemark": { "command": "tidemark", "args": ["mcp"] } } }
```

What each hook does and how each agent hears it: [docs/adopting.md §7](docs/adopting.md#7-the-code-health-loop-an-agent-a-story-a-feature).

## What it checks

49 checks, in five groups. Each finding names the practice it breaks.

| Group | Checks for |
|---|---|
| [Configuration and boundaries](docs/checks.md#code-configuration-and-boundaries) | Endpoints and credentials in code, undeclared env vars, imports across your layers, import cycles, calls outside their allowed files |
| [Code health](docs/checks.md#code-health) | File and function size, complexity, swallowed errors, suppressions, stubs, narrating comments, scattered tag switches, one-implementation abstractions, a rule's literal written in many files, two types for one role, hidden Unicode, agent settings that run or allow too much |
| [Tests](docs/checks.md#tests) | Deleted tests, tests that assert nothing or cannot fail, tests that read source text, run nowhere, mock their subject or sleep |
| [Documents](docs/checks.md#documents) | Markdown outside its homes, stale decision records, restated documents, paths and commands documents name that are gone, broken links, requirements no test names |
| [Repository consistency](docs/checks.md#repository-consistency) | Dead `CODEOWNERS` paths, versions that disagree, services that report no errors or leak a DSN, flags defined but unread, names that must come in pairs |

`tidemark explain <check>` says what one finds, its settings and how to waive
a finding. Every check, and the ratchet's exceptions:
[docs/checks.md](docs/checks.md).

## Documentation

| Page | For |
|---|---|
| [Adopting Tidemark](docs/adopting.md) | Putting it in a repository, from first report to CI and agent hooks |
| [Architecture](docs/architecture.md) | How a run works, the layers, and how many checks read each language |
| [The checks](docs/checks.md) | What each check finds, and the practice it serves |
| [The command line](docs/cli.md) | Commands, options, `--base` and `--changed`, exit codes |
| [Configuration](docs/configuration.md) | `.tidemark/config.json`, documents, waivers, the baseline |
| [The GitHub Action](docs/action.md) | Inputs, verification, runners, install-only |
| [Wrapped tools](docs/wrapped-tools.md) | osv-scanner, gitleaks, jscpd, Semgrep, and any tool's SARIF |
| [Health score](docs/health.md) | The per-function score, 1–10, and its deductions |
| [The change map](docs/impact.md) | `tidemark impact`: the tests a change affects, and changed code no test reaches |
| [The overview](docs/overview.md) | `tidemark overview`: rounds of a repository side by side, as `tidemark/overview@1` or one self-contained page |
| [Mutation](docs/mutate.md) | `tidemark mutate`: bugs planted under pinned tests |
| [The fleet sweep](docs/sweep.md) | One report per repository a GitHub App can see |
| [Releasing](docs/releasing.md) | What a version promises, and how one is cut |
| [Decisions](docs/arch/) | The architecture decision records |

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
