// tidemark mutate (#42): the operators, and a whole run over a throwaway
// repository whose tests run with this Node.
import { test } from "node:test";
import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { readFileSync, readdirSync, statSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { repo } from "./helpers.mjs";
import { fragments, mutantsOf, pinnedLines } from "../src/mutate/operators.mjs";
import { commandFor } from "../src/mutate/mutate.mjs";

const BIN = fileURLToPath(new URL("../bin/tidemark.mjs", import.meta.url));
const run = (args) => spawnSync(process.execPath, [BIN, ...args], { encoding: "utf8" });

test("fragments: a pin's regex unescaped into the text it looks for; its path and message are not looked for", () => {
  assert.deepEqual(fragments('assert.match(src("services/lake.ts"), /await assertAllowed\\(req\\);/)', "services/lake.ts"), ["await assertAllowed(req);"]);
  assert.deepEqual(fragments("assert.match(t, /if \\(live\\) poll\\(\\);\\s*else stop\\(\\);/)", "x"), ["if (live) poll();", "else stop();"]);
  assert.deepEqual(fragments('assert "gate_answer(answer, context)" in (SRC / "server.py").read_text()', "server.py"), ["gate_answer(answer, context)"]);
  assert.deepEqual(fragments('assert re.search(r"^RETRIES = steps\\.MAX - 1$", text)', "x"), ["RETRIES = steps.MAX - 1"]);
});

test("mutantsOf: text-preserving mutants first; nothing wraps a block head or the inside of a string", () => {
  const ops = (line, lang, structure) => mutantsOf(line, lang, structure).map((m) => `${m.op}: ${m.text.trim()}`);
  assert.deepEqual(ops("    await assertAllowed(req);", "js"), ["guard: if (false) await assertAllowed(req);"]);
  assert.deepEqual(ops("    answer = gate(answer, ctx)", "py"), ["guard: if False: answer = gate(answer, ctx)", "discard: gate(answer, ctx)"]);
  assert.deepEqual(ops("  if (n === 0) {", "js"), ["flip ===: if (n !== 0) {"]);
  assert.deepEqual(ops("  x = f(x) + 1", "jl"), ["guard: false && (x = f(x) + 1)", "discard: f(x) + 1"]);
  assert.deepEqual(ops("        ORDER BY at DESC", "py", "                        "), ["flip DESC: ORDER BY at ASC"]);
  assert.deepEqual(ops("  const x = load(", "js"), []);
});

test("pinnedLines: the lines holding the longest fragment that is found at all", () => {
  const lines = ["a();", "  await assertAllowed(req);", "b();", "await assertAllowed(req);"];
  assert.deepEqual(pinnedLines(lines, "assert.match(s, /await assertAllowed\\(req\\);/)", "x"), [1, 3]);
  assert.deepEqual(pinnedLines(lines, "assert.match(s, /nowhere in the file/)", "x"), []);
});

test("commandFor: the first command whose tests match, with {file} relative to its cwd", () => {
  const commands = [
    { tests: ["svc/test/**"], cwd: "svc", run: ["npx", "tsx", "--test", "{file}"], timeout: 60 },
    { tests: ["**/test_*.py"], run: ["pytest", "{file}"] },
  ];
  assert.deepEqual(commandFor("svc/test/a.test.ts", commands), { argv: ["npx", "tsx", "--test", "test/a.test.ts"], cwd: "svc", timeout: 60_000 });
  assert.deepEqual(commandFor("pkg/tests/test_a.py", commands), { argv: ["pytest", "pkg/tests/test_a.py"], cwd: ".", timeout: 300_000 });
  assert.equal(commandFor("other/a.test.ts", commands), null);
});

const GATE = [
  "export async function lookup(req, allowed) {",
  "  await assertAllowed(req, allowed);",
  "  return req.id;",
  "}",
  "async function assertAllowed(req, allowed) {",
  '  if (!allowed) throw new Error("denied");',
  "}",
  "",
].join("\n");

const PIN = 'assert.match(readFileSync(new URL("../src/gate.mjs", import.meta.url), "utf8"), /await assertAllowed\\(req, allowed\\);/);';
const head = 'import { test } from "node:test";\nimport assert from "node:assert/strict";\nimport { readFileSync } from "node:fs";\n';

function snapshot(root) {
  const out = {};
  const walk = (d) => {
    for (const e of readdirSync(d)) {
      const p = join(d, e);
      if (statSync(p).isDirectory()) walk(p); else out[p.slice(root.length)] = readFileSync(p, "utf8");
    }
  };
  walk(root);
  return out;
}

test("mutate: a pin-only test lets the guard survive, a behaviour test kills it; a recorded survivor passes; the checkout is untouched (#42)", () => {
  const root = repo({
    ".tidemark/config.json": { mutate: { commands: [{ tests: ["test/**"], run: [process.execPath, "--test", "{file}"], timeout: 60 }] } },
    "package.json": { type: "module" },
    "src/gate.mjs": GATE,
    "test/pin.test.mjs": `${head}test("the gate is asked", () => { ${PIN} });\n`,
    "test/behaviour.test.mjs": `${head}import { lookup } from "../src/gate.mjs";\ntest("refused", async () => { ${PIN}\n  await assert.rejects(lookup({ id: 1 }, false), /denied/); });\n`,
    "test/red.test.mjs": `${head}test("red", () => { ${PIN}\n  assert.equal(1, 2); });\n`,
  });
  const before = snapshot(root);

  const first = run(["mutate", "--root", root, "--format", "json"]);
  assert.equal(first.status, 1, first.stderr);
  const report = JSON.parse(first.stdout);
  const by = Object.fromEntries(report.mutants.map((m) => [`${m.test}:${m.op}`, m.result]));
  assert.equal(by["test/pin.test.mjs:guard"], "survived");
  assert.equal(by["test/behaviour.test.mjs:guard"], "killed");
  assert.deepEqual(report.skipped.map((s) => s.test), ["test/red.test.mjs"]);
  assert.equal(report.summary.survived, 1);
  assert.deepEqual(snapshot(root), before, "the original checkout is never written");

  assert.equal(run(["mutate", "--root", root, "--record", "--accept-new"]).status, 0);
  const baseline = JSON.parse(readFileSync(join(root, ".tidemark/baseline.json"), "utf8"));
  assert.deepEqual(Object.keys(baseline.entries), ["mutation|survived|test/pin.test.mjs|src/gate.mjs guard await assertAllowed(req, allowed);"]);
  assert.equal(run(["mutate", "--root", root]).status, 0, "a recorded survivor is the mark, not news");

  // `check` neither runs mutation nor drops its entries.
  run(["baseline", "--root", root, "--accept-new"]);
  const after = JSON.parse(readFileSync(join(root, ".tidemark/baseline.json"), "utf8"));
  assert.ok(Object.keys(after.entries).some((k) => k.startsWith("mutation|")), "baseline keeps the mutation entries it did not judge");
  assert.equal(run(["check", "--root", root]).status, 0);
});

test("mutate --plan runs nothing and lists the mutants; a test with no command is skipped, not counted (#42)", () => {
  const root = repo({
    "src/gate.mjs": GATE,
    "test/pin.test.mjs": `${head}test("the gate is asked", () => { ${PIN} });\n`,
  });
  const planned = run(["mutate", "--plan", "--root", root, "--format", "json"]);
  assert.equal(planned.status, 0);
  assert.deepEqual(JSON.parse(planned.stdout).map((m) => `${m.op}:${m.text.trim()}`), ["guard:if (false) await assertAllowed(req, allowed);"]);
  const r = run(["mutate", "--root", root, "--format", "json"]);
  assert.equal(r.status, 0);
  assert.match(JSON.parse(r.stdout).skipped[0].reason, /no command/);
});
