// One run: load the config, read the files once, run every enabled check,
// apply the in-line waivers and the tooling downgrade, and hand back findings.
import { loadConfig, checkSettings } from "./config.mjs";
import { collectFiles } from "./files.mjs";
import { matchesAny } from "./glob.mjs";
import { CHECKS } from "../checks/index.mjs";

export const SEVERITIES = ["high", "medium", "low"];
const DOWN = { high: "medium", medium: "low", low: "low" };

// `tidemark: allow <check-id> <reason>` on the line or the line above waives
// that check there. The reason is required: a waiver nobody can read later is
// an escape hatch, and counting those is half of what Tidemark is for.
const ALLOW = /tidemark:\s*allow\s+([\w-]+)(?:\s+(\S.*?))?\s*(?:\*\/|-->|=#)?\s*$/;

function waiverAt(file, line) {
  for (const i of [line - 1, line - 2]) {
    const m = i >= 0 ? ALLOW.exec(file.raw[i] ?? "") : null;
    if (m) return { check: m[1], reason: m[2] ?? "", line: i + 1 };
  }
  return null;
}

function applyWaivers(findings, byRel) {
  const kept = [];
  let waived = 0;
  const unreasoned = new Set();
  for (const f of findings) {
    const file = byRel.get(f.file);
    const w = file && f.line ? waiverAt(file, f.line) : null;
    if (w && w.check === f.check && w.reason) { waived++; continue; }
    if (w && w.check === f.check && !w.reason) unreasoned.add(`${f.file}:${w.line}`);
    kept.push(f);
  }
  for (const at of unreasoned) {
    const [file, line] = at.split(":");
    kept.push({
      check: "waivers", rule: "no-reason", severity: "medium", file, line: Number(line), key: "allow-without-reason",
      message: "a `tidemark: allow` without a reason waives nothing — say why",
    });
  }
  return { kept, waived };
}

/** Run every enabled check over `root`. Returns { config, files, findings, ran }. */
export function runChecks(root, { only } = {}) {
  const config = loadConfig(root);
  const files = collectFiles(root, config);
  const byRel = new Map(files.map((f) => [f.rel, f]));
  const ctx = { root, config, files };
  const findings = [];
  const ran = [];
  for (const check of CHECKS) {
    if (only && !only.includes(check.id)) continue;
    const settings = checkSettings(config, check.id);
    if (settings === false) continue;
    ran.push(check.id);
    // Every check takes `exclude`: paths this repository has decided the check
    // does not govern (a test suite's own fixtures of the thing being tested).
    const excluded = settings.exclude ?? [];
    for (const f of check.run(ctx, settings)) {
      if (excluded.length && matchesAny(f.file, excluded)) continue;
      const file = byRel.get(f.file);
      const scope = f.scope ?? file?.scope ?? "runtime";
      const severity = scope === "tooling" ? DOWN[f.severity] : f.severity;
      findings.push({ check: check.id, ...f, scope, severity });
    }
  }
  const { kept, waived } = applyWaivers(findings, byRel);
  ran.push("waivers"); // the engine's own rule: always runs, so its baseline entries are always judged
  return { config, files, findings: kept, waived, ran };
}
