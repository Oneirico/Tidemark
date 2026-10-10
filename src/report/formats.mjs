// How a run is shown: text for a person, JSON for a scorecard, SARIF 2.1.0 for
// GitHub code scanning (findings land inline on the pull request).
import { CHECKS } from "../checks/index.mjs";
import { SEVERITIES, waiverRates } from "../engine/run.mjs";

// A rule needs a few waivers before its rate says anything.
const SUSPECT = { rate: 0.1, minWaived: 5 };
const totalWaived = (waived) => Object.values(waived).reduce((a, b) => a + b, 0);

function suspectRules(findings, waived) {
  return Object.entries(waiverRates(findings, waived))
    .filter(([, r]) => r.waived >= SUSPECT.minWaived && r.waiverRate > SUSPECT.rate)
    .map(([id, r]) => `  ${id}: ${Math.round(r.waiverRate * 100)} % waived (${r.waived} of ${r.waived + r.findings}) — this rule may be wrong; open an issue on Tidemark`);
}

const RANK = { high: 0, medium: 1, low: 2 };
const order = (a, b) => RANK[a.severity] - RANK[b.severity] || a.file.localeCompare(b.file) || (a.line ?? 0) - (b.line ?? 0);

function counts(findings) {
  const c = Object.fromEntries(SEVERITIES.map((s) => [s, 0]));
  for (const f of findings) c[f.severity]++;
  return c;
}

export function text({ findings, ran, fresh, shrunk, files, gating, waived }) {
  const lines = [];
  const show = gating ? fresh : findings;
  const byCheck = new Map();
  for (const f of [...show].sort(order)) {
    if (!byCheck.has(f.check)) byCheck.set(f.check, []);
    byCheck.get(f.check).push(f);
  }
  for (const [check, fs] of byCheck) {
    lines.push(`\n${check}`);
    for (const f of fs) {
      const where = f.line ? `${f.file}:${f.line}` : f.file;
      const tag = !gating && f.baseline === "new" ? "  [new]" : "";
      lines.push(`  ${f.severity.padEnd(6)} ${f.rule.padEnd(18)} ${where}  ${f.message}${tag}`);
    }
  }
  const c = counts(findings);
  lines.push(
    `\ntidemark: ${files} files, checks: ${ran.filter((c) => c !== "waivers").join(", ")}`,
    `  ${findings.length} findings (high ${c.high}, medium ${c.medium}, low ${c.low}); ${fresh.length} above the mark; ${totalWaived(waived)} waived`,
  );
  lines.push(...suspectRules(findings, waived));
  if (shrunk.length) lines.push(`  ${shrunk.length} baseline entries fell — run \`tidemark baseline\` to lower the mark`);
  if (gating && fresh.length) {
    lines.push(`  FAIL: ${fresh.length} new finding(s). Fix them, or waive one with \`tidemark: allow <check> <reason>\`.`);
  }
  return lines.join("\n").replace(/^\n/, "") + "\n";
}

export function json({ root, findings, ran, fresh, shrunk, files, waived }) {
  const byCheck = {};
  for (const id of ran) byCheck[id] = { ...counts(findings.filter((f) => f.check === id)), new: fresh.filter((f) => f.check === id).length };
  return JSON.stringify({ tool: "tidemark", root, files, checks: byCheck, totals: { ...counts(findings), new: fresh.length },
    waived: totalWaived(waived), rules: waiverRates(findings, waived), baselineFell: shrunk.length, findings: [...findings].sort(order) }, null, 2) + "\n";
}

const LEVEL = { high: "error", medium: "warning", low: "note" };

export function sarif({ findings, version }) {
  const rules = [];
  const ruleIndex = new Map();
  for (const f of findings) {
    const id = `${f.check}/${f.rule}`;
    if (ruleIndex.has(id)) continue;
    const check = CHECKS.find((c) => c.id === f.check);
    ruleIndex.set(id, rules.length);
    rules.push({ id, name: id, shortDescription: { text: check?.title ?? f.check },
      fullDescription: { text: check?.description ?? f.check }, properties: { practice: check?.practice } });
  }
  const results = findings.map((f) => ({
    ruleId: `${f.check}/${f.rule}`,
    ruleIndex: ruleIndex.get(`${f.check}/${f.rule}`),
    level: LEVEL[f.severity],
    message: { text: f.message },
    baselineState: f.baseline === "new" ? "new" : "unchanged",
    locations: [{ physicalLocation: { artifactLocation: { uri: f.file }, ...(f.line ? { region: { startLine: f.line } } : {}) } }],
    partialFingerprints: { tidemark: [f.check, f.rule, f.file, f.key].join("|") },
  }));
  return JSON.stringify({
    $schema: "https://json.schemastore.org/sarif-2.1.0.json",
    version: "2.1.0",
    runs: [{ tool: { driver: { name: "tidemark", version, informationUri: "https://github.com/Oneirico/tidemark", rules } }, results }],
  }, null, 2) + "\n";
}
