// Any tool's findings, ratcheted (#23). Almost every analyser speaks SARIF
// 2.1.0 — Semgrep, CodeQL, gitleaks, osv-scanner, Trivy, Bandit, ruff. Read
// its results as Tidemark findings and the same baseline puts a mark on them:
// a repository can adopt a tool the day it reports 400 things.
//
//   check  `sarif:<driver name>` (lower-cased), so each tool has its own
//          baseline entries and a run that does not import it leaves them alone;
//   rule   the result's ruleId;
//   key    the result's partialFingerprints when it has them, else the rule and
//          the text of the flagged source line, never its line number;
//   severity from `level` (error → high, warning → medium, note → low), or the
//          rule's `security-severity` when the tool gives one (CVSS-like).
import { readFileSync, existsSync } from "node:fs";
import { isAbsolute, relative, resolve, sep } from "node:path";
import { fileURLToPath } from "node:url";
import { matchesAny } from "./glob.mjs";

export class SarifError extends Error {}

const LEVEL = { error: "high", warning: "medium", note: "low", none: "low" };
// Tools whose findings must not be recorded wholesale by `--accept-new`: a
// baselined secret is still a leaked secret. Cleared by removal or a waiver.
const NO_ACCEPT = /gitleaks|trufflehog|detect-secrets/i;

// Semgrep prefixes a local rule's id with the path of its config directory
// (`home.ci.work.rules.semgrep.tidemark.x`), so the same rule has a different
// id on every machine — and a different baseline key. Tidemark's own pack is
// cut back to its `tidemark.` id wherever it was run from.
function stableRuleId(ruleId) {
  const at = ruleId.lastIndexOf("tidemark.");
  return at > 0 && ruleId[at - 1] === "." ? ruleId.slice(at) : ruleId;
}

function fromSecuritySeverity(value) {
  const n = Number(value);
  if (!Number.isFinite(n)) return null;
  return n >= 7 ? "high" : n >= 4 ? "medium" : "low";
}

function toRel(root, uri, base) {
  if (!uri) return null;
  let path = uri.startsWith("file:") ? fileURLToPath(uri) : decodeURIComponent(uri);
  if (!isAbsolute(path) && base) path = resolve(base, path);
  if (isAbsolute(path)) path = relative(root, path);
  return path.split(sep).join("/").replace(/^\.\//, "");
}

function sourceLine(root, rel, line, cache) {
  if (!rel || !line) return "";
  if (!cache.has(rel)) {
    const abs = resolve(root, rel);
    cache.set(rel, existsSync(abs) ? readFileSync(abs, "utf8").split("\n") : []);
  }
  return (cache.get(rel)[line - 1] ?? "").trim().replace(/\s+/g, " ").slice(0, 160);
}

function ruleIndex(run) {
  const rules = new Map();
  const add = (r) => { rules.set(r.id, r); rules.set(stableRuleId(r.id), r); };
  for (const r of run.tool?.driver?.rules ?? []) add(r);
  for (const ext of run.tool?.extensions ?? []) for (const r of ext.rules ?? []) add(r);
  return rules;
}

const driverOf = (run) => String(run.tool?.driver?.name ?? "unknown").toLowerCase().replace(/\s+/g, "-");

/** Where a result points: its file relative to root (through the run's uriBaseIds) and line. */
function locationOf(root, r, bases) {
  const loc = r.locations?.[0]?.physicalLocation ?? {};
  const baseUri = bases[loc.artifactLocation?.uriBaseId]?.uri;
  const base = baseUri ? (baseUri.startsWith("file:") ? fileURLToPath(baseUri) : baseUri) : root;
  return { file: toRel(root, loc.artifactLocation?.uri, base) ?? "(no file)", line: loc.region?.startLine ?? 0 };
}

function severityOf(r, rule, ruleId, settings) {
  return settings.severity?.[ruleId]
    ?? fromSecuritySeverity(rule?.properties?.["security-severity"] ?? r.properties?.["security-severity"])
    ?? LEVEL[r.level ?? rule?.defaultConfiguration?.level ?? "warning"] ?? "medium";
}

/** The fingerprint when there is one, else the flagged line's text, else the message. */
function keyOf(root, r, { file, line }, lines) {
  const fingerprints = Object.entries(r.partialFingerprints ?? {}).sort(([a], [b]) => a.localeCompare(b));
  if (fingerprints.length) return fingerprints[0][1];
  return sourceLine(root, file, line, lines) || (r.message?.text ?? "").slice(0, 160);
}

/** Findings from one SARIF document, relative to `root`. `settings` is config.sarif[driver]. */
export function sarifFindings(root, doc, settingsFor = () => ({})) {
  if (doc?.version !== "2.1.0" || !Array.isArray(doc.runs)) throw new SarifError("not a SARIF 2.1.0 log");
  const out = [];
  const lines = new Map();
  for (const run of doc.runs) {
    const driver = driverOf(run);
    const settings = settingsFor(driver);
    const rules = ruleIndex(run);
    const bases = run.originalUriBaseIds ?? {};
    for (const r of run.results ?? []) {
      const rawId = r.ruleId ?? r.rule?.id ?? "result";
      const ruleId = stableRuleId(rawId);
      const at = locationOf(root, r, bases);
      const rule = rules.get(rawId) ?? rules.get(ruleId);
      out.push({
        check: `sarif:${driver}`, rule: ruleId, severity: severityOf(r, rule, ruleId, settings), ...at,
        key: keyOf(root, r, at, lines), scope: "runtime",
        noAccept: settings.noAccept ?? NO_ACCEPT.test(driver),
        message: (r.message?.text ?? rule?.shortDescription?.text ?? ruleId).split("\n")[0].slice(0, 300),
      });
    }
  }
  return out;
}

/** Read and convert each `--import` file. Throws SarifError naming the file. */
export function importSarif(root, paths, config) {
  const findings = [];
  const drivers = new Set();
  for (const p of paths) {
    let doc;
    try {
      doc = JSON.parse(readFileSync(resolve(p), "utf8"));
    } catch (e) {
      throw new SarifError(`--import ${p}: ${e.message}`);
    }
    try {
      for (const f of sarifFindings(root, doc, (d) => config.sarif?.[d] ?? {})) {
        if (matchesAny(f.file, config.sarif?.[f.check.slice("sarif:".length)]?.exclude ?? [])) continue;
        drivers.add(f.check);
        findings.push(f);
      }
      for (const run of doc.runs) drivers.add(`sarif:${driverOf(run)}`);
    } catch (e) {
      throw new SarifError(`--import ${p}: ${e.message}`);
    }
  }
  return { findings, drivers: [...drivers] };
}
