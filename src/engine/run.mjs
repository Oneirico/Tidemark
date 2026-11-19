// One run: load the config, read the files once, run every enabled check,
// apply the in-line waivers and the tooling downgrade, and hand back findings.
import { loadConfig, checkSettings } from "./config.mjs";
import { collectFiles, collectText } from "./files.mjs";
import { matchesAny } from "./glob.mjs";
import { CHECKS } from "../checks/index.mjs";
import { importSarif } from "./sarif.mjs";
import { readFileSync, existsSync } from "node:fs";
import { join } from "node:path";

export const SEVERITIES = ["high", "medium", "low"];
const DOWN = { high: "medium", medium: "low", low: "low" };

// `tidemark: allow <check-id> <reason>` on the line or the line above waives
// that check there. The reason is required: a waiver nobody can read later is
// an escape hatch, and counting those is half of what Tidemark is for.
const ALLOW = /tidemark:\s*allow\s+([\w:-]+)(?:\s+(\S.*?))?\s*(?:\*\/|-->|=#)?\s*$/;

function waiverAt(file, line) {
  const same = ALLOW.exec(file.raw[line - 1] ?? "");
  if (same) return { check: same[1], reason: same[2] ?? "", line };
  // The line above counts only when it holds nothing but the waiver: a waiver
  // trailing another line of code belongs to that line, not to the next one.
  const above = line >= 2 ? ALLOW.exec(file.raw[line - 2] ?? "") : null;
  if (above && (file.code[line - 2] ?? "").trim() === "") return { check: above[1], reason: above[2] ?? "", line: line - 1 };
  return null;
}

// A finding an imported tool reports in a file Tidemark does not read as source
// (a lockfile, a YAML) can still be waived on its line: read the file for that.
function rawFile(root, byRel, rel) {
  if (byRel.has(rel)) return byRel.get(rel);
  const abs = join(root, rel);
  if (!existsSync(abs)) return null;
  const raw = readFileSync(abs, "utf8").split("\n");
  const file = { rel, raw, code: raw.map(() => "") };
  byRel.set(rel, file);
  return file;
}

function applyWaivers(root, findings, byRel) {
  const kept = [];
  const waived = {}; // "check/rule" -> count: the measure of whether a rule is wrong (#11)
  const unreasoned = new Set();
  for (const f of findings) {
    const file = f.line ? rawFile(root, byRel, f.file) : null;
    const w = file ? waiverAt(file, f.line) : null;
    if (w && w.check === f.check && w.reason) {
      const id = `${f.check}/${f.rule}`;
      waived[id] = (waived[id] ?? 0) + 1;
      continue;
    }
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

/**
 * Per rule: findings left, findings waived, and the waiver rate. A rule whose
 * rate passes ~10 % is likely wrong, not the code (ADR-0001 §5).
 */
export function waiverRates(findings, waived) {
  const rows = {};
  const row = (id) => (rows[id] ??= { findings: 0, waived: 0, waiverRate: 0 });
  for (const f of findings) row(`${f.check}/${f.rule}`).findings++;
  for (const [id, n] of Object.entries(waived)) row(id).waived = n;
  for (const r of Object.values(rows)) r.waiverRate = r.waived ? +(r.waived / (r.waived + r.findings)).toFixed(3) : 0;
  return rows;
}

/**
 * Run every enabled check over `root`. Returns { config, files, findings, waived, ran, floors }.
 *
 * `config`: judge with this config instead of root's own — a commit's tree is
 * judged by today's rules (#51). `changed`: a predicate on a path; only the
 * checks that read one file at a time (`perFile`) run, given only those files,
 * and only findings in them are kept — what makes an edit hook fast (#52).
 * A check that needs the whole repository (cycles, tag-dispatch) is left to
 * the full run, and `skipped` names it. `within`: a predicate on a path; the
 * run reads only those files (what git tracks, when judging against a commit).
 */
export function runChecks(root, { only, imports = [], config: given, changed = null, within = null } = {}) {
  const config = given ?? loadConfig(root);
  const files = within ? collectFiles(root, config).filter((f) => within(f.rel)) : collectFiles(root, config);
  const byRel = new Map(files.map((f) => [f.rel, f]));
  // Files beyond source code a check names by glob (agent instruction files, #19).
  const textFiles = (globs) => collectText(root, config, globs);
  const ctx = { root, config, files, textFiles };
  const narrow = changed && { ...ctx, files: files.filter((f) => changed(f.rel)), textFiles: (globs) => textFiles(globs).filter((f) => changed(f.rel)) };
  const findings = [];
  const floors = new Map(); // "check|file|key" -> value: counts that may not fall (#18)
  const ran = [], skipped = [];
  for (const check of CHECKS) {
    if (only && !only.includes(check.id)) continue;
    const settings = checkSettings(config, check.id);
    if (settings === false) continue;
    if (changed && !check.perFile) { skipped.push(check.id); continue; }
    ran.push(check.id);
    // Every check takes `exclude`: paths this repository has decided the check
    // does not govern (a test suite's own fixtures of the thing being tested).
    const excluded = settings.exclude ?? [];
    for (const f of check.run(narrow || ctx, settings)) {
      if (excluded.length && matchesAny(f.file, excluded)) continue;
      if (changed && !changed(f.file)) continue;
      if (f.floor) { floors.set(`${check.id}|${f.file}|${f.key}`, f.value); continue; }
      const file = byRel.get(f.file);
      const scope = f.scope ?? file?.scope ?? "runtime";
      const severity = scope === "tooling" ? DOWN[f.severity] : f.severity;
      findings.push({ check: check.id, ...f, scope, severity });
    }
  }
  // Imported tools' findings (#23) are ratcheted alongside, each tool its own check.
  if (imports.length) {
    const imported = importSarif(root, imports, config);
    // Tooling paths drop one severity, as for Tidemark's own findings — except a
    // secret, which leaks the same from a dev script as from the product.
    for (const f of imported.findings) {
      if (changed && !changed(f.file)) continue;
      const tooling = matchesAny(f.file, config.tooling);
      findings.push({ ...f, scope: tooling ? "tooling" : "runtime", severity: tooling && !f.noAccept ? DOWN[f.severity] : f.severity });
    }
    ran.push(...imported.drivers);
  }
  const { kept, waived } = applyWaivers(root, findings, byRel);
  ran.push("waivers"); // the engine's own rule: always runs, so its baseline entries are always judged
  return { config, files, findings: kept, waived, ran, floors, skipped };
}
