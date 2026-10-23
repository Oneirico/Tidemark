// Hollow tests (#41): source pins, dark tests, tautologies, fixed sleeps,
// test-only code. Each rule is planted, and its nearest innocent neighbour
// sits beside it and is not reported.
import { test } from "node:test";
import assert from "node:assert/strict";
import { findings } from "./helpers.mjs";

const keys = (fs) => fs.map((f) => `${f.file}:${f.rule}:${f.key}${f.measure === undefined ? "" : `=${f.measure}`}`).sort();

const GATE = 'export async function lookup(req) {\n  await assertAllowed(req);\n  return find(req.id);\n}\n';

test("source-pins: a test asserting one runtime file's text is a pin, per target, measured by its pins (JS)", () => {
  const fs = findings({
    "src/gate.ts": GATE,
    "src/other.ts": "export const x = 1;\n",
    "test/gate.test.ts": [
      'import { readFileSync } from "node:fs";',
      'const src = readFileSync(new URL("../src/gate.ts", import.meta.url), "utf8");',
      "const body = src.slice(src.indexOf(\"lookup\"));",
      'test("the gate is asked", () => {',
      "  assert.match(body, /await assertAllowed\\(req\\);/);",
      '  assert.ok(src.includes("find(req.id)"));',
      "});",
      'const read = (p) =>',
      '  readFileSync(new URL(`../src/${p}`, import.meta.url), "utf8");',
      'test("through a helper", () => { assert.match(read("other.ts"), /x = 1/); });',
    ].join("\n"),
  }, "source-pins");
  assert.deepEqual(keys(fs), ["test/gate.test.ts:pin:src/gate.ts=2", "test/gate.test.ts:pin:src/other.ts=1"]);
});

test("source-pins: a ban, a walk over every file, a fixture and a parsed AST are not pins (JS)", () => {
  const fs = findings({
    "src/gate.ts": GATE,
    "test/fixtures/bad.ts": "eval(x);\n",
    "test/guard.test.ts": [
      'import { readFileSync, readdirSync } from "node:fs";',
      'const src = readFileSync("src/gate.ts", "utf8");',
      'test("never logs", () => { assert.doesNotMatch(src, /console\\./); assert.ok(!src.includes("eval(")); });',
      'test("no file logs", () => { for (const f of readdirSync("src")) assert.doesNotMatch(readFileSync(`src/${f}`, "utf8"), /console/); });',
      'test("the linter flags the fixture", () => { const text = readFileSync("test/fixtures/bad.ts", "utf8"); assert.match(lint(text), /eval/); });',
      'const ast = ts.createSourceFile("g.ts", readFileSync("src/gate.ts", "utf8"));',
      'test("walks the AST", () => { assert.equal(ast.statements.length, 1); });',
      'test("calls the code", async () => { await assert.rejects(lookup({ id: "x" }), /denied/); });',
    ].join("\n"),
  }, "source-pins");
  assert.deepEqual(keys(fs), []);
});

test("source-pins: a loop over named files pins each; Python reads and Julia reads are pins too", () => {
  const fs = findings({
    "src/a.ts": "export const a = 1;\n",
    "src/b.ts": "export const b = 2;\n",
    "pkg/server.py": "answer = gate_answer(answer, context)\n",
    "src/Solve.jl": "solve(x) = x\n",
    "test/both.test.ts": [
      'const CONTROLS = ["src/a.ts", "src/b.ts"];',
      'test("each says const", () => { for (const p of CONTROLS) assert.match(readFileSync(p, "utf8"), /const/); });',
    ].join("\n"),
    "tests/test_gate.py": [
      'SRC = Path(__file__).parent.parent / "pkg"',
      "def test_gated():",
      '    text = (SRC / "server.py").read_text()',
      '    assert "gate_answer(answer, context)" in text',
      '    assert "print(" not in text',
      "def test_every_file():",
      '    assert all("eval(" not in p.read_text() for p in SRC.rglob("*.py"))',
    ].join("\n"),
    "test/runtests.jl": 'src = read(joinpath(@__DIR__, "..", "src", "Solve.jl"), String)\n@test occursin("solve(x)", src)\n@test !occursin("@eval", src)\n',
  }, "source-pins");
  assert.deepEqual(keys(fs), ["test/both.test.ts:pin:src/a.ts=1", "test/both.test.ts:pin:src/b.ts=1",
    "test/runtests.jl:pin:src/Solve.jl=1", "tests/test_gate.py:pin:pkg/server.py=1"]);
});

const WORKFLOW = "jobs:\n  test:\n    env:\n      DATABASE_URL: postgres://ci\n";

test("dark-tests: tests behind a variable no CI file sets, counted; one CI sets is not reported (Python)", () => {
  const fs = findings({
    ".github/workflows/ci.yml": WORKFLOW,
    "tests/test_versions.py": [
      'ADMIN = os.environ.get("VERSIONS_ADMIN_URL")',
      'pytestmark = pytest.mark.skipif(not ADMIN, reason="needs VERSIONS_ADMIN_URL")',
      "def test_one():\n    assert 1\ndef test_two():\n    assert 2",
    ].join("\n"),
    "tests/test_marks.py": [
      'needs_lake = pytest.mark.skipif(not __import__("test_versions").ADMIN, reason="x")',
      "@needs_lake\ndef test_a():\n    assert 1",
      "@needs_lake\nclass TestLake:\n    def test_x(self):\n        assert 1\n    def test_y(self):\n        assert 1",
      "def test_b():\n    assert 1",
      '@pytest.mark.skipif("READER_URL" not in os.environ, reason="x")\ndef test_c():\n    assert 1',
      'def test_d():\n    if not os.getenv("TOKEN_X"):\n        pytest.skip("no token")\n    assert 1',
    ].join("\n"),
    "tests/test_db.py": 'DB = os.environ.get("DATABASE_URL")\n@pytest.mark.skipif(not DB, reason="db")\ndef test_rows():\n    assert 1\n',
    "tests/test_flag.py": '@pytest.mark.skipif(os.environ.get("FAST"), reason="skipped when SET is not dark")\ndef test_slow():\n    assert 1\n',
  }, "dark-tests");
  assert.deepEqual(keys(fs), [
    "tests/test_marks.py:env-gate:READER_URL=1", "tests/test_marks.py:env-gate:TOKEN_X=1",
    "tests/test_marks.py:env-gate:VERSIONS_ADMIN_URL=3", "tests/test_versions.py:env-gate:VERSIONS_ADMIN_URL=2",
  ]);
});

test("dark-tests: JS skip options, flags built from a variable, and a runner script the repository lists as CI", () => {
  const files = {
    ".github/workflows/ci.yml": WORKFLOW,
    "dev/test-db.mjs": 'process.env.LAKE_URL = await startLake();\n',
    "test/a.test.ts": [
      "const DB = process.env.DATABASE_URL;",
      "const LIVE = process.env.LIVE_URL;",
      'const skipLive = !LIVE && "needs LIVE_URL";',
      'test("db", { skip: !DB && "db" }, () => { assert.ok(1); });',
      'test("live", { skip: skipLive }, () => { assert.ok(1); });',
      'describe("lake", { skip: process.env.LAKE_URL ? false : "lake" }, () => {',
      '  test("one", () => { assert.ok(1); });\n  test("two", () => { assert.ok(1); });',
      "});",
      'test("in CI only", { skip: !process.env.CI }, () => { assert.ok(1); });',
    ].join("\n"),
  };
  assert.deepEqual(keys(findings(files, "dark-tests")), ["test/a.test.ts:env-gate:LAKE_URL=2", "test/a.test.ts:env-gate:LIVE_URL=1"]);
  files[".tidemark/config.json"] = { checks: { "dark-tests": { ci: ["dev/test-db.mjs"] } } };
  assert.deepEqual(keys(findings(files, "dark-tests")), ["test/a.test.ts:env-gate:LIVE_URL=1"]);
});

test("dark-tests: Julia tests inside `if haskey(ENV, …)` (#41)", () => {
  const fs = findings({
    "test/runtests.jl": 'if haskey(ENV, "SOLVER_LICENSE")\n    @test solve(1) == 1\n    @test solve(2) == 2\nend\n@test true_thing()\n',
  }, "dark-tests");
  assert.deepEqual(keys(fs), ["test/runtests.jl:env-gate:SOLVER_LICENSE=2"]);
});

test("test-tautology: self-equal, constant-echo and self-golden — and the checks they resemble are not", () => {
  const fs = findings({
    "test/a.test.ts": [
      'import { MAX_COMPARE, slug } from "../src/a";',
      'test("t", () => {',
      "  assert.equal(slug(d), slug(d));",
      "  assert.equal(MAX_COMPARE, 4);",
      "  expect(cfg.TIMEOUT_MS).toBe(30_000);",
      "  assert.equal(slug(d), slug(e));",
      "  assert.equal(pick(MAX_COMPARE + 1).length, MAX_COMPARE);",
      "  assert.equal(row.totals.USD, \"2\");",
      "});",
      'if (process.env.WRITE_FIXTURES || !existsSync(FIXTURE)) writeFileSync(FIXTURE, render());',
      'if (!existsSync(OUT)) mkdirSync(OUT);',
    ].join("\n"),
    "tests/test_a.py": [
      "def test_t():",
      "    assert reg.SIZE == 29",
      "    assert fingerprint(a) == fingerprint(a)",
      "    assert fingerprint(a) == fingerprint(b)",
      "    if not PIN.exists():",
      "        PIN.write_text(canonical())",
    ].join("\n"),
    "test/runtests.jl": "@test LIMIT == 10\n@test f(x) == f(x)\n@test f(x) == 3\n",
  }, "test-tautology");
  assert.deepEqual(keys(fs), [
    "test/a.test.ts:constant-echo:MAX_COMPARE", "test/a.test.ts:constant-echo:cfg.TIMEOUT_MS", "test/a.test.ts:self-equal:slug(d)",
    "test/a.test.ts:self-golden:FIXTURE", "test/runtests.jl:constant-echo:LIMIT", "test/runtests.jl:self-equal:f(x)",
    "tests/test_a.py:constant-echo:reg.SIZE", "tests/test_a.py:self-equal:fingerprint(a)", "tests/test_a.py:self-golden:PIN",
  ]);
});

test("test-sleeps: fixed waits in every language; a zero yield and runtime code are not (#41)", () => {
  const fs = findings({
    "test/a.test.ts": [
      "afterEach(async () => { await new Promise((r) => setTimeout(r, 150)); });",
      'test("t", async () => { await page.waitForTimeout(900); await new Promise((r) => setTimeout(r, 0)); await once(ee, "done"); });',
    ].join("\n"),
    "tests/test_a.py": "def test_t():\n    time.sleep(0.5)\n    await asyncio.sleep(0)\n",
    "test/runtests.jl": "sleep(2)\n@test done()\n",
    "src/retry.ts": "await new Promise((r) => setTimeout(r, 1000));\n",
  }, "test-sleeps");
  assert.deepEqual(keys(fs), [
    "test/a.test.ts:fixed-sleep:new Promise((r) => setTimeout(r, 150)", "test/a.test.ts:fixed-sleep:waitForTimeout(900)",
    "test/runtests.jl:fixed-sleep:sleep(2)", "tests/test_a.py:fixed-sleep:time.sleep(0.5)",
  ]);
});

test("test-only-code: a runtime module only tests import; entry points, aliases and spread imports are used (#41)", () => {
  const files = {
    "src/lib/themeStore.ts": "export const store = {};\n",
    "src/lib/used.ts": "export const used = 1;\n",
    "src/lib/aliased.ts": "export const aliased = 1;\n",
    "src/lib/spread.ts": "export const a = 1, b = 2;\n",
    "src/app/page.tsx": 'import { used } from "../lib/used";\nimport { aliased } from "@/lib/aliased";\nimport {\n  a,\n  b,\n} from "../lib/spread";\n',
    "src/app/cron.ts": "export const run = () => 1;\n",
    "pkg/worker.py": "def run():\n    pass\n",
    "pkg/cli_tool.py": 'if __name__ == "__main__":\n    run()\n',
    "test/a.test.ts": 'import { store } from "../src/lib/themeStore";\nimport { used } from "../src/lib/used";\nimport { run } from "../src/app/cron";\n',
    "tests/test_worker.py": "from pkg import worker\nfrom pkg.cli_tool import run\n",
  };
  assert.deepEqual(keys(findings(files, "test-only-code")), [
    "pkg/worker.py:test-only:test-only", "src/app/cron.ts:test-only:test-only", "src/lib/themeStore.ts:test-only:test-only",
  ]);
  files[".tidemark/config.json"] = { checks: { "test-only-code": { entries: ["src/app/cron.ts"] } } };
  assert.deepEqual(keys(findings(files, "test-only-code")), ["pkg/worker.py:test-only:test-only", "src/lib/themeStore.ts:test-only:test-only"]);
});
