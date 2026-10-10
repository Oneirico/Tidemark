import { test } from "node:test";
import assert from "node:assert/strict";
import { matchesAny } from "../src/engine/glob.mjs";
import { blankComments } from "../src/engine/comments.mjs";
import { compare, nextBaseline } from "../src/engine/baseline.mjs";
import { repo, findings } from "./helpers.mjs";
import { runChecks } from "../src/engine/run.mjs";
import { loadConfig, ConfigError } from "../src/engine/config.mjs";

test("glob: ** crosses directories, * does not, a bare name matches anywhere", () => {
  assert.ok(matchesAny("a/b/c/x.ts", ["a/**/x.ts"]));
  assert.ok(matchesAny("a/x.ts", ["a/**/x.ts"]));
  assert.ok(!matchesAny("a/b/x.ts", ["a/*.ts"]));
  assert.ok(matchesAny("deep/in/conftest.py", ["conftest.py"]));
  assert.ok(matchesAny("src/x.test.ts", ["*.test.*"]));
});

test("comments: blanked, line count kept, a URL's // survives", () => {
  const js = blankComments(`const u = "http://h"; // note\n/* a\n b */ const x = 1;`, "js");
  assert.equal(js.length, 3);
  assert.match(js[0], /http:\/\/h/);
  assert.doesNotMatch(js[0], /note/);
  assert.equal(js[1].trim(), "");
  assert.match(js[2], /const x = 1/);
  const py = blankComments(`"""doc http://localhost"""\nx = 1  # http://localhost\ns = """kept"""`, "py");
  assert.equal(py[0].trim(), "");
  assert.doesNotMatch(py[1], /localhost/);
  assert.match(py[2], /kept/);
  const jl = blankComments(`#= block\nstill =# y = 2\nz = 3 # c`, "jl");
  assert.equal(jl[0].trim(), "");
  assert.match(jl[1], /y = 2/);
  assert.doesNotMatch(jl[2], /# c/);
});

const f = (check, rule, file, key, extra = {}) => ({ check, rule, file, key, ...extra });

test("baseline: inherited findings pass, a new one fails, a second copy of a known one fails", () => {
  const before = [f("c", "r", "a.ts", "k")];
  const base = new Map(Object.entries(nextBaseline(before, null).entries));
  assert.equal(compare(before, base).fresh.length, 0);
  assert.equal(compare([...before, f("c", "r", "b.ts", "k")], base).fresh.length, 1);
  assert.equal(compare([...before, f("c", "r", "a.ts", "k")], base).fresh.length, 1);
});

test("baseline: a measured finding that grew fails; one that shrank lowers the mark", () => {
  const base = new Map(Object.entries(nextBaseline([f("size", "file", "a.py", "file", { measure: 500 })], null).entries));
  assert.equal(compare([f("size", "file", "a.py", "file", { measure: 501 })], base).fresh.length, 1);
  const smaller = [f("size", "file", "a.py", "file", { measure: 450 })];
  const { fresh, shrunk } = compare(smaller, base);
  assert.equal(fresh.length, 0);
  assert.equal(shrunk.length, 1);
  assert.equal(nextBaseline(smaller, base).entries["size|file|a.py|file"].m, 450);
});

test("baseline: rewriting only shrinks unless new debt is accepted explicitly", () => {
  const base = new Map(Object.entries(nextBaseline([f("c", "r", "a.ts", "k")], null).entries));
  const now = [f("c", "r", "a.ts", "k"), f("c", "r", "new.ts", "k")];
  assert.deepEqual(Object.keys(nextBaseline(now, base).entries), ["c|r|a.ts|k"]);
  assert.equal(Object.keys(nextBaseline(now, base, { acceptNew: true }).entries).length, 2);
  assert.deepEqual(nextBaseline([], base).entries, {});
});

test("waivers: a reasoned `tidemark: allow` waives its check; a bare one is itself a finding", () => {
  const root = repo({
    "a.ts": [
      'const a = process.env.API_URL ?? "http://localhost:1"; // tidemark: allow config-in-code local-only CLI',
      "// tidemark: allow config-in-code",
      'const b = process.env.B_URL ?? "http://localhost:2";',
    ].join("\n"),
  });
  const { findings: fs, waived } = runChecks(root, { only: ["config-in-code"] });
  assert.equal(waived, 1);
  assert.deepEqual(fs.map((x) => `${x.check}/${x.rule}`).sort(), ["config-in-code/env-default", "waivers/no-reason"]);
});

test("tooling paths drop one severity; tests are not config", () => {
  const fs = findings({
    "src/a.ts": 'export const k = "https://api.acme.io";',
    "dev/b.ts": 'export const k = "http://127.0.0.1:9";',
    "src/a.test.ts": 'const k = "http://127.0.0.1:9";',
    ".tidemark/config.json": { ownDomains: ["acme.io"] },
  }, "config-in-code");
  assert.deepEqual(fs.map((x) => `${x.file}:${x.severity}`).sort(), ["dev/b.ts:low", "src/a.ts:high"]);
});

test("config: unknown keys are refused; lists extend the defaults unless told not to", () => {
  assert.throws(() => loadConfig(repo({ ".tidemark/config.json": { checkz: {} } })), ConfigError);
  const c = loadConfig(repo({ ".tidemark/config.json": { exclude: ["gen/**"] } }));
  assert.ok(c.exclude.includes("gen/**") && c.exclude.includes("docs/**"));
  const r = loadConfig(repo({ ".tidemark/config.json": { exclude: ["!defaults", "gen/**"] } }));
  assert.deepEqual(r.exclude, ["gen/**"]);
});

test("a check switched off in config does not run; `exclude` narrows one check", () => {
  const files = { "src/a.py": "try:\n    x()\nexcept Exception:\n    pass\n" };
  assert.equal(findings({ ...files, ".tidemark/config.json": { checks: { "error-handling": false } } }, "error-handling").length, 0);
  assert.equal(findings({ ...files, ".tidemark/config.json": { checks: { "error-handling": { exclude: ["src/**"] } } } }, "error-handling").length, 0);
  assert.equal(findings(files, "error-handling").length, 1);
});
