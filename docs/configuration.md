# Configuration

`.tidemark/config.json` — everything that names *your* repository lives here,
never in Tidemark. `tidemark init` writes a starter one naming every check;
`tidemark schema` prints its JSON Schema (also `schema/config.schema.json`),
and `"$schema"` gives your editor completion.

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
path, never a silent default. What each check reads and finds:
[the checks](checks.md).

Which settings to start with — the ones only you know — is in
[adopting §2](adopting.md#2-tell-it-what-only-you-know).

## Documents

`documents` says which Markdown files are decision records, specs and spec
changes, the words your records use for a status, and where Markdown may live
(`homes`, read by `doc-homes`; `generated` lists Markdown a generator writes),
for the document checks ([ADR-0003](arch/adr-0003-rust.md) §7). Every
Markdown file is read whatever `exclude` says:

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

## Waivers

```python
except Exception:  # tidemark: allow error-handling the cache is optional; absence is normal
```

`tidemark: allow <check> <reason>` on the line, or alone on the line above.
The reason is required — a bare waiver is itself a finding. A linter's own
suppression does not waive Tidemark; that comment is one of the things it
counts. The JSON report carries each rule's waiver rate; past ~10 % the text
report warns that the rule, not the code, is probably wrong
([ADR-0001](arch/adr-0001-tidemark.md) §5).

## The baseline

`.tidemark/baseline.json` is the mark: the findings the repository had when it
was recorded, keyed by what was found, never by line. `tidemark baseline`
lowers it to what is left; `--accept-new` raises it in a diff a reviewer
reads. Commit it with the change that moved it. When to do which:
[adopting §5](adopting.md#5-living-with-it).
