// The CLI end to end, as a CI job runs it: exit codes are the contract.
import { test } from "node:test";
import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { repo } from "./helpers.mjs";

const BIN = fileURLToPath(new URL("../bin/tidemark.mjs", import.meta.url));
const run = (args) => spawnSync(process.execPath, [BIN, ...args], { encoding: "utf8" });

test("adoption: check fails on today's debt, baseline records it, check then passes", () => {
  const root = repo({ "src/a.ts": 'const u = process.env.U ?? "http://localhost:1";\n' });
  assert.equal(run(["check", "--root", root]).status, 1);
  assert.equal(run(["baseline", "--root", root]).status, 0);
  assert.equal(run(["check", "--root", root]).status, 0);
});

test("a new finding after the baseline fails, and is the only one shown", () => {
  const root = repo({ "src/a.ts": 'const u = process.env.U ?? "http://localhost:1";\n' });
  run(["baseline", "--root", root]);
  writeFileSync(join(root, "src/b.ts"), 'const v = process.env.V ?? "http://localhost:2";\n');
  const r = run(["check", "--root", root]);
  assert.equal(r.status, 1);
  assert.match(r.stdout, /src\/b\.ts:1/);
  assert.doesNotMatch(r.stdout, /src\/a\.ts/);
});

test("baseline does not record new debt unless --accept-new, and says so", () => {
  const root = repo({ "a.py": "x = 1\n" });
  run(["baseline", "--root", root]);
  writeFileSync(join(root, "a.py"), "x = 1  # noqa\n");
  assert.match(run(["baseline", "--root", root]).stdout, /NOT recorded/);
  assert.equal(run(["check", "--root", root]).status, 1);
  run(["baseline", "--root", root, "--accept-new"]);
  assert.equal(run(["check", "--root", root]).status, 0);
});

test("report never fails; sarif is SARIF 2.1.0 with new results marked", () => {
  const root = repo({ "a.ts": "// @ts-ignore\nconst x = 1;\n" });
  assert.equal(run(["report", "--root", root]).status, 0);
  const out = join(root, "out.sarif");
  run(["check", "--root", root, "--format", "sarif", "--output", out]);
  const sarif = JSON.parse(readFileSync(out, "utf8"));
  assert.equal(sarif.version, "2.1.0");
  const [result] = sarif.runs[0].results;
  assert.equal(result.ruleId, "escape-hatches/ts-ignore");
  assert.equal(result.baselineState, "new");
  assert.equal(result.locations[0].physicalLocation.region.startLine, 1);
});

test("usage and config errors exit 2", () => {
  assert.equal(run(["nonsense"]).status, 2);
  assert.equal(run(["check", "--format", "xml"]).status, 2);
  const root = repo({ ".tidemark/config.json": "{ not json" });
  assert.equal(run(["check", "--root", root]).status, 2);
});

test("checks lists every check with the practice it serves", () => {
  const r = run(["checks"]);
  assert.equal(r.status, 0);
  for (const id of ["config-in-code", "env", "escape-hatches", "size", "error-handling", "layers"]) assert.match(r.stdout, new RegExp(`^${id}\\b`, "m"));
});

test("a run limited with --only leaves the other checks' baseline entries alone", () => {
  const root = repo({ "a.py": "x = 1  # noqa\ntry:\n    a()\nexcept Exception:\n    pass\n" });
  run(["baseline", "--root", root]);
  run(["baseline", "--root", root, "--only", "escape-hatches"]);
  const entries = Object.keys(JSON.parse(readFileSync(join(root, ".tidemark/baseline.json"), "utf8")).entries);
  assert.ok(entries.some((k) => k.startsWith("error-handling|")));
  assert.equal(run(["check", "--root", root]).status, 0);
});
