# Adopting Tidemark

From "never heard of it" to a CI job that fails a pull request which makes
the code worse — without a week of noise. Budget an afternoon for a
repository the size of a few thousand files.

The order matters: tune first, baseline second. A baseline recorded before the
config is right preserves noise forever.

## 1. Look before you record

```bash
npx github:Oneirico/tidemark#v0.2.0 report > tidemark-report.txt
```

`report` never fails and writes nothing. Read it by check, highest severity
first, and ask of each block: *is this something we would act on?*

- **Mostly noise from one path** (generated code, vendored code, a fixtures
  tree) → `exclude` it.
- **Dev scripts reported as runtime** → add their paths to `tooling` (findings
  there drop one severity; `dev/`, `scripts/`, `infra/`, `bin/`, `tools/` are
  already tooling).
- **A check you will not act on in the next quarter** → switch it off
  (`"error-handling": false`) rather than baseline hundreds of findings nobody
  will lower. Turn it on when you will.
- **A finding that is simply wrong** → that is a Tidemark bug. Open an issue
  with the line; don't plan to waive it.

## 2. Tell it what only you know

Three checks need the repository's own knowledge, and are most valuable for it:

| Setting | What it does | Example |
|---|---|---|
| `ownDomains` | A literal URL under one of these in code is a deploy's address baked in — **high** instead of low | `["example.com"]` |
| `checks.env.boundary` | Env reads outside these files are findings — configuration enters in one place | `["src/config.ts", "**/settings.py"]` |
| `checks.layers.rules` | Imports that cross a boundary you declare | routes may not import the ORM |

Start with one layer rule — the one whose violation you most often catch in
review. A rule nobody believes in becomes a waiver habit.

## 3. Record the mark

```bash
npx github:Oneirico/tidemark#v0.2.0 init --own-domain example.com
```

`init` writes `.tidemark/config.json` (every check listed, `$schema` for your
editor) and `.tidemark/baseline.json`, and suggests domains that look like
yours. If you tuned a config in step 1–2, write it first and run `baseline`
instead — `init` refuses to overwrite a config without `--force`.

**Commit `.tidemark/` in a pull request of its own.** The baseline is a list
of the repository's debt; reviewing it once, as a list, is the point. Nothing
else should hide in that diff.

## 4. Gate in CI

```yaml
# .github/workflows/tidemark.yml
name: tidemark
on: [pull_request]
permissions:
  contents: read
jobs:
  gate:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4
      - uses: actions/setup-node@v4
        with: { node-version: 22 }
      - uses: Oneirico/tidemark@v0.2.0
```

- **While Tidemark is private**, another repository can use the Action only
  if Tidemark allows it: *Settings → Actions → General → Access →
  "Accessible from repositories in the Oneirico organization"*. The `npx
  github:` form needs the job's token to read Tidemark, too.
- **Pin a tag**, and let Dependabot move it (`package-ecosystem:
  github-actions`). Read the changelog's *Adopters must* before merging its PR.
- **SARIF** (`with: { sarif: true }`) puts findings inline on the pull request,
  but needs GitHub code scanning — on a private repository that means GitHub
  Advanced Security. Without it, the text output in the job log is the report.
- Add it to the local gate too (`npm run tidemark` or your `precommit:check`),
  so the failure is found before the push.

## 5. Living with it

| Situation | Do |
|---|---|
| A PR fails with a new finding | Fix it. The message names the practice it breaks. |
| The finding is right but this line is the exception | `// tidemark: allow <check> <reason>` on the line or alone on the line above. The reason is required and will be read. |
| The finding is wrong | A Tidemark bug: open an issue. Waive with a reason that says "false positive, Oneirico/tidemark#N". |
| You cleaned something up | `tidemark baseline` lowers the mark — commit it with the cleanup. `check` reminds you when entries fell. |
| A deliberate, reviewed decision to take on new debt | `tidemark baseline --accept-new`. It shows in the baseline's diff; the reviewer decides. Never to get past red. |
| A rule's waiver rate passes 10 % | The text report warns. That rule is probably wrong for you — tell us, and switch it off until it is fixed. |

## 6. Reading the numbers

`report --format json` carries, per rule, `findings`, `waived` and
`waiverRate`. Two numbers tell you whether adoption is working:

- **the baseline's size over time** — it should only fall;
- **the waiver rate per rule** — above ~10 % means the rule, not the code, is
  wrong (ADR-0001 §5).
