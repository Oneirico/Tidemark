// Cycles, function length, test assertions, stubs (#20, #21, #22, #16).
import { test } from "node:test";
import assert from "node:assert/strict";
import { findings } from "./helpers.mjs";
import { scanSource } from "../src/engine/comments.mjs";
import jsFunctions from "../src/lang/javascript-functions.mjs";
import juliaFunctions from "../src/lang/julia-functions.mjs";

const fnsOf = (src, lang) => {
  const v = scanSource(src, lang);
  return (lang === "js" ? jsFunctions : juliaFunctions)(v.code, v.structure).map((f) => `${f.name}:${f.lines}`);
};

test("cycles: a 3-file loop is one finding naming all three; type-only and lazy imports are not edges (#20)", () => {
  const fs = findings({
    "src/a.ts": 'import { b } from "./b";\n',
    "src/b.ts": 'import { c } from "./c";\n',
    "src/c.ts": 'import { a } from "./a";\n',
    "src/d.ts": 'import type { E } from "./e";\n',
    "src/e.ts": 'import { d } from "./d";\nconst lazy = () => import("./f");\n',
    "src/f.ts": 'import { e } from "./e";\n',
  }, "cycles");
  assert.deepEqual(fs.map((f) => f.key), ["src/a,src/b,src/c"]);
});

test("cycles: Python module-level imports form edges; function-local imports break the cycle (#20)", () => {
  const files = {
    ".tidemark/config.json": { checks: { cycles: { pythonRoots: ["src"] } } },
    "src/pkg/a.py": "from pkg.b import x\n",
    "src/pkg/b.py": "from .a import y\n",
    "src/pkg/c.py": "from pkg.d import z\n",
    "src/pkg/d.py": "def f():\n    from pkg.c import w\n",
  };
  assert.deepEqual(findings(files, "cycles").map((f) => f.key), ["src/pkg/a,src/pkg/b"]);
});

test("function length: JS bodies by braces — not if/for blocks or object literals (#21)", () => {
  const src = [
    "export async function load(a: string): Promise<X> {", "  if (a) {", "    return 1;", "  }",
    "  const f = (x) => {", "    return x;", "  };", "  for (const x of y) {", "  }", "}",
    "class A {", "  method(b) {", "    return b;", "  }", "}", "const obj = { a: 1, b: { c: 2 } };",
  ].join("\n");
  assert.deepEqual(fnsOf(src, "js"), ["load:10", "f:3", "method:3"]);
});

test("function length: Julia bodies to their own end — not x[end] or a comprehension's if (#21)", () => {
  const src = "function solve(x)\n  y = x[end]\n  for i in 1:3\n    z = [k for k in 1:i if k > 1]\n  end\n  map(xs) do x\n    x\n  end\nend\nf(x) = x\n";
  assert.deepEqual(fnsOf(src, "jl"), ["solve:9"]);
});

test("size: a long TS function is a measured finding with its name (#21)", () => {
  const body = Array.from({ length: 5 }, (_, i) => `  const v${i} = ${i};`).join("\n");
  const fs = findings({
    "src/a.ts": `export function big() {\n${body}\n}\nexport const small = () => {\n  return 1;\n};\n`,
    ".tidemark/config.json": { checks: { size: { maxFunctionLines: 4 } } },
  }, "size");
  assert.deepEqual(fs.map((f) => `${f.rule}:${f.key}:${f.measure}`), ["function:big:7"]);
});

test("test-assertions: none is medium, trivial is low, a helper named in config counts (#22)", () => {
  const fs = findings({
    ".tidemark/config.json": { checks: { "test-assertions": { assertions: ["expectSnapshot"] } } },
    "a.test.ts": [
      'it("calls only", () => { run(); });',
      'it("trivially", () => { const x = make(); expect(x).toBeDefined(); });',
      'it("really", () => { expect(add(1, 2)).toBe(3); });',
      'test("through a helper", () => { expectSnapshot(render()); });',
      'it.todo("later");',
    ].join("\n"),
    "test_a.py": "def test_nothing():\n    run()\n\ndef test_true():\n    assert True\n\ndef test_real():\n    assert add(1, 2) == 3\n",
  }, "test-assertions");
  assert.deepEqual(fs.map((f) => `${f.file}:${f.key}:${f.rule}`).sort(), [
    "a.test.ts:calls only:none", "a.test.ts:trivially:trivial", "test_a.py:test_nothing:none", "test_a.py:test_true:trivial",
  ]);
});

test("stubs: markers, not-implemented and empty bodies in runtime code; abstract methods and tests are not (#16)", () => {
  const fs = findings({
    "src/a.py": [
      "# TODO: check the auth token here", "x = 1  # FIXME later", "s = 'a TODO in a string'",
      "def todo():", "    raise NotImplementedError", "", "class Base:", "    @abstractmethod",
      "    def run(self):", "        raise NotImplementedError", "", "def empty():", "    pass",
      "def proto(self) -> int: ...", "# prose that mentions a TODO is not one",
    ].join("\n"),
    "src/b.ts": 'export function f() {\n  throw new Error("not implemented");\n}\n',
    "test/a.test.ts": "// TODO: more cases\n",
  }, "stubs");
  assert.deepEqual(fs.map((f) => `${f.file}:${f.line}:${f.rule}:${f.severity}`).sort(), [
    "src/a.py:1:marker:medium", "src/a.py:12:empty-body:low", "src/a.py:2:marker:low", "src/a.py:5:not-implemented:medium",
    "src/b.ts:2:not-implemented:medium",
  ].sort());
});

test("test-assertions: a local helper that asserts — or calls one that does — counts as an assertion (#22)", () => {
  const fs = findings({
    "a.test.mjs": [
      "const refused = async (input, re) => {", "  await assert.rejects(run(input), re);", "};",
      "function refusedTwice(a) { refused(a, /x/); refused(a, /y/); }",
      "function setup() { return make(); }",
      'test("via helper", async () => { await refused({}, /no/); });',
      'test("via helper of helper", () => { refusedTwice({}); });',
      'test("via a helper that asserts nothing", () => { setup(); });',
    ].join("\n"),
  }, "test-assertions");
  assert.deepEqual(fs.map((f) => `${f.key}:${f.rule}`), ["via a helper that asserts nothing:none"]);
});
