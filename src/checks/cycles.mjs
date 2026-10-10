// Import cycles (#20). Modules in a cycle cannot be understood, tested or
// extracted apart; `layers` catches a declared direction, but a cycle can
// form between modules no rule names.
//
// The graph is built from static, module-level imports only — the ones that
// bind at load time:
//   - JS/TS: `import … from` and `export … from`; `import type` is erased at
//     compile time and ignored, and dynamic `import()` is lazy by design;
//   - Python: `import` / `from … import` at indentation 0. An import inside a
//     function or under `if TYPE_CHECKING:` is the established way to break a
//     cycle, so it is not one. Absolute imports resolve against `pythonRoots`.
//
// Each strongly connected component is ONE finding, keyed by its sorted
// members, so the same cycle is the same finding however it is entered.
// `level: "dir"` folds files into their directories first — module-level cycles.
import { dirname, posix } from "node:path";
import { importsOf, resolveImport } from "./layers.mjs";

const nodeId = (rel) => rel.replace(/\.(?:[cm]?[jt]sx?|py)$/, "").replace(/\/(?:index|__init__)$/, "");

function isStatic(line, lang) {
  if (lang === "js") return /^\s*(?:import|export)\b/.test(line) && !/^\s*(?:import|export)\s+type\b/.test(line);
  if (lang === "py") return /^(?:from|import)\s/.test(line);
  return false;
}

function pythonTarget(spec, file, roots, ids) {
  const rel = resolveImport(spec, file.rel, "py");
  if (rel !== null) return ids.has(rel) ? rel : null;
  for (const root of roots) {
    const candidate = posix.join(root, spec.replace(/\./g, "/"));
    if (ids.has(candidate)) return candidate;
  }
  return null;
}

function edgesOf(file, roots, ids) {
  const out = new Set();
  file.code.forEach((line) => {
    if (!isStatic(line, file.lang)) return;
    for (const spec of importsOf(line, file.lang)) {
      const target = file.lang === "py" ? pythonTarget(spec, file, roots, ids) : resolveImport(spec, file.rel, "js");
      if (target && ids.has(target) && target !== nodeId(file.rel)) out.add(target);
    }
  });
  return out;
}

/** Tarjan's algorithm, iterative: strongly connected components of size > 1. */
export function stronglyConnected(graph) {
  let index = 0;
  const idx = new Map(), low = new Map(), onStack = new Set(), stack = [], out = [];
  for (const start of graph.keys()) {
    if (idx.has(start)) continue;
    const work = [[start, [...(graph.get(start) ?? [])], 0]];
    idx.set(start, index); low.set(start, index++); stack.push(start); onStack.add(start);
    while (work.length) {
      const frame = work[work.length - 1];
      const [v, next] = frame;
      if (frame[2] < next.length) {
        const w = next[frame[2]++];
        if (!idx.has(w)) {
          idx.set(w, index); low.set(w, index++); stack.push(w); onStack.add(w);
          work.push([w, [...(graph.get(w) ?? [])], 0]);
        } else if (onStack.has(w)) low.set(v, Math.min(low.get(v), idx.get(w)));
        continue;
      }
      work.pop();
      if (work.length) { const u = work[work.length - 1][0]; low.set(u, Math.min(low.get(u), low.get(v))); }
      if (low.get(v) === idx.get(v)) {
        const scc = [];
        let w;
        do { w = stack.pop(); onStack.delete(w); scc.push(w); } while (w !== v);
        if (scc.length > 1) out.push(scc.sort());
      }
    }
  }
  return out;
}

function fold(graph, level) {
  if (level !== "dir") return graph;
  const out = new Map();
  for (const [v, ws] of graph) {
    const dv = dirname(v);
    if (!out.has(dv)) out.set(dv, new Set());
    for (const w of ws) if (dirname(w) !== dv) out.get(dv).add(dirname(w));
  }
  return out;
}

export default {
  id: "cycles",
  title: "No import cycles",
  practice: "open-practices: reduce-coupling-between-abstractions, refactoring-to-clean-architecture",
  description: "Modules that import each other, directly or round a loop — one finding per cycle.",
  settings: {
    level: { enum: ["file", "dir"], description: "Find cycles between files (default) or between directories." },
    pythonRoots: { type: "array", items: { type: "string" }, description: "Directories absolute Python imports resolve against, e.g. \"src\"." },
  },
  run({ files }, settings) {
    const source = files.filter((f) => !f.isTest && (f.lang === "js" || f.lang === "py"));
    const ids = new Set(source.map((f) => nodeId(f.rel)));
    const where = new Map(source.map((f) => [nodeId(f.rel), f.rel]));
    const graph = new Map(source.map((f) => [nodeId(f.rel), edgesOf(f, settings.pythonRoots ?? [], ids)]));
    const level = settings.level ?? "file";
    return stronglyConnected(fold(graph, level)).map((members) => ({
      rule: "cycle", severity: "medium", file: where.get(members[0]) ?? members[0], line: 0, key: members.join(","),
      measure: members.length,
      // Sorted, not in import order: the finding is the set, however it is entered.
      message: `${members.length} ${level === "dir" ? "directories" : "modules"} import each other in a loop: ${members.join(", ")}`,
    }));
  },
};

