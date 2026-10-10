// Any tool's SARIF, ratcheted (#23); secret scanners not accepted wholesale (#25).
import { test } from "node:test";
import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { repo } from "./helpers.mjs";

const BIN = fileURLToPath(new URL("../bin/tidemark.mjs", import.meta.url));
const run = (args) => spawnSync(process.execPath, [BIN, ...args], { encoding: "utf8" });

const result = (ruleId, uri, line, extra = {}) => ({
  ruleId, level: "warning", message: { text: `${ruleId} here` },
  locations: [{ physicalLocation: { artifactLocation: { uri }, region: { startLine: line } } }], ...extra,
});
const log = (driver, results, rules = []) => ({ version: "2.1.0", runs: [{ tool: { driver: { name: driver, rules } }, results }] });

function withLog(root, name, doc) {
  const path = join(root, name);
  writeFileSync(path, JSON.stringify(doc));
  return path;
}

test("an imported tool's findings ratchet: baselined pass, a new one fails, a run without the import keeps its entries (#23)", () => {
  const root = repo({ "src/a.py": "eval(x)\nexec(y)\n" });
  const one = withLog(root, "one.sarif", log("Semgrep OSS", [result("python.eval", "src/a.py", 1, { partialFingerprints: { matchBasedId: "abc" } })]));
  assert.equal(run(["check", "--root", root, "--import", one]).status, 1);
  run(["baseline", "--root", root, "--import", one]);
  assert.equal(run(["check", "--root", root, "--import", one]).status, 0);
  assert.equal(run(["check", "--root", root]).status, 0, "a run that does not import semgrep is not judged on it");
  assert.ok(Object.keys(JSON.parse(readFileSync(join(root, ".tidemark/baseline.json"), "utf8")).entries).some((k) => k.startsWith("sarif:semgrep-oss|")));
  const two = withLog(root, "two.sarif", log("Semgrep OSS", [
    result("python.eval", "src/a.py", 1, { partialFingerprints: { matchBasedId: "abc" } }),
    result("python.exec", "src/a.py", 2),
  ]));
  const r = run(["check", "--root", root, "--import", two]);
  assert.equal(r.status, 1);
  assert.match(r.stdout, /sarif:semgrep-oss[\s\S]*python\.exec[\s\S]*src\/a\.py:2/);
});

test("without fingerprints the key is the flagged source line, so moving it is not new (#23)", () => {
  const root = repo({ "a.py": "x = 1\neval(x)\n" });
  run(["baseline", "--root", root, "--import", withLog(root, "a.sarif", log("bandit", [result("B307", "a.py", 2)]))]);
  writeFileSync(join(root, "a.py"), "x = 1\n\n\neval(x)\n");
  assert.equal(run(["check", "--root", root, "--import", withLog(root, "b.sarif", log("bandit", [result("B307", "a.py", 4)]))]).status, 0);
});

test("severity: security-severity first, then level; config overrides and excludes (#23)", () => {
  const root = repo({
    ".tidemark/config.json": { sarif: { "osv-scanner": { severity: { "GHSA-low": "low" }, exclude: ["vendor/**"] } } },
    "package-lock.json": "{}\n",
  });
  const doc = log("osv-scanner", [
    result("GHSA-crit", "package-lock.json", 1), result("GHSA-low", "package-lock.json", 1), result("GHSA-v", "vendor/x/package-lock.json", 1),
  ], [{ id: "GHSA-crit", properties: { "security-severity": "9.8" } }]);
  const json = JSON.parse(run(["report", "--root", root, "--import", withLog(root, "osv.sarif", doc), "--format", "json"]).stdout);
  assert.deepEqual(json.findings.map((f) => `${f.rule}:${f.severity}`).sort(), ["GHSA-crit:high", "GHSA-low:low"]);
});

test("a secret scanner's findings are not recorded by --accept-new; a reasoned waiver clears one (#25)", () => {
  const root = repo({ "a.ts": "const k = 1;\n" });
  run(["baseline", "--root", root]);
  writeFileSync(join(root, "a.ts"), 'const k = "AKIA0000000000000000";\n');
  const leak = withLog(root, "gl.sarif", log("gitleaks", [result("aws-access-token", "a.ts", 1)]));
  run(["baseline", "--root", root, "--import", leak, "--accept-new"]);
  assert.equal(run(["check", "--root", root, "--import", leak]).status, 1);
  writeFileSync(join(root, "a.ts"), '// tidemark: allow sarif:gitleaks documented AWS example key, not a credential\nconst k = "AKIA0000000000000000";\n');
  const moved = withLog(root, "gl2.sarif", log("gitleaks", [result("aws-access-token", "a.ts", 2)]));
  assert.equal(run(["check", "--root", root, "--import", moved]).status, 0);
});

test("Tidemark's own SARIF round-trips: imported, it yields the same keys (#23)", () => {
  const root = repo({ "a.ts": "// @ts-ignore\nconst a = 1;\n" });
  const out = join(root, "self.sarif");
  run(["report", "--root", root, "--format", "sarif", "--output", out]);
  const json = JSON.parse(run(["report", "--root", root, "--import", out, "--only", "none", "--format", "json"]).stdout);
  const imported = json.findings.filter((f) => f.check === "sarif:tidemark");
  assert.deepEqual(imported.map((f) => f.key), ["escape-hatches|ts-ignore|a.ts|ts-ignore"]);
});

test("an unreadable or non-SARIF import exits 2, naming the file (#23)", () => {
  const root = repo({ "a.ts": "const a = 1;\n" });
  const bad = withLog(root, "bad.sarif", { version: "1.0" });
  const r = run(["check", "--root", root, "--import", bad]);
  assert.equal(r.status, 2);
  assert.match(r.stderr, /bad\.sarif: not a SARIF 2\.1\.0 log/);
});

test("Tidemark's Semgrep pack keeps one rule id wherever it ran from; tooling paths drop a severity except secrets", () => {
  const root = repo({ "src/a.ts": "x\n", "dev/b.ts": "y\n" });
  const doc = log("Semgrep OSS", [
    result("home.ci.work.rules.semgrep.tidemark.ssrf-user-url-js", "src/a.ts", 1),
    result("tmp.x.tidemark.ssrf-user-url-js", "dev/b.ts", 1),
  ], [{ id: "home.ci.work.rules.semgrep.tidemark.ssrf-user-url-js", properties: { "security-severity": "8.1" } }]);
  const json = JSON.parse(run(["report", "--root", root, "--import", withLog(root, "s.sarif", doc), "--only", "none", "--format", "json"]).stdout);
  assert.deepEqual(json.findings.map((f) => `${f.file}:${f.rule}:${f.severity}`), [
    "src/a.ts:tidemark.ssrf-user-url-js:high", "dev/b.ts:tidemark.ssrf-user-url-js:medium",
  ]);
  const leak = log("gitleaks", [result("generic-api-key", "dev/b.ts", 1)]);
  const j2 = JSON.parse(run(["report", "--root", root, "--import", withLog(root, "g.sarif", leak), "--only", "none", "--format", "json"]).stdout);
  assert.equal(j2.findings[0].severity, "medium", "a secret in a dev script keeps its severity");
});

test("an OpenSSF Scorecard log imports: one finding per failing check, keyed stably (#27)", () => {
  const root = repo({ ".github/workflows/ci.yml": "permissions: write-all\n" });
  const doc = { version: "2.1.0", runs: [{ tool: { driver: { name: "Scorecard", rules: [
    { id: "TokenPermissionsID", defaultConfiguration: { level: "error" }, properties: { "security-severity": "7.5" } },
    { id: "PinnedDependenciesID", defaultConfiguration: { level: "warning" } },
  ] } }, results: [
    { ruleId: "TokenPermissionsID", message: { text: "score is 0: topLevel 'write-all' permission" },
      locations: [{ physicalLocation: { artifactLocation: { uri: ".github/workflows/ci.yml" }, region: { startLine: 1 } } }] },
    { ruleId: "PinnedDependenciesID", message: { text: "score is 3: dependency not pinned by hash" },
      locations: [{ physicalLocation: { artifactLocation: { uri: "no file associated with this alert" } } }] },
  ] }] };
  const json = JSON.parse(run(["report", "--root", root, "--import", withLog(root, "sc.sarif", doc), "--only", "none", "--format", "json"]).stdout);
  assert.deepEqual(json.findings.map((f) => `${f.check}:${f.rule}:${f.severity}`), [
    "sarif:scorecard:TokenPermissionsID:high", "sarif:scorecard:PinnedDependenciesID:medium",
  ]);
});
