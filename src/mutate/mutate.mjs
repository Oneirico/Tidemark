// tidemark mutate (#42): plant a bug under each pinned test, run that test
// file alone, and record whether it noticed. The evidence the static
// `source-pins` check can only point at (ADR-0002 §2.2).
//
// With `src/sweep/`, the only code that runs a process. It runs the
// repository's OWN test command, as declared in `.tidemark/config.json`
// (`mutate.commands`), with no shell, in a throwaway copy (`isolate.mjs`).
// It never reaches the network.
import { spawnSync } from "node:child_process";
import { readFileSync } from "node:fs";
import { join, posix } from "node:path";
import { runChecks } from "../engine/run.mjs";
import { matchesAny } from "../engine/glob.mjs";
import { pinsIn } from "../checks/source-pins.mjs";
import { mutantsOf, pinnedLines } from "./operators.mjs";
import { isolate } from "./isolate.mjs";

const DEFAULT_TIMEOUT_S = 300;
export const DEFAULT_MAX = 100;
const LINES_PER_PIN = 2;
// A mutant the language refuses to load was not caught by a test; it is not counted.
const INVALID = /SyntaxError|IndentationError|TabError|ParseError|Unexpected token|ERROR: LoadError: syntax/;

/** The command that runs one test file, from the config: { argv, cwd, timeout } or null. */
export function commandFor(testRel, commands = []) {
  const c = commands.find((x) => matchesAny(testRel, x.tests));
  if (!c) return null;
  const cwd = c.cwd ?? ".";
  const file = posix.relative(cwd === "." ? "" : cwd, testRel) || testRel;
  return { argv: c.run.map((a) => a.replaceAll("{file}", file)), cwd, timeout: (c.timeout ?? DEFAULT_TIMEOUT_S) * 1000 };
}

// A test runner that finds itself inside another reports to the outer one
// and exits 0 whatever happened (`node --test` under `node --test`): the run
// would call every mutant a survivor.
const NESTED = ["NODE_TEST_CONTEXT"];

function runTest(dir, cmd) {
  const started = Date.now();
  const env = { ...process.env, CI: process.env.CI ?? "1" };
  for (const k of NESTED) delete env[k];
  const r = spawnSync(cmd.argv[0], cmd.argv.slice(1), {
    cwd: join(dir, cmd.cwd), encoding: "utf8", timeout: cmd.timeout, maxBuffer: 64 * 1024 * 1024, env,
  });
  const output = `${r.stdout ?? ""}${r.stderr ?? ""}`;
  const result = r.error?.code === "ETIMEDOUT" || r.signal === "SIGTERM" ? "timeout"
    : r.error ? "error" : r.status === 0 ? "pass" : INVALID.test(output) ? "invalid" : "fail";
  return { result, ms: Date.now() - started, tail: output.slice(-400), error: r.error?.message };
}

/** Every mutant the pins name, in a stable order: [{ test, target, line, op, original, text }]. */
export function plan(root, { only = null, max = DEFAULT_MAX } = {}) {
  const run = runChecks(root, { only: ["source-pins"] });
  const byRel = new Map(run.files.map((f) => [f.rel, f]));
  const seen = new Set();
  const out = [];
  for (const file of run.files.filter((f) => f.isTest && (!only || matchesAny(f.rel, only)))) {
    for (const pin of pinsIn(file, byRel, run.config)) {
      if (!pin.resolved) continue;
      const target = byRel.get(pin.target);
      for (const i of pinnedLines(target.raw, pin.code, pin.literal).slice(0, LINES_PER_PIN)) {
        for (const m of mutantsOf(target.raw[i], target.lang, target.structure[i])) {
          const id = `${file.rel}|${pin.target}|${i}|${m.op}`;
          if (seen.has(id)) continue;
          seen.add(id);
          out.push({ test: file.rel, target: pin.target, line: i + 1, op: m.op, original: target.raw[i], text: m.text });
        }
      }
    }
  }
  return { config: run.config, mutants: out.slice(0, max), planned: out.length };
}

/**
 * Run the plan. Each test file runs once unmutated first; one that does not
 * pass is skipped, not counted. Returns { mutants (with result), skipped }.
 */
export function execute(root, { mutants, config }, { log = () => {} } = {}) {
  const settings = config.mutate ?? {};
  const box = isolate(root, { link: settings.link ?? [] });
  const green = new Map(); // test -> null (green) | reason skipped
  const done = [], skipped = [];
  try {
    for (const m of mutants) {
      const cmd = commandFor(m.test, settings.commands);
      if (!green.has(m.test)) {
        const base = cmd ? runTest(box.dir, cmd) : null;
        const reason = !cmd ? "no command in mutate.commands matches it" : base.result !== "pass" ? `fails unmutated (${base.result}${base.error ? `: ${base.error}` : ""})` : null;
        green.set(m.test, reason);
        if (reason) { skipped.push({ test: m.test, reason }); log(`skip ${m.test}: ${reason}`); }
      }
      if (green.get(m.test)) continue;
      const lines = readFileSync(join(box.dir, m.target), "utf8").split("\n");
      lines[m.line - 1] = m.text;
      box.plant(m.target, lines.join("\n"));
      let r;
      try { r = runTest(box.dir, cmd); } finally { box.restore(m.target); }
      const result = r.result === "pass" ? "survived" : r.result === "invalid" ? "invalid" : "killed";
      done.push({ ...m, result, ms: r.ms, ...(result === "killed" ? {} : { tail: r.tail }) });
      log(`${result.padEnd(8)} ${m.op.padEnd(10)} ${m.target}:${m.line}  (${m.test})`);
    }
  } finally {
    box.dispose();
  }
  return { mutants: done, skipped };
}

/** Survivors as findings, ratcheted like any other: keyed by target, operator and the line as written. */
export function survivorFindings(mutants) {
  return mutants.filter((m) => m.result === "survived").map((m) => ({
    check: "mutation", rule: "survived", severity: "medium", scope: "runtime", file: m.test, line: 0,
    key: `${m.target} ${m.op} ${m.original.trim()}`,
    message: `a bug planted in ${m.target}:${m.line} (${m.op}: \`${m.text.trim().slice(0, 80)}\`) left this test green`,
  }));
}

export function summary(mutants, skipped) {
  const n = (r) => mutants.filter((m) => m.result === r).length;
  const killed = n("killed"), survived = n("survived");
  return { killed, survived, invalid: n("invalid"), skippedTests: skipped.length,
    survivalRate: killed + survived ? +(survived / (killed + survived)).toFixed(3) : 0 };
}
