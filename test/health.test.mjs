// The health score (#59): a function under every limit scores 10, one over a
// limit is explained by that rule alone, a worse measure never scores higher,
// and nothing about it is a finding or touches the gate.
import { test } from "node:test";
import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { repo } from "./helpers.mjs";
import { runChecks } from "../src/engine/run.mjs";
import { score, MODEL } from "../src/engine/health.mjs";

// Tight limits keep the planted functions a few lines long.
const LIMITS = { maxComplexity: 5, maxNesting: 2, maxBumps: 1, bumpDepth: 2, maxParameters: 2, maxConditionOperators: 1 };
const CONFIG = { checks: { complexity: LIMITS, size: { maxFunctionLines: 12 } } };
const healthOf = (files, config = CONFIG) => runChecks(repo({ ".tidemark/config.json": config, ...files }), { only: ["complexity"] });
const scored = (files, config) => {
  const h = healthOf(files, config).health;
  return Object.fromEntries(h.files.flatMap((f) => f.functions).map((f) => [f.key, f]));
};

const n = (k, line) => Array.from({ length: k }, (_, i) => line(i));

// Per language: a clean function, and one over each limit in turn — and only that one.
const LANGS = {
  "src/h.ts": {
    clean: ["function clean(a) {", "  if (a) x();", "  return a;", "}"],
    cyclomatic: ["function cyclomatic(a) {", ...n(5, (i) => `  if (a${i}) x();`), "}"],
    nesting: ["function nesting(a) {", "  if (a) {", "    if (b) {", "      if (c) {", "        x();", "      }", "    }", "  }", "}"],
    "bumpy-road": ["function bumpy(a) {", ...n(2, () => ["  if (a) {", "    if (b) {", "      x();", "    }", "  }"]).flat(), "}"],
    parameters: ["function parameters(a, b, c) {", "  return a;", "}"],
    conditional: ["function conditional(a) {", "  if (a && b && c) x();", "}"],
    function: ["function long(a) {", ...n(12, (i) => `  x${i}();`), "}"],
  },
  "src/h.py": {
    clean: ["def clean(a):", "    if a:", "        x()", "    return a"],
    cyclomatic: ["def cyclomatic(a):", ...n(5, (i) => `    if a${i}:\n        x()`)],
    nesting: ["def nesting(a):", "    if a:", "        if b:", "            if c:", "                x()"],
    "bumpy-road": ["def bumpy(a):", ...n(2, () => ["    if a:", "        if b:", "            x()", "    y()"]).flat()],
    parameters: ["def parameters(a, b, c):", "    return a"],
    conditional: ["def conditional(a):", "    if a and b and c:", "        x()"],
    function: ["def long(a):", ...n(12, (i) => `    x${i}()`)],
  },
  "src/h.jl": {
    clean: ["function clean(a)", "    if a", "        x()", "    end", "    a", "end"],
    cyclomatic: ["function cyclomatic(a)", ...n(5, (i) => `    a${i} && x()`), "end"],
    nesting: ["function nesting(a)", "    if a", "        if b", "            if c", "                x()", "            end", "        end", "    end", "end"],
    "bumpy-road": ["function bumpy(a)", ...n(2, () => ["    if a", "        if b", "            x()", "        end", "    end"]).flat(), "end"],
    parameters: ["function parameters(a, b, c)", "    a", "end"],
    conditional: ["function conditional(a)", "    if a && b && c", "        x()", "    end", "end"],
    function: ["function long(a)", ...n(12, (i) => `    x${i}()`), "end"],
  },
};

for (const [path, cases] of Object.entries(LANGS)) {
  test(`${path}: under every limit scores 10; over one limit, that rule is the only deduction (#59)`, () => {
    for (const [rule, lines] of Object.entries(cases)) {
      const fns = Object.values(scored({ [path]: lines.join("\n") + "\n" }));
      assert.equal(fns.length, 1, `${rule}: one function`);
      const [fn] = fns;
      if (rule === "clean") {
        assert.deepEqual([fn.score, fn.deductions], [10, []], JSON.stringify(fn.measures));
        continue;
      }
      assert.ok(fn.score < 10, `${rule} scores below 10`);
      assert.deepEqual(fn.deductions.map((d) => d.rule), [rule], `${rule}: ${JSON.stringify(fn.measures)}`);
    }
  });
}

const MEASURES = { complexity: 5, nesting: 2, bumps: 1, params: 2, conditionOperators: 1, lines: 12 };
const RULE_LIMITS = { cyclomatic: 5, nesting: 2, "bumpy-road": 1, function: 12, parameters: 2, conditional: 1 };

test("monotonic: making any measure worse never raises the score (#59)", () => {
  let seed = 59;
  const rand = (k) => (seed = (seed * 1103515245 + 12345) % 2 ** 31) % k;
  for (let trial = 0; trial < 200; trial++) {
    const base = Object.fromEntries(Object.keys(MEASURES).map((k) => [k, rand(MEASURES[k] * 4)]));
    for (const k of Object.keys(MEASURES)) {
      let prev = score(base, RULE_LIMITS).score;
      for (let v = base[k] + 1; v < base[k] + 60; v++) {
        const s = score({ ...base, [k]: v }, RULE_LIMITS).score;
        assert.ok(s <= prev && s >= 1, `${k}=${v}: ${s} after ${prev}`);
        prev = s;
      }
    }
  }
});

test("a function of complexity 116 scores near the floor; deductions add up to what was lost (#59)", () => {
  const { score: s, deductions } = score({ complexity: 116, nesting: 3, bumps: 1, params: 2, conditionOperators: 2, lines: 70 },
    { cyclomatic: 15, nesting: 4, "bumpy-road": 1, function: 80, parameters: 5, conditional: 2 });
  assert.ok(s <= 2.5, `scored ${s}`);
  assert.deepEqual(deductions.map((d) => [d.rule, d.measure, d.limit]), [["cyclomatic", 116, 15]]);
  assert.ok(Math.abs(10 - s - deductions[0].points) < 0.1);
});

test("moving a function down the file leaves its key and score unchanged (#59)", () => {
  const tangled = ["function tangled(a, b, c) {", ...n(7, (i) => `  if (a${i}) x();`), "}"];
  const other = ["function other(a) {", "  return a;", "}"];
  const before = scored({ "src/m.ts": [...tangled, ...other].join("\n") }).tangled;
  const after = scored({ "src/m.ts": [...other, "", "", ...tangled].join("\n") }).tangled;
  assert.equal(after.key, before.key);
  assert.equal(after.score, before.score);
  assert.deepEqual(after.deductions, before.deductions);
  assert.notEqual(after.line, before.line);
});

test("a nested function is scored on its own; its branches are not the outer one's (#59)", () => {
  const src = ["function outer(a) {", "  function inner(b) {", ...n(6, (i) => `    if (b${i}) x();`), "  }", "  return inner(a);", "}"];
  const fns = scored({ "src/n.ts": src.join("\n") });
  assert.equal(fns.outer.measures.complexity, 1);
  assert.equal(fns.outer.score, 10);
  assert.equal(fns.inner.measures.complexity, 7);
  assert.deepEqual(fns.inner.deductions.map((d) => d.rule), ["cyclomatic"]);
});

test("a relaxed limit relaxes the score; per file the minimum and the line-weighted mean (#59)", () => {
  const files = { "src/w.ts": ["function wide(a, b, c) {", "  return a;", "}", "function ok(a) {", ...n(5, (i) => `  x${i}();`), "}"].join("\n") };
  const run = healthOf(files);
  const [file] = run.health.files;
  const wide = file.functions.find((f) => f.key === "wide");
  assert.equal(file.min, wide.score);
  // wide is 3 code lines, ok is 7: the mean leans to ok's 10.
  assert.equal(file.mean, +((wide.score * 3 + 10 * 7) / 10).toFixed(2));
  assert.equal(run.health.mean, file.mean);
  assert.equal(run.health.model, MODEL);
  assert.equal(run.health.limits.parameters, 2);
  const relaxed = healthOf(files, { checks: { complexity: { ...LIMITS, maxParameters: 3 } } }).health;
  assert.equal(relaxed.files[0].min, 10);
});

const BIN = fileURLToPath(new URL("../bin/tidemark.mjs", import.meta.url));
const cli = (args) => spawnSync(process.execPath, [BIN, ...args], { encoding: "utf8" });

test("report-only: the score is in JSON and the text report, and adds no finding, baseline entry or failure (#59)", () => {
  const src = ["function tangled(a, b, c, d, e, f) {", ...n(16, (i) => `  if (a${i}) x();`), "}"].join("\n");
  const root = repo({ "src/t.ts": src, ".tidemark/config.json": { checks: { complexity: { maxParameters: 6, maxComplexity: 16 } } } });
  cli(["baseline", "--root", root]);
  // The one entry is complexity's own finding; the score below 10 adds nothing, and check passes.
  assert.deepEqual(Object.keys(JSON.parse(readFileSync(join(root, ".tidemark/baseline.json"), "utf8")).entries), ["complexity|cyclomatic|src/t.ts|tangled"]);
  assert.equal(cli(["check", "--root", root]).status, 0);
  const out = JSON.parse(cli(["report", "--root", root, "--format", "json"]).stdout);
  assert.deepEqual(out.findings.map((f) => f.check), ["complexity"]);
  assert.equal(out.health.model, MODEL);
  assert.equal(out.health.files[0].functions[0].key, "tangled");
  assert.deepEqual(out.health.files[0].functions[0].deductions.map((d) => d.rule), ["cyclomatic"]);
  assert.match(cli(["report", "--root", root]).stdout, /health \(tidemark\/health@1\)[^\n]*\n\s+7\.8\s+src\/t\.ts:1 tangled\(\)\s+— cyclomatic 17\/16/);
});
