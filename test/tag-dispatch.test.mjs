// tag-dispatch (#44): the same tag branched on across files, graded by spread.
// The planted dispatch, and beside it what looks like it and is not.
import { test } from "node:test";
import assert from "node:assert/strict";
import { findings } from "./helpers.mjs";

const keys = (fs) => fs.map((f) => `${f.file}:${f.severity}:${f.key}=${f.measure}`).sort();

/** `n` files, each with one function branching on `subject` over `values`. */
const spread = (n, subject, values, ext = "ts") => Object.fromEntries(Array.from({ length: n }, (_, i) => [
  `src/m${i}.${ext}`,
  `export function f${i}(x) {\n${values.map((v) => `  if (${subject} === "${v}") return ${i};`).join("\n")}\n  return -1;\n}\n`,
]));

test("tag-dispatch: one tag switched on in 6 files is medium, one finding per file measured by its sites (#44)", () => {
  const fs = findings({
    ...spread(6, "x.kind", ["table", "chart"]),
    "src/guard.ts": 'export const g = (x) => { if (x.kind === "table") return 1; return 0; };\n',
    // Spread as widely as the tag, and still not dispatch: narrowing, and environment names (config-in-code's).
    ...Object.fromEntries([0, 1, 2, 3].map((i) => [`src/narrow${i}.ts`,
      `export const n${i} = (value) => (typeof value === "string" ? 1 : typeof value === "number" ? 2 : 3);\n` +
      `export const e${i} = () => (process.env.mode === "a" ? 1 : process.env.mode === "b" ? 2 : 0);\n`])),
    "test/a.test.ts": 'test("t", () => { if (x.kind === "table") a(); else if (x.kind === "chart") b(); });\n',
  }, "tag-dispatch");
  assert.deepEqual(keys(fs), Array.from({ length: 6 }, (_, i) => `src/m${i}.ts:medium:kind=1`).sort());
  assert.match(fs[0].message, /kind is branched on in 6 places across 6 files \(1 here; chart, table\)/);
});

test("tag-dispatch: a table keyed by the tag is credited, not graded; below the spread nothing is reported", () => {
  const files = {
    ...spread(3, "node.kind", ["a", "b"]),
    "src/registry.ts": "const HANDLERS = { a: () => 1, b: () => 2 };\nexport const run = (node) => HANDLERS[node.kind]();\n",
  };
  const fs = findings(files, "tag-dispatch");
  assert.deepEqual(keys(fs), ["src/m0.ts:low:kind=1", "src/m1.ts:low:kind=1", "src/m2.ts:low:kind=1"]);
  assert.match(fs[0].message, /1 lookup\(s\) by kind already dispatch through a table/);
  assert.deepEqual(findings(spread(2, "node.kind", ["a", "b"]), "tag-dispatch"), [], "two sites are not yet a spread");
  assert.deepEqual(findings({ "src/one.ts": Object.values(spread(5, "n.kind", ["a", "b"])).join("\n") }, "tag-dispatch"), [], "one file is one place to change");
});

test("tag-dispatch: switch, Python match / elif / in (…), and Julia symbols are branch sites", () => {
  const fs = findings({
    "src/a.ts": 'export function a(v) {\n  switch (v.lang) {\n    case "js": return 1;\n    case "py": return 2;\n  }\n}\n',
    "pkg/b.py": 'def b(f):\n    if f.lang == "js":\n        return 1\n    elif f.lang == "py":\n        return 2\n',
    "pkg/c.py": 'def c(f):\n    match f.lang:\n        case "js":\n            return 1\n        case "py":\n            return 2\n',
    "pkg/d.py": 'def d(f):\n    return f.lang in ("js", "py")\n',
    "src/E.jl": 'function e(f)\n  f.lang == :js && return 1\n  f.lang == :py && return 2\nend\n',
    "src/F.jl": 'function g(f)\n  f.lang === :js ? 1 : f.lang === :py ? 2 : 0\nend\n',
  }, "tag-dispatch");
  assert.deepEqual(keys(fs), ["pkg/b.py:medium:lang=1", "pkg/c.py:medium:lang=1", "pkg/d.py:medium:lang=1",
    "src/E.jl:medium:lang=1", "src/F.jl:medium:lang=1", "src/a.ts:medium:lang=1"]);
});

const renamed = (files, prefix) => Object.fromEntries(Object.entries(files).map(([k, v]) => [k.replace("src/m", `src/${prefix}`), v]));

test("tag-dispatch: two discriminators that share a name but not their tags are two findings — one common word does not join them", () => {
  const fs = findings({
    ...spread(3, "e.type", ["click", "keydown"]),
    ...renamed(spread(3, "node.type", ["Identifier", "keydown", "Literal"]), "ast"),
  }, "tag-dispatch");
  assert.deepEqual([...new Set(fs.map((f) => f.key))].sort(), ["type:Identifier", "type:click"]);
});

test("tag-dispatch: grades are settings; a name can be ignored (#44)", () => {
  const files = { ...spread(3, "x.mode", ["a", "b"]) };
  files[".tidemark/config.json"] = { checks: { "tag-dispatch": { grades: { high: { sites: 3, files: 3 } } } } };
  assert.ok(findings(files, "tag-dispatch").every((f) => f.severity === "high"));
  files[".tidemark/config.json"] = { checks: { "tag-dispatch": { ignore: ["mode"] } } };
  assert.deepEqual(findings(files, "tag-dispatch"), []);
});
