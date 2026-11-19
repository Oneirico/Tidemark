// Python, for the checks that know a language through a pack (index.mjs
// names the capabilities).
import { dirname, posix } from "node:path";
import { indentOf, countIn } from "./spans.mjs";
import functions from "./python-functions.mjs";
import health from "./python-health.mjs";
import errors from "./python-errors.mjs";
import { emptyBodies, isAbstract, enclosingDef } from "./python-stubs.mjs";

const DEFINITIONS = /^\s*(?:async\s+)?def\s+test\w*\s*\(/g;
const countTests = (lines) => countIn(lines, DEFINITIONS);

/** `from .a import x`, `import a, b.c`: the modules a line names. */
function imports(line) {
  const out = [];
  for (const re of [/^\s*from\s+(\.*[\w.]*)\s+import\b/g, /^\s*import\s+([\w.]+(?:\s*,\s*[\w.]+)*)/g]) {
    for (const m of line.matchAll(re)) {
      if (/^\s*import\s/.test(line)) out.push(...m[1].split(",").map((s) => s.trim()));
      else out.push(m[1]);
    }
  }
  return out;
}

/** `.a.b` from `pkg/m.py` is `pkg/a/b`; each further dot climbs one directory. */
function relative(spec, fromRel) {
  if (!spec.startsWith(".")) return null;
  const dots = spec.match(/^\.+/)[0].length;
  let dir = dirname(fromRel);
  for (let i = 1; i < dots; i++) dir = dirname(dir);
  return posix.join(dir, spec.slice(dots).replace(/\./g, "/"));
}

/** The tests a decorator on line `i` applies to — one function, or a class's tests. */
function decorated(s, i) {
  let j = i + 1;
  while (j < s.length && !/^\s*(?:async\s+)?(?:def|class)\b/.test(s[j])) j++;
  if (!/^\s*class\b/.test(s[j] ?? "")) return 1;
  let end = j + 1;
  while (end < s.length && (s[end].trim() === "" || indentOf(s[end]) > indentOf(s[j]))) end++;
  return countTests(s.slice(j, end));
}

/**
 * What a skip on line `line` holds back — the module (`pytestmark`), what a
 * named mark decorates (`needs_db = pytest.mark.skipif(…)`), a decorated test
 * or class, or — for `if not X: pytest.skip()` — the test, or every test
 * taking that fixture.
 */
function gated(file, t, at, line) {
  const s = file.structure, i = line - 1;
  if (/^pytestmark\b/.test(s[i])) return countTests(s);
  if (/^\s*@/.test(s[i])) return decorated(s, i);
  const mark = /^\s*(\w+)\s*=/.exec(s[i]);
  if (mark) return s.reduce((n, l, k) => n + (new RegExp(`^\\s*@${mark[1]}\\b`).test(l) ? decorated(s, k) : 0), 0);
  for (let j = i; j >= 0; j--) {
    const m = /^(\s*)(?:async\s+)?def\s+(\w+)/.exec(s[j]);
    if (!m || indentOf(s[j]) >= indentOf(s[i])) continue;
    if (m[2].startsWith("test")) return 1;
    return s.filter((l) => new RegExp(`def\\s+test\\w*\\s*\\([^)]*\\b${m[2]}\\b`).test(l)).length || 1;
  }
  return countTests(s); // at module level: the whole file is skipped
}

/** Every `def test_…`: { name, line, body (structure view) }. */
function bodies(file) {
  const out = [];
  const s = file.structure;
  s.forEach((l, i) => {
    const m = /^(\s*)(?:async\s+)?def\s+(test\w*)\s*\(/.exec(l);
    if (!m) return;
    let end = i + 1;
    while (end < s.length && (s[end].trim() === "" || indentOf(s[end]) > m[1].length)) end++;
    out.push({ name: m[2], line: i + 1, body: s.slice(i + 1, end).join("\n") });
  });
  return out;
}

/** A relative import as written; an absolute one against each of `roots`. */
function resolve(spec, fromRel, roots = [], ids = new Set()) {
  const rel = relative(spec, fromRel);
  if (rel !== null) return ids.has(rel) ? rel : null;
  for (const root of roots) {
    const candidate = posix.join(root, spec.replace(/\./g, "/"));
    if (ids.has(candidate)) return candidate;
  }
  return null;
}

// `__import__("m").NAME` is NAME, imported; `"X" in os.environ` reads X as `.get` does.
const unimport = (s) => s.replace(/__import__\(\s*["'][\w.]+["']\s*\)\./g, "");
const membership = (s, mark) => s.replace(/["']([A-Z][A-Z0-9_]*)["']\s+not\s+in\s+os\.environ\b/g, `not ${mark}$1`)
  .replace(/["']([A-Z][A-Z0-9_]*)["']\s+in\s+os\.environ\b/g, `${mark}$1`);

const NONZERO = String.raw`(?!0\s*[,)])[\w$.]+`;
const SUBJECT = String.raw`((?:[A-Za-z_]\w*\.)*[A-Za-z_]\w*)`;
const TAG = String.raw`(?:[rbu]?(["'])([A-Za-z_][\w.:/-]{0,39})\2|([A-Z]\w*\.[A-Za-z_]\w*))`;
const TAG_FIRST = String.raw`(?:[rbu]?(["'])([A-Za-z_][\w.:/-]{0,39})\1|([A-Z]\w*\.[A-Za-z_]\w*))`;

export default {
  id: "py",
  extensions: [".py"],
  syntax: {
    quotes: ['"""', "'''", '"', "'"], multiline: ['"""', "'''"], line: "#", block: null, docstrings: true, special: /["'#]/g,
    lineCommentAt: (src, i) => (i === 0 || /[\s;(]/.test(src[i - 1])) && src[i + 1] !== "=",
  },
  functions,
  health,
  errors,
  stubs: {
    notImplemented: /\braise\s+NotImplementedError\b/,
    abstractAt: (structure, i) => isAbstract(structure, enclosingDef(structure, i)),
    emptyBodies,
  },
  // Ways to make a gate pass without satisfying it (escape-hatches); `code: true` matches the structure view.
  hatches: [
      { kind: "noqa-bare", re: /#\s*noqa(?!\s*:)/i, severity: "medium", what: "bare `# noqa` silences every rule on the line" },
      { kind: "noqa", re: /#\s*noqa\s*:/i, severity: "low", what: "`# noqa:` suppresses a lint rule" },
      { kind: "type-ignore-bare", re: /#\s*type:\s*ignore(?!\[)/, severity: "medium", what: "bare `# type: ignore` silences every type error" },
      { kind: "type-ignore", re: /#\s*type:\s*ignore\[/, severity: "low", what: "`# type: ignore[...]` suppresses a type error" },
      { kind: "pyright-ignore", re: /#\s*pyright:\s*ignore/, severity: "low", what: "`# pyright: ignore` suppresses a type error" },
      { kind: "no-cover", re: /#\s*pragma:\s*no\s*cover/, severity: "low", what: "`# pragma: no cover` hides code from coverage" },
      { kind: "test-skip", re: /@(?:pytest\.mark\.skip|unittest\.skip)\b(?!if)|\bpytest\.skip\(/, severity: "low", what: "a test is skipped unconditionally" },
      { kind: "test-xfail", re: /@pytest\.mark\.xfail\b/, severity: "low", what: "a test is expected to fail" },
  ],
  // `reads`: group 1 names a variable read; `defaults`: a read with a fallback, the fallback in group `v` (config-in-code).
  env: {
    reads: [/os\.(?:environ\.get|getenv)\(\s*["']([A-Z][A-Z0-9_]*)["']/g, /environ\[["']([A-Z][A-Z0-9_]*)["']\]/g],
    defaults: [
      /(?:os\.environ|(?<![\w.])environ)\.get\(\s*["']([A-Z][A-Z0-9_]*)["']\s*,\s*(["'])(?<v>[^"']*)\2/g,
      /os\.getenv\(\s*["']([A-Z][A-Z0-9_]*)["']\s*,\s*(["'])(?<v>[^"']*)\2/g,
    ],
  },
  statementEnd: null,
  code: {
    assertStart: /^[ \t]*(?:assert\b|self\.assert\w+\s*\()/gm,
    assign: /^[ \t]*([A-Za-z_]\w*)\s*(?::[^=\n]+)?=(?!=)/gm,
    loop: /\bfor\s+([A-Za-z_]\w*)\s+in\s+/g,
  },
  reads: {
    read: /\.read_(?:text|bytes)\s*\(|\bopen\s*\(|\bread_text\s*\(/,
    negated: /\bnot\s+in\b|^\s*assert\s+not\b|\bassertNot\w*|\bassertFalse\b|==\s*-1\b/,
  },
  gates: {
    sites: [
      { re: /\bskipif\s*\(\s*/g, end: (s, from) => s.indexOf(":", from) },
      { re: /\bif\s+(?=[^\n]*:\s*(?:\n\s*)?pytest\.skip\()/g, end: (s, from) => s.indexOf(":", from) },
    ],
    prepare: (expr, mark) => membership(unimport(expr), mark),
    envMark: (expr, name, mark) => expr.replace(new RegExp(`os\\.(?:environ\\.get|getenv)\\(\\s*["']${name}["'][^)]*\\)|os\\.environ\\[["']${name}["']\\]`, "g"), mark + name),
    gated,
    imports(line) {
      const out = [];
      const from = /^\s*from\s+([\w.]+)\s+import\s+\(?([\w\s,]+)/.exec(line);
      if (from) out.push({ module: from[1].split(".").pop(), names: from[2].split(",").map((n) => n.trim().split(/\s+/)[0]) });
      for (const m of line.matchAll(/__import__\(\s*["']([\w.]+)["']\s*\)\.(\w+)/g)) out.push({ module: m[1].split(".").pop(), names: [m[2]] });
      return out;
    },
  },
  tests: {
    definitions: DEFINITIONS,
    assertion: String.raw`\bassert\b|\bpytest\.(?:raises|warns|fail)\b|\bself\.assert\w*\s*\(|\.assert_\w+\s*\(|\bself\.fail\s*\(`,
    bodies,
  },
  equality: (as) => {
    const m = /^assert\s+(.+?)\s*==\s*(.+?)\s*(?:,\s*["f].*)?$/s.exec(as.code.trim());
    return m ? [m[1], m[2]] : null;
  },
  golden: { cond: /\bif\s+[^\n]*\bnot\s+(?:os\.path\.exists\(\s*)?([\w.]+?)(?:\.exists\(\)|\))/g, write: /\.write_(?:text|bytes)\s*\(|\bjson\.dump\s*\(|\bopen\([^)]*["'][wa]/ },
  sleeps: [new RegExp(String.raw`\b(?:time\.sleep|asyncio\.sleep|sleep)\s*\(\s*(${NONZERO})\s*\)`, "g")],
  modules: {
    imports,
    relative,
    // `from pkg import mod` may import a module, not a name: name `pkg.mod` too.
    specifiers(line, base) {
      const from = /^\s*from\s+([\w.]+)\s+import\s+\(?([\w\s,]+)/.exec(line);
      return from ? [...base, ...from[2].split(",").filter((n) => n.trim()).map((n) => `${from[1]}.${n.trim().split(/\s+/)[0]}`)] : base;
    },
    tail: (spec) => spec.replace(/\./g, "/").replace(/^\/+/, ""),
    // Module level only: an import inside a function or `if TYPE_CHECKING:` is how a cycle is broken.
    isStatic: (line) => /^(?:from|import)\s/.test(line),
    resolve,
  },
  mutate: {
    blockStart: /^(?:def|class|if|elif|else|for|while|with|try|except|finally|import|from|global|nonlocal|pass|break|continue|yield|async|await\s+\w+\s*$|@|#|\)|\]|\}|"""|''')/,
    guard: (indent, body) => (/[:,\\]$/.test(body) || /^\w+\s*:/.test(body) ? null : `${indent}if False: ${body}`),
    discard(line) {
      const m = /^(\s*)([\w.]+)\s*=\s*([^=].*?)\s*$/.exec(line);
      return m && { indent: m[1], name: m[2], rhs: m[3], text: `${m[1]}${m[3]}` };
    },
  },
  dispatch: {
    compare: [
      { re: new RegExp(String.raw`(?<![\w.])${SUBJECT}\s*(?:[!=]=|\bis\b(?:\s+not)?)\s*${TAG}`, "g"), pick: (m) => ({ subject: m[1], value: m[3] ?? m[4] }) },
      { re: new RegExp(String.raw`${TAG_FIRST}\s*[!=]=\s*${SUBJECT}(?![\w(])`, "g"), pick: (m) => ({ subject: m[4], value: m[2] ?? m[3] }) },
    ],
    // `x.kind in ("a", "b")`: every literal in the tuple is a case.
    within: { re: new RegExp(String.raw`(?<![\w.])${SUBJECT}\s+(?:not\s+)?in\s+[([{]([^)\]}\n]*)[)\]}]`, "g"), pick: (m) => ({ subject: m[1], list: m[2] }), values: /["']([A-Za-z_][\w.:/-]{0,39})["']/g },
    // `{"s3": 443, "sftp": 22}` — a per-member table.
    table: {
      open: /(?:[=(,:[]|\breturn)\s*\{/g,
      key: /\s*(["'])([A-Za-z_][\w.:/-]{0,39})\1\s*:/y,
      shapes: [
        ["string", /\s*[rbuf]?["']/y], ["number", /\s*-?\d/y], ["regex", /\s*re\.compile\(/y], ["array", /\s*[[(]/y],
        ["object", /\s*\{/y], ["function", /\s*lambda\b/y], ["bool", /\s*(?:True|False|None)\b/y],
      ],
    },
    switches: { head: new RegExp(String.raw`^([ \t]*)match\s+${SUBJECT}\s*:`, "gm"), subject: (m) => m[2], cases: new RegExp(String.raw`^[ \t]+case\s+${TAG_FIRST}`, "gm"), value: (m) => m[2] ?? m[3], blocks: "indent" },
    lookup: new RegExp(String.raw`[\w\])]\s*\[\s*${SUBJECT}\s*\]|\.get\(\s*${SUBJECT}\s*[,)]`, "g"),
    ignoreBefore: /\b(?:type|isinstance)\s*\(\s*$/,
    environment: /^os\.environ\b/,
  },
};
