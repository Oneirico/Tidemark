// tidemark mutate [--root <dir>] [--tests <glob,glob>] [--max <n>]
//                 [--plan] [--record [--accept-new]] [--format text|json] [--output <file>]
//
// Plants a bug under each `source-pins` finding and runs that test file alone
// (#42, ADR-0002 §2.2). Each test file's command comes from
// `.tidemark/config.json` → `mutate.commands`. Survivors are findings of
// `mutation/survived`, ratcheted against `.tidemark/baseline.json`:
//
//   (default)     exit 1 when a mutant survives that the baseline does not hold
//   --record      lower the mark to what survived now (shrink-only), for the
//                 mutants this run executed; `--accept-new` also records new
//                 survivors, in a diff a reviewer reads
//   --plan        list the mutants and run nothing
//
// The sample is biased: mutants sit where a test already reads source text,
// so the survival rate describes the flagged tests, not the suite.
//
// Exit: 0 no new survivor · 1 a new survivor · 2 usage, config, or a file that would not restore.
import { writeFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { CONFIG_DIR, BASELINE_FILE, ConfigError } from "../engine/config.mjs";
import { readBaseline, readFloors, compare, nextBaseline, writeBaseline, findingKey } from "../engine/baseline.mjs";
import { plan, execute, survivorFindings, summary, DEFAULT_MAX } from "../mutate/mutate.mjs";

function parse(argv) {
  const a = { root: process.cwd(), tests: null, max: null, plan: false, record: false, acceptNew: false, format: "text", output: null };
  const rest = [...argv];
  const value = (flag) => {
    const v = rest.shift();
    if (v === undefined || v.startsWith("--")) throw new Error(`${flag} needs a value`);
    return v;
  };
  while (rest.length) {
    const flag = rest.shift();
    if (flag === "--root") a.root = resolve(value(flag));
    else if (flag === "--tests") a.tests = value(flag).split(",");
    else if (flag === "--max") a.max = Number(value(flag));
    else if (flag === "--plan") a.plan = true;
    else if (flag === "--record") a.record = true;
    else if (flag === "--accept-new") a.acceptNew = true;
    else if (flag === "--format") a.format = value(flag);
    else if (flag === "--output") a.output = value(flag);
    else throw new Error(`unknown option "${flag}"`);
  }
  if (!["text", "json"].includes(a.format)) throw new Error("--format must be text or json");
  if (a.max !== null && !(a.max > 0)) throw new Error("--max must be a positive number");
  return a;
}

/** The baseline to write: mutation entries for executed mutants follow this run; every other entry stays. */
export function recorded(baseline, findings, executedKeys, acceptNew) {
  const next = nextBaseline(findings, baseline, { acceptNew, ran: ["mutation"] });
  for (const [k, was] of baseline ?? []) {
    if (k.startsWith("mutation|") && !executedKeys.has(k) && !(k in next.entries)) next.entries[k] = was;
  }
  next.entries = Object.fromEntries(Object.entries(next.entries).sort(([x], [y]) => x.localeCompare(y)));
  return next;
}

function text(report) {
  const lines = [];
  for (const m of report.mutants) {
    lines.push(`  ${m.result.padEnd(8)} ${m.op.padEnd(10)} ${m.target}:${m.line}  ← ${m.test}${m.baseline === "new" ? "  [new]" : ""}`);
  }
  for (const s of report.skipped) lines.push(`  skipped  ${s.test}: ${s.reason}`);
  const s = report.summary;
  lines.push(`\ntidemark mutate: ${report.mutants.length} of ${report.planned} planned mutants run; ` +
    `killed ${s.killed}, survived ${s.survived}${s.invalid ? `, invalid ${s.invalid}` : ""}; survival ${Math.round(s.survivalRate * 100)} %` +
    `; ${report.fresh} new survivor(s)`);
  lines.push("  (biased sample: mutants sit under tests that read source text — the rate describes those tests, not the suite)");
  if (report.fresh) lines.push("  FAIL: fix the test (call the code), or record the survivor with `tidemark mutate --record --accept-new` in a reviewed diff.");
  return lines.join("\n") + "\n";
}

const fail = (message) => {
  process.stderr.write(`tidemark: ${message}\n`);
  return 2;
};
const emitTo = (args, body) => (args.output ? writeFileSync(args.output, body) : process.stdout.write(body));

function planText(planned) {
  return planned.mutants.map((m) => `  ${m.op.padEnd(10)} ${m.target}:${m.line}  ← ${m.test}\n      ${m.text.trim()}`).join("\n") +
    `\n${planned.mutants.length} of ${planned.planned} mutants\n`;
}

// A survivor's baseline key, the same whether or not it survived this time.
const keyOf = (m) => findingKey(survivorFindings([{ ...m, result: "survived" }])[0]);

function record(baselinePath, baseline, findings, ran, acceptNew) {
  const executed = new Set(ran.mutants.map(keyOf));
  const next = recorded(baseline, findings, executed, acceptNew);
  const floors = readFloors(baselinePath);
  writeBaseline(baselinePath, floors?.size ? { ...next, floors: Object.fromEntries(floors) } : next);
}

function reportOf(args, planned, ran, fresh) {
  const freshKeys = new Set(fresh.map(findingKey));
  const mutants = ran.mutants.map((m) => (m.result === "survived" ? { ...m, baseline: freshKeys.has(keyOf(m)) ? "new" : "unchanged" } : m));
  return { tool: "tidemark", command: "mutate", root: args.root, planned: planned.planned, mutants, skipped: ran.skipped,
    summary: summary(ran.mutants, ran.skipped), fresh: args.record && args.acceptNew ? 0 : fresh.length };
}

export function runMutate(argv) {
  let args;
  try { args = parse(argv); } catch (e) { return fail(e.message); }
  const baselinePath = join(args.root, CONFIG_DIR, BASELINE_FILE);
  let planned, baseline;
  try {
    baseline = readBaseline(baselinePath);
    const all = plan(args.root, { only: args.tests, max: Infinity });
    planned = { ...all, mutants: all.mutants.slice(0, args.max ?? all.config.mutate.max ?? DEFAULT_MAX) };
  } catch (e) {
    return fail(`${e instanceof ConfigError ? "" : "error: "}${e.message}`);
  }
  if (args.plan) {
    emitTo(args, args.format === "json" ? JSON.stringify(planned.mutants, null, 2) + "\n" : planText(planned));
    return 0;
  }
  let ran;
  try {
    ran = execute(args.root, planned, { log: (m) => process.stderr.write(`${m}\n`) });
  } catch (e) {
    return fail(`mutate stopped: ${e.message}`);
  }
  const findings = survivorFindings(ran.mutants);
  const { fresh } = compare(findings, baseline, ["mutation"]);
  if (args.record) record(baselinePath, baseline, findings, ran, args.acceptNew);
  const report = reportOf(args, planned, ran, fresh);
  emitTo(args, args.format === "json" ? JSON.stringify(report, null, 2) + "\n" : text(report));
  return report.fresh ? 1 : 0;
}
