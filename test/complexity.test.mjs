// complexity (#49): each rule planted in TS/JS, Python and Julia, and the
// nearest thing that is not it.
import { test } from "node:test";
import assert from "node:assert/strict";
import { findings } from "./helpers.mjs";

const run = (files, settings = {}) =>
  findings({ ".tidemark/config.json": { checks: { complexity: settings } }, ...files }, "complexity");
const got = (fs, rule) => fs.filter((f) => f.rule === rule).map((f) => `${f.key}:${f.measure}`);

const ifs = (n, indent = "  ") => Array.from({ length: n }, (_, i) => `${indent}if (a${i}) x();`).join("\n");

test("cyclomatic: counts branches, loops, cases and short-circuits; names the function (#49)", () => {
  const src = [
    "export function route(a, b) {", ifs(3), "  for (const x of b) y(x);", "  while (b) b--;",
    "  switch (a) { case 1: break; case 2: break; default: }", "  try { z(); } catch (e) { w(); }",
    "  const v = a && b || c;", "  return a ? 1 : 2;", "}", "const flat = () => {", "  return 1;", "};",
  ].join("\n");
  // 1 + 3 if + for + while + 2 case + catch + && + || + ?: = 12
  assert.deepEqual(got(run({ "src/r.ts": src }, { maxComplexity: 11 }), "cyclomatic"), ["route:12"]);
  assert.deepEqual(got(run({ "src/r.ts": src }, { maxComplexity: 12 }), "cyclomatic"), []);
});

test("cyclomatic: optional chaining, ??-free types, a promise's .catch and TS optionals are not decisions (#49)", () => {
  const src = [
    "export function quiet(a?: string, o?: { k?: number }) {", "  const v = o?.k;", "  const t: { m?: string } = {};",
    "  load().catch((e) => e);", "  const f = (x?: number) => x;", "  return v;", "}",
  ].join("\n");
  assert.deepEqual(got(run({ "src/q.ts": src }, { maxComplexity: 1 }), "cyclomatic"), []);
});

test("cyclomatic: Python counts if/elif/for/while/except/and/or; a nested def is measured on its own (#49)", () => {
  const src = [
    "def outer(a, b):", "    if a and b:", "        pass", "    elif a or b:", "        pass",
    "    for x in b:", "        pass", "    try:", "        pass", "    except ValueError:", "        pass",
    "    def inner(c):", "        if c:", "            pass", "        if not c:", "            pass",
    "    return [y for y in b if y]", "",
  ].join("\n");
  // outer: 1 + if, and, elif, or, for, except, for, if = 9; inner: 1 + 2 = 3
  assert.deepEqual(got(run({ "src/m.py": src }, { maxComplexity: 2 }), "cyclomatic").sort(), ["inner:3", "outer:9"]);
});

test("cyclomatic: Julia counts if/elseif/for/while/catch, &&, || and the spaced ternary (#49)", () => {
  const src = [
    "function pick(a, b)", "    if a && b", "        1", "    elseif a || b", "        2", "    end",
    "    for x in b", "    end", "    y = a ? 1 : 2", "    xs[end]", "end", "",
  ].join("\n");
  assert.deepEqual(got(run({ "src/p.jl": src }, { maxComplexity: 2 }), "cyclomatic"), ["pick:7"]);
});

test("nesting: the deepest block, per language; an else-if chain is one level (#49)", () => {
  const js = [
    "function deep(a) {", "  if (a) {", "    for (const b of a) {", "      while (b) {", "        if (b.c) {",
    "          try {", "            x();", "          } catch (e) {}", "        }", "      }", "    }", "  }", "}",
    "function chain(a) {", "  if (a === 1) {", "    x();", "  } else if (a === 2) {", "    y();",
    "  } else if (a === 3) {", "    z();", "  } else {", "    w();", "  }", "}",
    "function literal() {", "  const o = { a: { b: { c: { d: { e: 1 } } } } };", "  return o;", "}",
  ].join("\n");
  assert.deepEqual(got(run({ "src/d.ts": js }), "nesting"), ["deep:5"]);
  const py = [
    "def deep(a):", "    if a:", "        for b in a:", "            while b:", "                with b:",
    "                    if b.c:", "                        try:", "                            x()",
    "                        except E:", "                            pass", "",
  ].join("\n");
  assert.deepEqual(got(run({ "src/d.py": py }), "nesting"), ["deep:5"]);
  const jl = [
    "function deep(a)", "    if a", "        for b in a", "            while b", "                if b.c",
    "                    try", "                        x()", "                    catch", "                    end",
    "                end", "            end", "        end", "    end", "end", "",
  ].join("\n");
  assert.deepEqual(got(run({ "src/d.jl": jl }), "nesting"), ["deep:5"]);
});

test("nesting: JSX and object literals in a component are not control blocks (#49)", () => {
  const src = [
    "export function View({ items }) {", "  return (", "    <ul>", "      {items.map((i) => (",
    "        <li key={i.id}>{i.ok && <b>{i.name}</b>}</li>", "      ))}", "    </ul>", "  );", "}",
  ].join("\n");
  assert.deepEqual(got(run({ "src/v.tsx": src }, { maxNesting: 1 }), "nesting"), []);
});

test("bumpy-road: two top-level statements each nested two deep; one loop with two ifs is one (#49)", () => {
  const bumpy = [
    "function bumpy(a) {", "  if (a) {", "    if (a.b) {", "      x();", "    }", "  }", "  y();",
    "  for (const c of a) {", "    if (c) {", "      z();", "    }", "  }", "}",
  ].join("\n");
  const smooth = [
    "function smooth(a) {", "  for (const c of a) {", "    if (c.x) {", "      x();", "    }",
    "    if (c.y) {", "      y();", "    }", "  }", "}",
    "function branches(a) {", "  if (a) {", "    if (a.b) {", "      x();", "    }", "  } else {",
    "    if (a.c) {", "      y();", "    }", "  }", "}",
  ].join("\n");
  assert.deepEqual(got(run({ "src/b.ts": bumpy }), "bumpy-road"), ["bumpy:2"]);
  assert.deepEqual(got(run({ "src/s.ts": smooth }), "bumpy-road"), []);
  const py = [
    "def bumpy(a):", "    if a:", "        for b in a:", "            x()", "    y()",
    "    while a:", "        if a.c:", "            z()", "    try:", "        pass", "    except E:",
    "        if a:", "            pass", "",
  ].join("\n");
  assert.deepEqual(got(run({ "src/b.py": py }), "bumpy-road"), ["bumpy:3"]);
});

test("parameters: counted per language; destructuring is one, self and cls are none (#49)", () => {
  const js = [
    "function many(a, b, c, d, e, f) {", "  return a;", "}",
    "const few = ({ a, b, c, d, e, f }, g) => {", "  return a;", "};",
    "function typed(a: Map<string, number>, b: (x: number, y: number) => void) {", "  return a;", "}",
  ].join("\n");
  assert.deepEqual(got(run({ "src/p.ts": js }), "parameters"), ["many:6"]);
  const py = [
    "class C:", "    def method(self, a, b, c, d, e):", "        pass",
    "    def wide(self, a, b, c, d, e, *args, **kw):", "        pass", "",
  ].join("\n");
  assert.deepEqual(got(run({ "src/c.py": py }), "parameters"), ["wide:7"]);
  const jl = ["function kw(a, b, c; d=1, e=2, f=3)", "    a", "end", ""].join("\n");
  assert.deepEqual(got(run({ "src/k.jl": jl }), "parameters"), ["kw:6"]);
});

test("conditional: one condition with many boolean operators, at its own line; a ternary inside one if is not (#49)", () => {
  const js = [
    "function gate(a, b, c, d) {", "  if (a && b) x();", "  if (a && b || c && d) y();", "  return a && b && c && d;", "}",
  ].join("\n");
  const fs = run({ "src/g.ts": js }).filter((f) => f.rule === "conditional");
  assert.deepEqual(fs.map((f) => `${f.key}:${f.measure}@${f.line}`), ["gate:3@3"]);
  const py = [
    "def gate(a, b, c, d):", "    if (a and b\n            or c and d):", "        pass",
    "    if (x if a else y):", "        pass", "",
  ].join("\n");
  assert.deepEqual(got(run({ "src/g.py": py }), "conditional"), ["gate:3"]);
  const jl = ["function gate(a, b, c, d)", "    while a && b || c && d", "    end", "end", ""].join("\n");
  assert.deepEqual(got(run({ "src/g.jl": jl }), "conditional"), ["gate:3"]);
});

test("complexity: tests are skipped unless `tests` is set; the key is the name, never the line (#49)", () => {
  const src = ["function many(a, b, c, d, e, f) {", "  return a;", "}"].join("\n");
  assert.deepEqual(run({ "test/a.test.ts": src }).length, 0);
  assert.deepEqual(got(run({ "test/a.test.ts": src }, { tests: true }), "parameters"), ["many:6"]);
  const moved = run({ "src/a.ts": "\n\n\n" + src });
  assert.equal(moved[0].key, "many");
  assert.equal(moved[0].line, 4);
});
