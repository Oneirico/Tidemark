// How a run is shown: text for a person, JSON for a scorecard, SARIF 2.1.0 for
// GitHub code scanning (findings land inline on the pull request).
import { CHECKS } from "../checks/index.mjs";
import { SEVERITIES, waiverRates } from "../engine/run.mjs";
import { lowest } from "../engine/health.mjs";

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

const short = (sha) => sha.slice(0, 10);
const against = (mark) => (mark?.kind === "commit" ? `the mark at ${short(mark.commit)} (${mark.ref})` : "the baseline");

/**
 * For an agent's edit hook (#52): one line per finding in the changed files,
 * worst first, each saying what to do — or one line when there is nothing.
 */
function changedText({ findings, fresh, gating, changed, mark }) {
  const show = [...(gating ? fresh : findings)].sort(order);
  const scope = `${changed.files} changed file${changed.files === 1 ? "" : "s"}, against ${against(mark)}`;
  // The whole-repository checks are the full run's, and the agent should know they did not run.
  const rest = changed.skipped.length ? `; ${changed.skipped.join(", ")} run in the full check` : "";
  if (!show.length) return `tidemark: clean — ${scope}${rest}\n`;
  const lines = [`tidemark: ${show.length} to fix in ${scope}:`];
  for (const f of show) lines.push(`  ${f.line ? `${f.file}:${f.line}` : f.file}  ${f.message}  [${f.check}/${f.rule}]`);
  if (gating) lines.push("Fix these before going on; a deliberate exception takes `tidemark: allow <check> <reason>` on the line.");
  if (rest) lines.push(`(${rest.slice(2)})`);
  return lines.join("\n") + "\n";
}

function hotspotText(hotspots, mark) {
  if (!hotspots?.length) return [];
  const lines = [`\nhotspots since ${short(mark.commit)} (${mark.ref}) — the files changed in most commits; report only`];
  for (const h of hotspots) {
    const smells = h.findings.map((f) => `${f.check}/${f.rule} ${f.key}${f.measure === undefined ? "" : ` ${f.measure}`}`).join(", ");
    lines.push(`  ${String(h.commits).padStart(3)} commits  ${String(h.lines).padStart(5)} lines  ${h.file}${h.test ? " (test)" : ""}${smells ? `  — ${smells}` : ""}`);
  }
  return lines;
}

// The few least healthy functions, each with what costs it most (#59).
const LOWEST = 5;
function healthText(health) {
  if (!health) return [];
  const worst = lowest(health, LOWEST).filter((f) => f.score < 10);
  const lines = [`\nhealth (${health.model}): mean ${health.mean} over ${health.functions} functions; report only`];
  for (const f of worst) {
    const why = f.deductions.map((d) => `${d.rule} ${d.measure}/${d.limit} −${d.points}`).join(", ");
    lines.push(`  ${f.score.toFixed(1).padStart(4)}  ${f.file}:${f.line} ${f.key}()  — ${why}`);
  }
  return lines;
}

/** The run in a few lines: what was read, how many, what the mark is, and whether it failed. */
function footer({ findings, ran, fresh, shrunk, files, gating, waived, mark }) {
  const c = counts(findings);
  const lines = [
    `\ntidemark: ${files} files, checks: ${ran.filter((id) => id !== "waivers").join(", ")}`,
    `  ${findings.length} findings (high ${c.high}, medium ${c.medium}, low ${c.low}); ${fresh.length} above the mark; ${totalWaived(waived)} waived`,
    ...suspectRules(findings, waived),
  ];
  const atCommit = mark?.kind === "commit";
  if (atCommit) lines.push(`  judged against ${against(mark)}, not the baseline file`);
  if (shrunk.length) lines.push(atCommit ? `  ${shrunk.length} entries of that mark are gone or smaller — debt paid down since then`
    : `  ${shrunk.length} baseline entries fell — run \`tidemark baseline\` to lower the mark`);
  if (gating && fresh.length) lines.push(`  FAIL: ${fresh.length} new finding(s). Fix them, or waive one with \`tidemark: allow <check> <reason>\`.`);
  return lines;
}

export function text(view) {
  if (view.changed) return changedText(view);
  const { findings, fresh, gating, mark, hotspots } = view;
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
  if (!gating) lines.push(...hotspotText(hotspots, mark), ...healthText(view.health));
  lines.push(...footer(view));
  return lines.join("\n").replace(/^\n/, "") + "\n";
}

// One sentence for a person or a portal (the delivery portal's evidence `summary`, at
// most 500 characters): how many are above the mark, and the worst by name.
const SUMMARY_MAX = 500;
export function summary({ findings, fresh, mark }) {
  const vs = against(mark);
  if (!fresh.length) return `Nothing above ${vs} (${findings.length} finding${findings.length === 1 ? "" : "s"}, all already there).`;
  const head = `${fresh.length} finding${fresh.length === 1 ? "" : "s"} above ${vs}: `;
  const parts = [...fresh].sort(order).map((f) => `${f.check}/${f.rule} ${f.key} in ${f.file}`);
  let text = head;
  for (const [i, p] of parts.entries()) {
    const more = parts.length - i - 1;
    const next = `${i ? "; " : ""}${p}`;
    const tail = more ? `; and ${more} more.` : ".";
    if ((text + next + tail).length > SUMMARY_MAX) return `${text}${i ? "; " : ""}and ${parts.length - i} more.`.slice(0, SUMMARY_MAX);
    text += next;
  }
  return text + ".";
}

export function json({ root, findings, ran, fresh, shrunk, files, waived, mark, changed, hotspots, health }) {
  const byCheck = {};
  for (const id of ran) byCheck[id] = { ...counts(findings.filter((f) => f.check === id)), new: fresh.filter((f) => f.check === id).length };
  return JSON.stringify({ tool: "tidemark", root, files, mark, summary: summary({ findings, fresh, mark }), ...(changed ? { changed } : {}), ...(hotspots ? { hotspots } : {}), checks: byCheck, totals: { ...counts(findings), new: fresh.length },
    waived: totalWaived(waived), rules: waiverRates(findings, waived), baselineFell: shrunk.length, findings: [...findings].sort(order),
    ...(health ? { health } : {}) }, null, 2) + "\n";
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
