# The GitHub Action

`Oneirico/tidemark` is a composite action: it downloads the `tidemark` binary
of the release it is pinned at, verifies it, and runs the gate on the
checked-out repository. A first workflow, and what to settle before turning it
on: [adopting §4](adopting.md#4-gate-in-ci). This page is the reference.

```yaml
- uses: actions/checkout@v5
- uses: Oneirico/tidemark@vX.Y.Z       # pin a release tag (or its commit); let Dependabot move it
  with:
    sarif: true                         # findings inline on the PR (needs code scanning)
    osv: true                           # + vulnerable dependencies, ratcheted
    osv-version: "X.Y.Z"                # pinned, and verified against
    osv-sha256: "…"                     # the release's published checksum
```

## What it trusts

It needs no Node and no Rust on the runner. It downloads the binary for the
runner's OS and architecture through the API with its `token` input (the
job's own by default), and refuses it unless its SHA-256 is the one committed
in `action.yml` at that tag — not the one published beside it on the
release — so a replaced release asset does not run. Nothing from the scanned
repository is run: Tidemark reads files, and each wrapped tool reads
lockfiles or the tree.

**Runners.** Linux on x86_64 or arm64 (the x86_64 binary from v0.7.0), with
glibc 2.39 or newer (Ubuntu 24.04 and later). Apple-silicon macOS from
v0.8.0, the first release that carries its binary. Windows on x86_64 from
the first release after v0.8.0 (#45): the install and the gate run in Git
Bash, and `osv`, `gitleaks` and `jscpd` are Linux-only. Elsewhere — an
older Ubuntu, an Intel Mac, a ref with no release yet — set `source: true`
and the Action builds the binary from its own checkout, `--locked`, in a few
minutes, fetching rustup by checksum and the locked crates.

## Inputs

| Input | Default | Does |
|---|---|---|
| `root` | the workspace | Directory to scan |
| `command` | `check` | `check` (the gate) or `report` (never fails) |
| `sarif` | `false` | Also write `tidemark.sarif` and upload it to code scanning |
| `summary` | `true` | Append the findings as Markdown to the job's step summary (below) |
| `import` | | Newline-separated SARIF files other steps produced, ratcheted with Tidemark's own findings |
| `osv`, `osv-version`, `osv-sha256` | `false` | Run osv-scanner over the lockfiles at the version you pin, verified against your checksum |
| `semgrep`, `semgrep-config` | `false` | Run Tidemark's Semgrep pack (`rules/semgrep`), and any extra configs, with the semgrep already on the runner |
| `gitleaks`, `gitleaks-version`, `gitleaks-sha256` | `false` | Run gitleaks over the working tree; its findings are never accepted wholesale |
| `jscpd`, `jscpd-version`, `jscpd-sha256`, `jscpd-args` | `false` | Run jscpd (v5) over the tree and ratchet the duplicated blocks |
| `registries`, `registries-min-age-days`, `registries-ignore` | `false`, `30`, | Ask the registries about each new direct dependency: does it exist, how old is its first release (below). Needs Node on the runner |
| `install` | `false` | Install `tidemark` on the `PATH` and run nothing (below) |
| `token` | `github.token` | Downloads the binary through the API; needs Contents read on Tidemark. Empty: the public download URL, no token |
| `source` | `false` | Build from the action's own checkout instead of downloading its release |

Output: `path`, the verified binary.

osv-scanner, gitleaks and jscpd run on Linux runners. Each is downloaded at
the version you pin and refused unless its SHA-256 matches: there is no
default version. Any other tool's SARIF goes in through `import`. All of
them: [wrapped tools](wrapped-tools.md).

## New dependencies and their registries

`registries: true` (#86) adds a step before the gate. The binary lists the
direct dependencies above the mark — the ones the baseline does not hold,
from `package.json`, `pyproject.toml` and `requirements*.txt`, `Cargo.toml`
and `go.mod` — as the JSON report's `newDependencies`, each with its
manifest and ecosystem. The step asks each one's registry two things, and
nothing about any other dependency:

| Ecosystem | Asked | Read |
|---|---|---|
| npm | `GET https://registry.npmjs.org/<name>` | it exists with a version; `time.created` |
| PyPI | `GET https://pypi.org/pypi/<name>/json` | it has a release; its earliest file's upload time |
| crates.io | `GET https://crates.io/api/v1/crates/<name>` | it exists; `created_at` |
| Go | `GET https://proxy.golang.org/<module>/@v/list`, then the lowest version's `.info` | the proxy has it; that version's time |

Julia's packages are not asked about: its registry is a git repository, not
a service. What leaves the runner is the package's name in the URL, with a
`user-agent` naming Tidemark: no token, no cookie, no version, no file of
the repository. Its answers become findings of `sarif:tidemark-registries`,
ratcheted and waived like any imported tool's, keyed by ecosystem and name:

| Rule | Severity | When |
|---|---|---|
| `missing` | high | the registry has no such package, or none it ever released (unpublished): a made-up name, which is what slopsquatting registers |
| `young` | medium | its first release is fewer than `registries-min-age-days` days old (30) |

Never asked, so never a finding: a name `registries-ignore` matches
(newline-separated globs), a scope an `.npmrc` sends to another registry (or
every npm name, where `.npmrc` sets `registry=` elsewhere), every name of a
Python manifest that sets an index (`--index-url`, `--extra-index-url`,
Poetry's `source`, uv's `index`), a crate that names its `registry`, and a
Go module that `GOPRIVATE` or `GONOPROXY` covers or `go.mod` replaces. A
registry that does not answer (a timeout, a 5xx, a 429) is a warning in the
log and no finding: the gate does not go red because a registry is down,
and asks again on the next run, as long as the dependency is still new.

Once a dependency is accepted into the baseline it is no longer new and
not asked about again. The offline half — two dependencies one slip apart,
`reqeusts` beside `requests` — is the binary's own `near-miss` rule:
[checks](checks.md).

The step runs `node src/registries/main.mjs` from the action's own
checkout, Node built-ins only. It is the one opt-in that needs Node
([ADR-0007](arch/adr-0007-registries.md)); GitHub's hosted runners have it, and a
runner without it is refused with a message.

## The step summary

Every run appends a short Markdown report to the job's step summary, shown on
the run's page whatever the repository's plan — no code scanning needed: the
new findings as a table (check, file, what to do), the counts, and the
baseline entries that fell; a clean run is one line. It is
`tidemark <command> --format markdown` run beside the gate: it never changes
the gate's result, and if it cannot be written the step warns and goes on.
Text a finding quotes from your source is escaped, so a `|`, a backtick or a
tag in it cannot break the table. `summary: false` turns it off.

## Only install it

To run Tidemark yourself in a later step — say, a tool that reads its JSON —
install it and run nothing. The binary is verified the same way:

```yaml
- uses: Oneirico/tidemark@vX.Y.Z
  with:
    install: true                       # tidemark on the PATH; no gate, no upload
- run: tidemark report --format json --output tidemark.json
```

The commands and options it then takes: [the command line](cli.md).
