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
import { countTests } from "./test-count.mjs";
import { texts, assignments, lineAt, mentions, escapeRe } from "./test-text.mjs";
import { matchesAny } from "../engine/glob.mjs";

const DEFAULT_CI = [".github/workflows/**", ".gitlab-ci.yml", ".circleci/**", "Jenkinsfile", "azure-pipelines.yml", ".buildkite/**"];
// Set by the CI platform itself: a test gated on one of these runs in CI by construction.
const PLATFORM = /^(?:CI|GITHUB_\w+|RUNNER_\w+|GITLAB_CI|CIRCLECI|BUILDKITE|TF_BUILD|JENKINS_URL)$/;

const ENV_MARK = "__env_";
// `__import__("m").NAME` is NAME, imported (`importedValues`).
const unimport = (s) => s.replace(/__import__\(\s*["'][\w.]+["']\s*\)\./g, "");
// `"X" not in os.environ` and `"X" in os.environ` read the same variable as `.get`.
const pyMembership = (s) => s.replace(/["']([A-Z][A-Z0-9_]*)["']\s+not\s+in\s+os\.environ\b/g, `not ${ENV_MARK}$1`)
  .replace(/["']([A-Z][A-Z0-9_]*)["']\s+in\s+os\.environ\b/g, `${ENV_MARK}$1`);

/** An expression with every environment read replaced by a mark naming the variable. */
function marked(expr, lang) {
  let s = lang === "py" ? pyMembership(unimport(expr)) : expr;
  for (const name of new Set(envReads(s, lang))) {
    const re = lang === "js" ? `process\\.env(?:\\.${name}\\b|\\[["']${name}["']\\])|import\\.meta\\.env\\.${name}\\b`
      : lang === "py" ? `os\\.(?:environ\\.get|getenv)\\(\\s*["']${name}["'][^)]*\\)|os\\.environ\\[["']${name}["']\\]`
        : `ENV\\[\\s*"${name}"\\s*\\]|(?:get|haskey)\\(\\s*ENV\\s*,\\s*"${name}"[^)]*\\)`;
    s = s.replace(new RegExp(re, "g"), ENV_MARK + name);
  }
  return s;
}

const negatedRe = (n) => new RegExp(String.raw`(?:!\s*\(?\s*|\bnot\s+\(?\s*)${n}\b|\b${n}\s*\?\s*(?:false|undefined|null)\b|\b${n}\s+is\s+None\b|\b${n}\s*===?\s*(?:undefined|null|"")`);

/**
 * The variables whose ABSENCE makes `expr` skip. `values` maps local names to
 * the variables they hold; `flags` local names to the variables whose absence
 * they already stand for.
 */
function skipsWhenUnset(expr, lang, values, flags) {
  const s = marked(expr, lang);
  const out = new Set();
  for (const m of s.matchAll(new RegExp(`${ENV_MARK}([A-Z][A-Z0-9_]*)`, "g"))) {
    if (negatedRe(escapeRe(m[0])).test(s)) out.add(m[1]);
  }
  for (const [name, vars] of values) if (negatedRe(escapeRe(name)).test(s)) vars.forEach((v) => out.add(v));
  for (const [name, vars] of flags) if (mentions(s, name) && !negatedRe(escapeRe(name)).test(s)) vars.forEach((v) => out.add(v));
  return out;
}

/** Local names bound to environment values, and to skip conditions built from them. */
function localsOf(file, t, imported = new Map()) {
  const values = new Map(imported), flags = new Map();
  for (const a of assignments(file, t)) {
    const s = marked(a.rhs, file.lang);
    const skip = skipsWhenUnset(a.rhs, file.lang, values, flags);
    if (skip.size) { flags.set(a.name, skip); continue; }
    const held = new Set([...s.matchAll(new RegExp(`${ENV_MARK}([A-Z][A-Z0-9_]*)`, "g"))].map((m) => m[1]));
    for (const [name, vars] of values) if (mentions(s, name)) vars.forEach((v) => held.add(v));
    if (held.size) values.set(a.name, held);
  }
  return { values, flags };
}

/** The end of an argument or option value starting at `from`: a `,`, `}` or `)` outside brackets. */
function argEnd(structure, from) {
  let depth = 0;
  for (let k = from; k < structure.length; k++) {
    const c = structure[k];
    if ("([{".includes(c)) depth++;
    else if (")]}".includes(c) && --depth < 0) return k;
    else if (depth === 0 && (c === "," || c === "\n" || c === ";")) return k;
  }
  return structure.length;
}

function closeParen(text, open) {
  let depth = 0;
  for (let k = open; k < text.length; k++) {
    if (text[k] === "(") depth++;
    else if (text[k] === ")" && --depth === 0) return k;
  }
  return text.length;
}

/** JS: how many tests a `skip:` at `at` holds back — the enclosing test, or every test in a `describe`. */
function jsGated(t, at) {
  const before = t.structure.slice(0, at);
  const calls = [...before.matchAll(/(?:^|[^\w.$])(test|it|describe|suite)(?:\.\w+)*\s*\(/g)];
  for (let i = calls.length - 1; i >= 0; i--) {
    const open = calls[i].index + calls[i][0].length - 1;
    const close = closeParen(t.structure, open);
    if (close < at) continue;
    if (calls[i][1] === "test" || calls[i][1] === "it") return 1;
    return countTests(t.structure.slice(open, close).split("\n"), "js") || 1;
  }
  return 1;
}

const indentOf = (l) => l.length - l.trimStart().length;

/** Python: the tests a decorator on line `i` applies to — one function, or a class's tests. */
function pyDecorated(s, i) {
  let j = i + 1;
  while (j < s.length && !/^\s*(?:async\s+)?(?:def|class)\b/.test(s[j])) j++;
  if (!/^\s*class\b/.test(s[j] ?? "")) return 1;
  let end = j + 1;
  while (end < s.length && (s[end].trim() === "" || indentOf(s[end]) > indentOf(s[j]))) end++;
  return countTests(s.slice(j, end), "py");
}

/**
 * Python: what a skip on line `i` holds back — the module (`pytestmark`), what
 * a named mark decorates (`needs_db = pytest.mark.skipif(…)`), a decorated
 * test or class, or — for `if not X: pytest.skip()` — the test, or every test
 * taking that fixture.
 */
function pyGated(file, i) {
  const s = file.structure;
  if (/^pytestmark\b/.test(s[i])) return countTests(s, "py");
  if (/^\s*@/.test(s[i])) return pyDecorated(s, i);
  const mark = /^\s*(\w+)\s*=/.exec(s[i]);
  if (mark) {
    const uses = s.map((l, k) => (new RegExp(`^\\s*@${mark[1]}\\b`).test(l) ? pyDecorated(s, k) : 0));
    return uses.reduce((a, b) => a + b, 0);
  }
  for (let j = i; j >= 0; j--) {
    const m = /^(\s*)(?:async\s+)?def\s+(\w+)/.exec(s[j]);
    if (!m || indentOf(s[j]) >= indentOf(s[i])) continue;
    if (m[2].startsWith("test")) return 1;
    return s.filter((l) => new RegExp(`def\\s+test\\w*\\s*\\([^)]*\\b${m[2]}\\b`).test(l)).length || 1;
  }
  return countTests(s, "py"); // at module level: the whole file is skipped
}

/** Julia: the `@test`s inside the `if` on line `i`, up to its `end`. */
function jlGated(file, i) {
  const s = file.structure;
  let end = i + 1;
  while (end < s.length && !(indentOf(s[end]) <= indentOf(s[i]) && /^\s*(?:end|else|elseif)\b/.test(s[end]))) end++;
  return countTests(s.slice(i + 1, end), "jl");
}

const SITES = {
  js: [/\bskip\s*:\s*/g, /\.skipIf\s*\(\s*/g, /\bif\s*\((?=[^\n]*\)\s*\{?\s*(?:return\s+)?\w+\.skip\()/g],
  py: [/\bskipif\s*\(\s*/g, /\bif\s+(?=[^\n]*:\s*(?:\n\s*)?pytest\.skip\()/g],
  jl: [/^\s*if\s+(?=[^\n]*\bENV\b)/gm],
};

const stem = (rel) => rel.split("/").pop().replace(/\.[^.]+$/, "").replace(/\.(?:test|spec)$/, "");

/** Names another test module binds to an environment value at its top level: a shared `ADMIN = os.environ.get(…)`. */
export function exportedValues(file) {
  if (!SITES[file.lang]) return new Map();
  const t = texts(file);
  const top = new Set(assignments(file, t).filter((a) => /^[A-Za-z_$]/.test(file.code[a.line - 1] ?? "") || /^\s*export\b/.test(file.code[a.line - 1] ?? "")).map((a) => a.name));
  return new Map([...localsOf(file, t).values].filter(([name]) => top.has(name)));
}

/** The names a file imports from other test modules, with the variables they hold. */
function importedValues(file, exports) {
  const out = new Map();
  const take = (module, names) => {
    const from = exports.get(stem(module));
    for (const n of names) if (from?.has(n)) out.set(n, from.get(n));
  };
  for (const line of file.code) {
    const py = /^\s*from\s+([\w.]+)\s+import\s+\(?([\w\s,]+)/.exec(line);
    if (py && file.lang === "py") take(py[1].split(".").pop(), py[2].split(",").map((n) => n.trim().split(/\s+/)[0]));
    const js = /\bimport\s*\{([^}]*)\}\s*from\s*["']([^"']+)["']/.exec(line);
    if (js && file.lang === "js") take(js[2], js[1].split(",").map((n) => n.trim().split(/\s+/)[0]));
    for (const m of line.matchAll(/__import__\(\s*["']([\w.]+)["']\s*\)\.(\w+)/g)) take(m[1].split(".").pop(), [m[2]]);
  }
  return out;
}

/** Every gate in a test file: [{ variable, line, tests }]. `exports`: stem -> names other test modules bind. */
export function gatesIn(file, exports = new Map()) {
  const sites = SITES[file.lang];
  if (!sites) return [];
  const t = texts(file);
  const { values, flags } = localsOf(file, t, importedValues(file, exports));
  const out = [];
  for (const re of sites) {
    for (const m of t.structure.matchAll(re)) {
      const from = m.index + m[0].length;
      const to = file.lang === "js" && !m[0].startsWith("if") ? argEnd(t.structure, from) : t.structure.indexOf(file.lang === "py" ? ":" : "\n", from);
      const expr = t.code.slice(from, to < 0 ? undefined : to);
      // Julia runs the block when the variable IS set: `if haskey(ENV, "X")`.
      const vars = file.lang === "jl" ? new Set(envReads(expr, "jl")) : skipsWhenUnset(expr, file.lang, values, flags);
      if (!vars.size) continue;
      const line = lineAt(t.starts, m.index);
      const tests = file.lang === "js" ? jsGated(t, m.index) : file.lang === "py" ? pyGated(file, line - 1) : jlGated(file, line - 1);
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
