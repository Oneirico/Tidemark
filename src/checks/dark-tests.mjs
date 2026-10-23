// Dark tests (#41). A test skipped unless an environment variable is set
// runs only where someone sets it. When no CI file names that variable, it
// runs nowhere — green forever, guarding nothing between the manual runs
// somebody remembers. The first adopter had more than a hundred, its
// tenant-isolation proofs among them, behind one variable that no workflow set.
//
// A gate is a skip whose condition is an UNSET variable: `{ skip: !DB }`,
// `skipif(not os.environ.get("X"))`, `pytestmark = …`, `if not X:
// pytest.skip(…)`, Julia's `if haskey(ENV, "X")` around its tests. Names are
// followed through the file's own assignments (`const DB = process.env.X`,
// `const skipDb = !DB && "…"`). "Set in CI" means some CI file — the
// workflows, and whatever runner scripts the repository lists in `ci` —
// names the variable (ADR-0002 §2.1). Keyed by the variable; the measure is
// the number of tests behind it.
import { envReads } from "./env.mjs";
import { texts, assignments, lineAt, mentions, escapeRe } from "./test-text.mjs";
import { packOf } from "../lang/index.mjs";
import { matchesAny } from "../engine/glob.mjs";

const DEFAULT_CI = [".github/workflows/**", ".gitlab-ci.yml", ".circleci/**", "Jenkinsfile", "azure-pipelines.yml", ".buildkite/**"];
// Set by the CI platform itself: a test gated on one of these runs in CI by construction.
const PLATFORM = /^(?:CI|GITHUB_\w+|RUNNER_\w+|GITLAB_CI|CIRCLECI|BUILDKITE|TF_BUILD|JENKINS_URL)$/;

const ENV_MARK = "__env_";
const MARKED = new RegExp(`${ENV_MARK}([A-Z][A-Z0-9_]*)`, "g");

/** An expression with every environment read replaced by a mark naming the variable (the pack's `gates.envMark`). */
function marked(expr, file) {
  const gates = packOf(file).gates;
  let s = gates.prepare?.(expr, ENV_MARK) ?? expr;
  for (const name of new Set(envReads(s, file.lang))) s = gates.envMark(s, name, ENV_MARK);
  return s;
}

const negatedRe = (n) => new RegExp(String.raw`(?:!\s*\(?\s*|\bnot\s+\(?\s*)${n}\b|\b${n}\s*\?\s*(?:false|undefined|null)\b|\b${n}\s+is\s+None\b|\b${n}\s*===?\s*(?:undefined|null|"")`);

/**
 * The variables whose ABSENCE makes `expr` skip. `values` maps local names to
 * the variables they hold; `flags` local names to the variables whose absence
 * they already stand for.
 */
function skipsWhenUnset(expr, file, values, flags) {
  const s = marked(expr, file);
  const out = new Set();
  for (const m of s.matchAll(MARKED)) if (negatedRe(escapeRe(m[0])).test(s)) out.add(m[1]);
  for (const [name, vars] of values) if (negatedRe(escapeRe(name)).test(s)) vars.forEach((v) => out.add(v));
  for (const [name, vars] of flags) if (mentions(s, name) && !negatedRe(escapeRe(name)).test(s)) vars.forEach((v) => out.add(v));
  return out;
}

/** Local names bound to environment values, and to skip conditions built from them. */
function localsOf(file, t, imported = new Map()) {
  const values = new Map(imported), flags = new Map();
  for (const a of assignments(file, t)) {
    const s = marked(a.rhs, file);
    const skip = skipsWhenUnset(a.rhs, file, values, flags);
    if (skip.size) { flags.set(a.name, skip); continue; }
    const held = new Set([...s.matchAll(MARKED)].map((m) => m[1]));
    for (const [name, vars] of values) if (mentions(s, name)) vars.forEach((v) => held.add(v));
    if (held.size) values.set(a.name, held);
  }
  return { values, flags };
}

const stem = (rel) => rel.split("/").pop().replace(/\.[^.]+$/, "").replace(/\.(?:test|spec)$/, "");

/** Names another test module binds to an environment value at its top level: a shared `ADMIN = os.environ.get(…)`. */
export function exportedValues(file) {
  if (!packOf(file).gates) return new Map();
  const t = texts(file);
  const top = new Set(assignments(file, t).filter((a) => /^[A-Za-z_$]/.test(file.code[a.line - 1] ?? "") || /^\s*export\b/.test(file.code[a.line - 1] ?? "")).map((a) => a.name));
  return new Map([...localsOf(file, t).values].filter(([name]) => top.has(name)));
}

/** The names a file imports from other test modules, with the variables they hold. */
function importedValues(file, exports) {
  const out = new Map();
  for (const line of file.code) {
    for (const { module, names } of packOf(file).gates.imports(line)) {
      const from = exports.get(stem(module));
      for (const n of names) if (from?.has(n)) out.set(n, from.get(n));
    }
  }
  return out;
}

/** Every gate in a test file: [{ variable, line, tests }]. `exports`: stem -> names other test modules bind. */
export function gatesIn(file, exports = new Map()) {
  const gates = packOf(file).gates;
  if (!gates) return [];
  const t = texts(file);
  const { values, flags } = localsOf(file, t, importedValues(file, exports));
  const out = [];
  for (const site of gates.sites) {
    for (const m of t.structure.matchAll(site.re)) {
      const from = m.index + m[0].length;
      const to = site.end(t.structure, from);
      const expr = t.code.slice(from, to < 0 ? undefined : to);
      const vars = gates.runsWhenSet ? new Set(envReads(expr, file.lang)) : skipsWhenUnset(expr, file, values, flags);
      if (!vars.size) continue;
      const line = lineAt(t.starts, m.index);
      const tests = gates.gated(file, t, m.index, line);
      for (const variable of vars) out.push({ variable, line, tests });
    }
  }
  return out;
}

export default {
  id: "dark-tests",
  title: "Tests run somewhere",
  practice: "open-practices: automate-test-coverage-checks; a test that CI never runs guards nothing",
  description: "Tests skipped unless an environment variable is set that no CI file names — they run nowhere.",
  settings: {
    ci: {
      type: "array", items: { type: "string" },
      description: "Files that set the environment tests run with: CI configuration and runner scripts. Extends the defaults (.github/workflows/** and other CI systems' files).",
    },
  },
  run({ files, textFiles }, settings) {
    const ciGlobs = [...DEFAULT_CI, ...(settings.ci ?? [])];
    const ci = [...textFiles(ciGlobs), ...files.filter((f) => matchesAny(f.rel, ciGlobs))].map((f) => f.raw.join("\n")).join("\n");
    const named = (v) => PLATFORM.test(v) || new RegExp(`\\b${v}\\b`).test(ci);
    const tests = files.filter((f) => f.isTest);
    const exports = new Map(tests.map((f) => [stem(f.rel), exportedValues(f)]).filter(([, v]) => v.size));
    const out = [];
    for (const file of tests) {
      const byVar = new Map();
      for (const g of gatesIn(file, exports)) {
        if (named(g.variable)) continue;
        const was = byVar.get(g.variable) ?? { line: g.line, tests: 0 };
        byVar.set(g.variable, { line: was.line, tests: was.tests + g.tests });
      }
      for (const [variable, { line, tests }] of byVar) {
        out.push({
          rule: "env-gate", severity: "medium", file: file.rel, line, key: variable, measure: tests,
          message: `${tests} test(s) skip unless ${variable} is set, and no CI file sets it — they run nowhere`,
        });
      }
    }
    return out;
  },
};
