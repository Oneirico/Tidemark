// Production code only tests use (#41). A runtime module that tests import
// and nothing else does is a feature nobody ships, kept alive by its suite —
// or the remnant of one that moved, still tested where it no longer runs.
//
// The graph is the static imports of every JS/TS and Python file: relative
// specifiers resolve as `layers` resolves them; anything else — an alias
// (`@/lib/x`), a dotted Python module — by the closest file whose path ends
// with it. To err toward silence, a module is used when any runtime file's
// import merely ENDS with its name, resolved or not. Entry points are used by
// definition: framework files (`page`, `route`, `main`, `__main__` …), files
// that run themselves (a shebang, `if __name__ == "__main__"`), tooling, and
// whatever the repository lists in `entries`.
import { posix } from "node:path";
import { importsOf, resolveImport } from "./layers.mjs";
import { matchesAny } from "../engine/glob.mjs";
import { packOf } from "../lang/index.mjs";

const nodeId = (rel) => rel.replace(/\.(?:[cm]?[jt]sx?|py)$/, "").replace(/\/(?:index|__init__)$/, "");
const ENTRY = /^(?:index|main|__main__|__init__|cli|server|app|page|layout|route|loading|error|not-found|template|default|middleware|instrumentation|conftest|setup|manage|wsgi|asgi)$/;
const runsItself = (file) => /^#!/.test(file.raw[0] ?? "") || file.raw.some((l) => /^if\s+__name__\s*==\s*["']__main__["']/.test(l));

/** What one import line names, with the pack's additions (`modules.specifiers`). */
const specifiers = (line, file) => packOf(file).modules.specifiers(line, importsOf(line, file.lang));

/** The repository module `spec` names, from `fromRel`: { id, tail }. */
function target(spec, file, ids, byTail) {
  const fromRel = file.rel;
  const rel = resolveImport(spec, fromRel, file.lang);
  if (rel !== null) return { id: ids.has(rel) ? rel : null, tail: rel.split("/").pop() };
  const tail = packOf(file).modules.tail(spec);
  const name = tail.split("/").pop();
  let best = null, bestShared = -1;
  for (const id of byTail.get(name) ?? []) {
    if (!("/" + id).endsWith("/" + tail)) continue;
    let shared = 0;
    while (shared < id.length && id[shared] === fromRel[shared]) shared++;
    if (shared > bestShared) { best = id; bestShared = shared; }
  }
  return { id: best, tail: name };
}

/**
 * Who imports each module: usedBy id -> { tests: Set, runtime: bool }, and
 * `mentioned`, the last path segments any runtime import names.
 */
function imports(code) {
  const ids = new Set(code.map((f) => nodeId(f.rel)));
  const byTail = new Map();
  for (const id of ids) { const n = id.split("/").pop(); (byTail.get(n) ?? byTail.set(n, []).get(n)).push(id); }
  const usedBy = new Map();
  const mentioned = new Set();
  for (const file of code) {
    for (const line of file.code) {
      for (const spec of specifiers(line, file)) {
        const { id, tail } = target(spec, file, ids, byTail);
        if (!file.isTest) mentioned.add(tail);
        if (!id || id === nodeId(file.rel)) continue;
        const u = usedBy.get(id) ?? usedBy.set(id, { tests: new Set(), runtime: false }).get(id);
        if (file.isTest) u.tests.add(file.rel); else u.runtime = true;
      }
    }
  }
  return { usedBy, mentioned };
}

/** A runtime module that only tests import — not an entry point, not run by name, not running itself. */
function onlyTested(file, u, mentioned, settings) {
  if (file.isTest || file.scope === "tooling" || matchesAny(file.rel, settings.entries ?? [])) return false;
  if (!u || u.runtime || !u.tests.size) return false;
  const name = posix.basename(file.rel).replace(/\.[^.]+$/, "");
  if (ENTRY.test(name) || mentioned.has(nodeId(file.rel).split("/").pop())) return false;
  return !runsItself(file);
}

export default {
  id: "test-only-code",
  title: "Production code is used by production",
  practice: "open-practices: reduce-coupling-between-abstractions; dead code a test keeps alive",
  description: "Runtime modules that tests import and no runtime file does.",
  settings: {
    entries: { type: "array", items: { type: "string" }, description: "Runtime files run by something other than an import (a framework, a scheduler): never reported." },
  },
  run({ files }, settings) {
    const code = files.filter((f) => packOf(f).modules?.specifiers);
    const { usedBy, mentioned } = imports(code);
    const out = [];
    for (const file of code) {
      const u = usedBy.get(nodeId(file.rel));
      if (!onlyTested(file, u, mentioned, settings)) continue;
      const tests = [...u.tests].sort();
      out.push({
        rule: "test-only", severity: "low", file: file.rel, line: 0, key: "test-only",
        message: `imported by ${tests.length} test file(s) (${tests.slice(0, 2).join(", ")}${tests.length > 2 ? ", …" : ""}) and by no runtime file — delete it, or wire it in`,
      });
    }
    return out;
  },
};
