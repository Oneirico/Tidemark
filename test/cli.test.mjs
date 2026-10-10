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

test("waiver rate per rule: in the JSON, and a warning when a rule looks wrong (#11)", () => {
  const lines = [];
  for (let i = 0; i < 10; i++) {
    const allow = i < 6 ? "  # tidemark: allow escape-hatches vendored code keeps its suppressions" : "";
    lines.push(`x${i} = 1  # noqa: E501${allow}`);
  }
  const root = repo({ "a.py": lines.join("\n") + "\n" });
  const json = JSON.parse(run(["report", "--root", root, "--format", "json"]).stdout);
  assert.deepEqual(json.rules["escape-hatches/noqa"], { findings: 4, waived: 6, waiverRate: 0.6 });
  assert.equal(json.waived, 6);
  assert.match(run(["report", "--root", root]).stdout, /escape-hatches\/noqa: 60 % waived \(6 of 10\) — this rule may be wrong/);
});

test("config: a misspelt setting at any depth is refused with its path (#13)", () => {
  const root = repo({ ".tidemark/config.json": { checks: { size: { maxFileLine: 300 } } } });
  const r = run(["check", "--root", root]);
  assert.equal(r.status, 2);
  assert.match(r.stderr, /checks\.size\.maxFileLine: unknown setting/);
  const bad = repo({ ".tidemark/config.json": { checks: { layers: { rules: [{ files: ["a/**"], forbid: ["x"], match: "nope" }] } } } });
  assert.match(run(["check", "--root", bad]).stderr, /checks\.layers\.rules\[0\]\.match: must be one of/);
});

test("the checked-in JSON Schema matches what the checks declare (#13)", () => {
  const printed = run(["schema"]).stdout;
  const committed = readFileSync(new URL("../schema/config.schema.json", import.meta.url), "utf8");
  assert.equal(printed, committed, "schema/config.schema.json is stale — run `node bin/tidemark.mjs schema > schema/config.schema.json`");
});

test("init writes a config naming every check and a baseline; check then passes (#8)", () => {
  const root = repo({
    "src/a.ts": 'const app = "https://app.acme.io"; const auth = "https://auth.acme.io"; const u = process.env.U ?? "http://localhost:1";\n',
  });
  const r = run(["init", "--root", root]);
  assert.equal(r.status, 0);
  assert.match(r.stdout, /look like your own domains.*acme\.io/);
  const config = JSON.parse(readFileSync(join(root, ".tidemark/config.json"), "utf8"));
  assert.deepEqual(config.ownDomains, []);
  assert.deepEqual(Object.keys(config.checks), ["config-in-code", "env", "escape-hatches", "size", "error-handling", "layers", "calls", "cycles", "hidden-unicode", "test-count", "test-assertions", "stubs"]);
  assert.equal(run(["check", "--root", root]).status, 0);
});

test("init refuses to overwrite a config without --force, and writes nothing (#8)", () => {
  const root = repo({ ".tidemark/config.json": { ownDomains: ["keep.me"] } });
  assert.equal(run(["init", "--root", root]).status, 2);
  assert.deepEqual(JSON.parse(readFileSync(join(root, ".tidemark/config.json"), "utf8")).ownDomains, ["keep.me"]);
  assert.equal(run(["init", "--root", root, "--force", "--own-domain", "acme.io"]).status, 0);
  assert.deepEqual(JSON.parse(readFileSync(join(root, ".tidemark/config.json"), "utf8")).ownDomains, ["acme.io"]);
});

test("a test file whose count falls fails the gate until accepted; a rise raises the floor (#18)", () => {
  const root = repo({ "test/a.test.mjs": 'test("one", () => {});\ntest("two", () => {});\n' });
  run(["baseline", "--root", root]);
  writeFileSync(join(root, "test/a.test.mjs"), 'test("one", () => {});\n');
  const r = run(["check", "--root", root]);
  assert.equal(r.status, 1);
  assert.match(r.stdout, /test\/a\.test\.mjs.*fell from 2 to 1/);
  assert.match(run(["baseline", "--root", root]).stdout, /NOT lowered/);
  assert.equal(run(["check", "--root", root]).status, 1);
  run(["baseline", "--root", root, "--accept-new"]);
  assert.equal(run(["check", "--root", root]).status, 0);
  writeFileSync(join(root, "test/a.test.mjs"), 'test("one", () => {});\ntest("2", () => {});\ntest("3", () => {});\n');
  run(["baseline", "--root", root]);
  assert.equal(JSON.parse(readFileSync(join(root, ".tidemark/baseline.json"), "utf8")).floors["test-count|test/a.test.mjs|tests"], 3);
});

test("a hidden bidi character is not recorded by --accept-new; a reasoned waiver clears it (#19)", () => {
  const root = repo({ "a.ts": "const a = 1;\n" });
  run(["baseline", "--root", root]);
  writeFileSync(join(root, "a.ts"), "const a = 1; // \u202E\n");
  run(["baseline", "--root", root, "--accept-new"]);
  assert.equal(run(["check", "--root", root]).status, 1);
  writeFileSync(join(root, "a.ts"), "// tidemark: allow hidden-unicode a test vector for the bidi rule itself\nconst a = 1; // \u202E\n");
  assert.equal(run(["check", "--root", root]).status, 0);
});
