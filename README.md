# Tidemark

Ratcheting quality gates for a codebase. Tidemark records the debt a
repository has today — the **tidemark** — and fails any change that rises
above it. The mark may only fall.

It checks what most linters do not: configuration written into code, escape
hatches counted, layers kept apart, errors that fail loudly. It reads
TypeScript/JavaScript, Python, Julia and shell, needs Node 20+, and has no
dependencies.

Why it exists, and what it will and won't become: [ADR-0001](docs/arch/adr-0001-tidemark.md).

## Use it

```bash
npx github:Oneirico/tidemark#v0.1.0 report            # everything, never fails
npx github:Oneirico/tidemark#v0.1.0 baseline          # adopt: record today's debt in .tidemark/baseline.json
npx github:Oneirico/tidemark#v0.1.0 check             # the gate: exit 1 on anything above the mark
```

| Command | Does |
|---|---|
| `check` (default) | Fails (exit 1) on a finding that is new since the baseline, or a measured one (a file's length) that grew |
| `report` | Same run, never fails; new findings tagged |
| `baseline` | Lowers the mark to what is left. Shrink-only; `--accept-new` raises it, visibly, in the baseline's diff |
| `checks` | Lists the checks and the practice each serves |

Options: `--root <dir>` · `--format text|json|sarif` · `--output <file>` · `--only <id,id>`.
Exit codes: `0` clean · `1` above the mark · `2` usage or config error.

### In CI

```yaml
- uses: Oneirico/tidemark@v0.1.0       # pin a tag; let Dependabot move it
  with:
    sarif: true                         # findings inline on the PR (needs code scanning)
```

## The checks

| Check | Finds | Practice |
|---|---|---|
| `config-in-code` | Endpoints (`localhost`, private IPs, in-cluster services, your own domains) and credentials written into code; env reads that silently fall back to a deploy-specific value; branching on an environment's name | [12-factor III](https://12factor.net/config), [separate config from code](https://github.com/pragmint/open-practices/blob/main/practices/separate-config-from-code.md) |
| `env` | Variables read but missing from the nearest `.env.example`; reads outside the declared config boundary | 12-factor III |
| `escape-hatches` | `# noqa`, `type: ignore`, `@ts-ignore`, `eslint-disable`, `any`, skipped and `.only` tests — counted, so the count can only fall | Automate coding standards |
| `size` | Files over 400 code lines (any language); Python functions over 80 — growth of an over-limit file fails | Refactor; reduce coupling |
| `error-handling` | `except Exception`, handlers that swallow (`pass`, empty `catch {}`) — a documented one counts lower | Fail loudly, fail closed |
| `layers` | Imports that cross a boundary *you* declare | Functional core / imperative shell; loose coupling |

Findings under tooling paths (`dev/`, `scripts/`, `infra/`, …) drop one
severity: they run on an operator's box, not in the product.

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
check off.

### Waivers

```python
except Exception:  # tidemark: allow error-handling the cache is optional; absence is normal
```

`tidemark: allow <check> <reason>` on the line or the one above. The reason is
required — a bare waiver is itself a finding. A linter's own suppression does
not waive Tidemark; that comment is one of the things it counts.

## Develop

```bash
npm test                 # node --test
npm run check            # Tidemark gates itself
```

Rules for changes here: [AGENTS.md](AGENTS.md).
