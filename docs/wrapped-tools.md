# Wrapped tools

Wrap, don't rewrite (ADR-0001 §2.4). Where a maintained tool already does a
job, Tidemark reads its SARIF and puts the ratchet on top: the tool's findings
today are the mark, and only new ones fail. Each tool is its own check,
`sarif:<driver name>`, with its own baseline entries — a run that does not
import a tool leaves that tool's entries alone.

```bash
tidemark check --import semgrep.sarif --import bandit.sarif
```

| SARIF says | Tidemark uses |
|---|---|
| `runs[].tool.driver.name` | the check: `sarif:semgrep-oss`, `sarif:gitleaks` |
| `ruleId` | the rule |
| `partialFingerprints` | the key — else the flagged source line's text, never its number |
| `security-severity` (≥ 7 high, ≥ 4 medium), else `level` | the severity |

Per tool, in `.tidemark/config.json`:

```json
"sarif": {
  "osv-scanner": { "severity": { "GHSA-xxxx-yyyy-zzzz": "low" }, "exclude": ["vendor/**"] },
  "semgrep-oss": { "noAccept": true }
}
```

Waive one result like any finding: `tidemark: allow sarif:<driver> <reason>`
on its line, or alone on the line above.

## In the Action: osv-scanner and gitleaks

The Action can run two tools itself. It downloads **the release you pin** and
refuses to run it unless **the SHA-256 you give** matches — there is no default
version, so nothing unverified ever runs in your CI.

```yaml
- uses: Oneirico/tidemark@v0.4.0
  with:
    osv: true
    osv-version: "X.Y.Z"
    osv-sha256: "…"            # of osv-scanner_linux_<amd64|arm64> — match your runner
    gitleaks: true
    gitleaks-version: "X.Y.Z"
    gitleaks-sha256: "…"       # of gitleaks_X.Y.Z_linux_<x64|arm64>.tar.gz
```

Finding the checksums — from each project's own release, once, when you pin:

```bash
V=X.Y.Z   # osv-scanner
curl -sL "https://github.com/google/osv-scanner/releases/download/v$V/osv-scanner_SHA256SUMS" | grep 'linux_arm64$'
V=X.Y.Z   # gitleaks
curl -sL "https://github.com/gitleaks/gitleaks/releases/download/v$V/gitleaks_${V}_checksums.txt" | grep 'linux_arm64'
```

Read the published list; don't compute the hash of a download you just made —
that verifies nothing. Use `amd64`/`x64` for hosted `ubuntu-latest` runners.

### osv-scanner — vulnerable dependencies (#24)

Reads lockfiles (npm, pnpm, pip/uv, Julia, …) — **never installs anything**.
Severity comes from the advisory's CVSS score.

A vulnerability gets worse *without anyone changing code*: a new advisory
against a dependency you already have appears as a new finding and the gate
goes red. That is the point — someone decides: bump the dependency (and
`tidemark baseline` lowers the mark), or accept it for now with
`baseline --accept-new` in a reviewed PR.

### gitleaks — secrets (#25)

Scans the working tree (not history — scan history in a separate, scheduled
job). Run with `--redact`, so neither the log nor the SARIF carries the secret.

A secret scanner's findings are **never recorded by `--accept-new`**: a
baselined secret is still a leaked secret. Remove it (and rotate it), or — for
a value that is not a secret, such as a documented example key or a public
site key — waive the line with a reason.

## Any other tool

Run it in an earlier step with SARIF output and pass the file:

```yaml
- run: semgrep scan --config auto --sarif --output semgrep.sarif || true
- uses: Oneirico/tidemark@v0.4.0
  with:
    import: semgrep.sarif
```
