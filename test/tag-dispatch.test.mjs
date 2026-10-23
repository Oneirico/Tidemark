// tag-dispatch (#44): one vocabulary of tags switched on across files, graded
// by spread. The planted dispatch, and beside it what looks like it and is not.
import { test } from "node:test";
import assert from "node:assert/strict";
import { findings } from "./helpers.mjs";

const keys = (fs) => fs.map((f) => `${f.file}:${f.severity}:${f.key}=${f.measure}`).sort();
const CHAIN = ["copy", "fork", "snapshot"];

/** `n` files, each with one function branching on `subject` over `values`. */
const spread = (n, subject, values, prefix = "m") => Object.fromEntries(Array.from({ length: n }, (_, i) => [
  `src/${prefix}${i}.ts`,
  `export function f${i}(x) {\n${values.map((v) => `  if (${subject} === "${v}") return ${i};`).join("\n")}\n  return -1;\n}\n`,
]));

test("tag-dispatch: one vocabulary switched on in 6 files is medium, one finding per file measured by its sites (#44)", () => {
  const fs = findings({
    ...spread(6, "x.kind", CHAIN),
    "src/guard.ts": 'export const g = (x) => { if (x.kind === "copy") return 1; return 0; };\n',
    // Spread as widely, and still not dispatch: narrowing, environment names (config-in-code's), and two-armed flags.
    ...Object.fromEntries([0, 1, 2, 3].map((i) => [`src/narrow${i}.ts`,
      `export const n${i} = (value) => (typeof value === "string" ? 1 : typeof value === "number" ? 2 : typeof value === "boolean" ? 3 : 0);\n` +
      `export const e${i} = () => (process.env.mode === "a" ? 1 : process.env.mode === "b" ? 2 : process.env.mode === "c" ? 3 : 0);\n` +
      `export const t${i} = (r) => (r.status === "on" ? 1 : r.status === "off" ? 2 : 0);\n`])),
    "test/a.test.ts": 'test("t", () => { if (x.kind === "copy") a(); else if (x.kind === "fork") b(); else if (x.kind === "snapshot") c(); });\n',
  }, "tag-dispatch");
  assert.deepEqual(keys(fs), Array.from({ length: 6 }, (_, i) => `src/m${i}.ts:medium:copy|fork|snapshot=1`).sort());
  assert.match(fs[0].message, /\{copy, fork, snapshot\} is dispatched on in 6 places across 6 files \(1 here; by kind\)/);
});

test("tag-dispatch: a vocabulary is its tags, not its subject's name — `kind`, `start` and a destructured `kind` are one", () => {
  const fs = findings({
    ...spread(1, "x.kind", CHAIN, "a"), ...spread(1, "start", CHAIN, "b"), ...spread(1, "kind", ["copy", "fork", "pin_fork"], "c"),
    ...spread(3, "node.kind", ["Identifier", "Literal", "Call"], "ast"),
    // One word in common ("copy") does not make a git verb a chain start.
    ...spread(3, "verb", ["copy", "merge", "rebase"], "git"),
  }, "tag-dispatch");
  assert.deepEqual([...new Set(fs.map((f) => f.key))].sort(), ["Call|Identifier|Literal", "copy|fork|snapshot", "copy|merge|rebase"]);
  assert.match(fs.find((f) => f.key === "copy|fork|snapshot").message, /by kind, start/);
});

test("tag-dispatch: a two-armed ladder with an else counts inside a vocabulary others establish, never on its own", () => {
  const two = (i) => [`src/two${i}.ts`, `export const g${i} = (f) => (f.lang === "js" ? 1 : f.lang === "py" ? 2 : 3);\n`];
  assert.deepEqual(findings(Object.fromEntries([0, 1, 2, 3].map(two)), "tag-dispatch"), [], "two arms alone are a flag, not a vocabulary");
  const fs = findings({ ...Object.fromEntries([0, 1].map(two)), ...spread(1, "file.lang", ["js", "py", "jl"], "three") }, "tag-dispatch");
  assert.deepEqual(keys(fs), ["src/three0.ts:low:jl|js|py=1", "src/two0.ts:low:jl|js|py=1", "src/two1.ts:low:jl|js|py=1"]);
});

test("tag-dispatch: per-member tables in several files are sites; one table is the registry, credited; a record is not a table", () => {
  const table = (name) => `export const ${name} = { copy: "Copy", fork: "Fork", snapshot: "Snapshot" };\n`;
  // Two tables in one file are counted once: rows of one matrix are one table.
  const scattered = findings({ ...spread(1, "x.kind", CHAIN), "src/labels.ts": table("LABEL") + table("TITLE"), "src/icons.ts": table("ICON") }, "tag-dispatch");
  assert.deepEqual(keys(scattered), ["src/icons.ts:low:copy|fork|snapshot=1", "src/labels.ts:low:copy|fork|snapshot=1", "src/m0.ts:low:copy|fork|snapshot=1"]);
  assert.match(scattered[0].message, /2 of them per-member tables/);

  const registry = findings({ ...spread(3, "x.kind", CHAIN), "src/registry.ts": table("HANDLERS") }, "tag-dispatch");
  assert.deepEqual(keys(registry), ["src/m0.ts:low:copy|fork|snapshot=1", "src/m1.ts:low:copy|fork|snapshot=1", "src/m2.ts:low:copy|fork|snapshot=1"]);
  assert.match(registry[0].message, /the table at src\/registry\.ts:1 already holds it/);

  const records = findings({
    ...spread(1, "x.kind", CHAIN),
    "src/r1.ts": "export const r = (a) => ({ copy: a.copy, fork: make(a), snapshot: a.snap });\n",
    "src/r2.ts": "export const s = (b) => ({ copy: b.copy, fork: other(b), snapshot: b.snap });\n",
  }, "tag-dispatch");
  assert.deepEqual(records, [], "values of every kind are a record's fields, not what each member maps to");

  // A wide table shares three keys with each of two vocabularies; it must not make them one.
  const wide = `export const ENTITY = { ${["copy", "fork", "snapshot", "eq", "gt", "lt", "a", "b", "c", "d", "e", "f"].map((k) => `${k}: "${k}"`).join(", ")} };\n`;
  const bridged = findings({ ...spread(3, "x.kind", CHAIN), ...spread(3, "op", ["eq", "gt", "lt"], "op"), "src/entity.ts": wide }, "tag-dispatch");
  assert.deepEqual([...new Set(bridged.map((f) => f.key))].sort(), ["copy|fork|snapshot", "eq|gt|lt"]);

  const tablesOnly = findings({ "src/t1.ts": table("A"), "src/t2.ts": table("B"), "src/t3.ts": table("C") }, "tag-dispatch");
  assert.deepEqual(tablesOnly, [], "a vocabulary nobody branches on is a family of records — data, not dispatch");
});

test("tag-dispatch: switch, Python match / elif / in (…), includes(…) and Julia symbols are branch sites", () => {
  const fs = findings({
    "src/a.ts": 'export function a(v) {\n  switch (v.lang) {\n    case "js": return 1;\n    case "py": return 2;\n    case "jl": return 3;\n  }\n}\n',
    "src/b.ts": 'export const b = (v) => ["js", "py", "jl"].includes(v.lang);\n',
    "pkg/c.py": 'def c(f):\n    if f.lang == "js":\n        return 1\n    elif f.lang == "py":\n        return 2\n    elif f.lang == "jl":\n        return 3\n',
    "pkg/d.py": 'def d(f):\n    match f.lang:\n        case "js":\n            return 1\n        case "py":\n            return 2\n        case "jl":\n            return 3\n',
    "pkg/e.py": 'def e(f):\n    return f.lang in ("js", "py", "jl")\n',
    "src/F.jl": 'function g(f)\n  f.lang === :js ? 1 : f.lang === :py ? 2 : f.lang === :jl ? 3 : 0\nend\n',
  }, "tag-dispatch");
  assert.deepEqual(keys(fs), ["pkg/c.py", "pkg/d.py", "pkg/e.py", "src/F.jl", "src/a.ts", "src/b.ts"].map((f) => `${f}:medium:jl|js|py=1`).sort());
});

test("tag-dispatch: grades and arms are settings; a sanctioned vocabulary is allowed with its reason; a name can be ignored", () => {
  const files = { ...spread(3, "e.type", ["preview", "save", "reset"]) };
  files[".tidemark/config.json"] = { checks: { "tag-dispatch": { grades: { high: { sites: 3, files: 3 } } } } };
  assert.ok(findings(files, "tag-dispatch").every((f) => f.severity === "high"));
  files[".tidemark/config.json"] = { checks: { "tag-dispatch": { allow: [{ tags: ["preview", "save"], because: "each editor owns one exhaustive onEvent switch (component contract)" }] } } };
  assert.deepEqual(findings(files, "tag-dispatch"), []);
  files[".tidemark/config.json"] = { checks: { "tag-dispatch": { ignore: ["type"] } } };
  assert.deepEqual(findings(files, "tag-dispatch"), []);
  const two = { ...spread(3, "x.mode", ["a", "b"]), ".tidemark/config.json": { checks: { "tag-dispatch": { arms: 2 } } } };
  assert.equal(findings(two, "tag-dispatch").length, 3);
});
