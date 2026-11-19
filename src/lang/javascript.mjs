// TypeScript and JavaScript, for the checks that know a language through a
// pack (index.mjs names the capabilities).
import { statementEnd, closeParen, argEnd, countIn, relativeModule } from "./spans.mjs";
import functions from "./javascript-functions.mjs";
import health from "./javascript-health.mjs";
import errors from "./javascript-errors.mjs";

// it(…), test(…), it.each(…)(…), test.concurrent(…) — not describe(): a group is not a test.
const DEFINITIONS = /(?:^|[^\w.$])(?:it|test)(?:\.(?:each\s*(?:\([^)]*\)|`)|concurrent|serial|failing|skip|only|todo))*\s*\(/g;
const IMPORTS = [
  /\bimport\s+(?:type\s+)?(?:[\w*{}\s,$]+\s+from\s+)?["']([^"']+)["']/g,
  /\bexport\s+(?:type\s+)?[\w*{}\s,$]+\s+from\s+["']([^"']+)["']/g,
  /\b(?:require|import)\(\s*["']([^"']+)["']\s*\)/g,
];

// `const read = (p) =>` with an expression body, on its line or the next:
// the function finder sees only braced bodies.
const ARROW = /(?:const|let)\s+([A-Za-z_$][\w$]*)\s*(?::[^=\n]+)?=\s*(?:async\s*)?(?:\([^()]*\)|[A-Za-z_$][\w$]*)\s*(?::\s*[^=\n]+?)?=>\s*/g;

/** How many tests a `skip:` at `at` holds back — the enclosing test, or every test in a `describe`. */
function gated(file, t, at) {
  const calls = [...t.structure.slice(0, at).matchAll(/(?:^|[^\w.$])(test|it|describe|suite)(?:\.\w+)*\s*\(/g)];
  for (let i = calls.length - 1; i >= 0; i--) {
    const open = calls[i].index + calls[i][0].length - 1;
    const close = closeParen(t.structure, open);
    if (close < at) continue;
    if (calls[i][1] === "test" || calls[i][1] === "it") return 1;
    return countIn(t.structure.slice(open, close).split("\n"), DEFINITIONS) || 1;
  }
  return 1;
}

/** The two sides of `assert.equal(a, b)` / `expect(a).toBe(b)`; `args` splits a call's arguments. */
function equality(as, t, args) {
  const eq = /^assert\.(?:equal|strictEqual|deepEqual|deepStrictEqual)\s*\(/.exec(as.code);
  if (eq) return args(t, as.at + eq[0].length - 1).list.slice(0, 2);
  const ex = /^expect\s*\(/.exec(as.code);
  if (!ex) return null;
  const actual = args(t, as.at + ex[0].length - 1);
  const m = /^\s*\.(?:toBe|toEqual|toStrictEqual)\s*\(/.exec(t.structure.slice(actual.end + 1));
  if (!m) return null;
  return [actual.list[0], args(t, actual.end + m[0].length).list[0] ?? ""];
}

const TEST = /(?:^|[^\w.$])(?:it|test)(?:\.(?:each\s*(?:\([^)]*\)|`)|concurrent|serial|failing|only))*\s*\(/g;

/** Every `it(…)` / `test(…)` with a body: { name, line, body (structure view) }. */
function bodies(file) {
  const text = file.structure.join("\n");
  const code = file.code.join("\n");
  const out = [];
  for (const m of text.matchAll(TEST)) {
    const open = m.index + m[0].length - 1;
    const close = closeParen(text, open);
    const args = text.slice(open + 1, close);
    if (!/=>|function\b/.test(args)) continue; // `it.todo("x")`, `test("x")` — no body to judge
    const name = (/^\s*(["'`])((?:\\.|(?!\1).)*)\1/.exec(code.slice(open + 1, close)) ?? [, , "<unnamed>"])[2];
    out.push({ name, line: text.slice(0, m.index + m[0].length).split("\n").length, body: args });
  }
  return out;
}

const NONZERO = String.raw`(?!0\s*[,)])[\w$.]+`;
const SUBJECT = String.raw`((?:[A-Za-z_$][\w$]*\??\.)*[A-Za-z_$][\w$]*)`;
// A tag: a short identifier-like string, or an enum member (`SyntaxKind.Identifier`). `q` is its quote's group.
const TAG = (q) => String.raw`(?:(["'\x60])([A-Za-z_][\w.:/-]{0,39})` + `\\${q}` + String.raw`|([A-Z]\w*\.[A-Za-z_]\w*))`;

export default {
  id: "js",
  extensions: [".ts", ".tsx", ".js", ".jsx", ".mjs", ".cjs", ".mts", ".cts"],
  // `special`: the characters that can start a comment, string or regex (comments.mjs).
  syntax: {
    quotes: ["`", '"', "'"], multiline: ["`"], line: "//", block: ["/*", "*/"], regex: true, special: /[`"'/]/g,
    lineCommentAt: (src, i) => src[i - 1] !== ":", // `https://` is not a comment
  },
  functions,
  health,
  errors,
  stubs: { notImplemented: /\bthrow\s+new\s+Error\(\s*(["'`])\s*(?:not\s+implemented|todo|unimplemented)\b/i },
  // Ways to make a gate pass without satisfying it (escape-hatches); `code: true` matches the structure view.
  hatches: [
      { kind: "eslint-disable-file", re: /\/\*\s*eslint-disable(?!-)(?:\s|\*\/)/, severity: "medium", what: "`eslint-disable` without `-next-line` switches rules off for the rest of the file" },
      { kind: "eslint-disable", re: /eslint-disable-(?:next-)?line/, severity: "low", what: "`eslint-disable-line` suppresses a lint rule" },
      { kind: "ts-nocheck", re: /@ts-nocheck/, severity: "high", what: "`@ts-nocheck` turns the type checker off for the file" },
      { kind: "ts-ignore", re: /@ts-ignore/, severity: "medium", what: "`@ts-ignore` silences a type error, and keeps silencing it after it is fixed" },
      { kind: "ts-expect-error", re: /@ts-expect-error/, severity: "low", what: "`@ts-expect-error` suppresses a type error" },
      { kind: "any", re: /(?::\s*any\b(?![\w-])|\bas\s+any\b|<any>)/, code: true, severity: "low", what: "`any` opts out of the type system" },
      { kind: "test-skip", re: /\b(?:it|test|describe)\.skip\(|\b(?:xit|xdescribe|xtest)\(|\{\s*skip:\s*true/, code: true, severity: "low", what: "a test is skipped" },
      { kind: "test-only", re: /\b(?:it|test|describe)\.only\(/, code: true, severity: "high", what: "`.only` silently skips every other test in the file" },
      { kind: "no-cover", re: /(?:istanbul|c8|v8)\s+ignore/, severity: "low", what: "code hidden from coverage" },
  ],
  // `reads`: group 1 names a variable read; `defaults`: a read with a fallback, the fallback in group `v` (config-in-code).
  env: {
    reads: [/process\.env\.([A-Z][A-Z0-9_]*)/g, /process\.env\[["']([A-Z][A-Z0-9_]*)["']\]/g, /import\.meta\.env\.([A-Z][A-Z0-9_]*)/g],
    defaults: [
      /process\.env\.([A-Z][A-Z0-9_]*)\s*(?:\?\?|\|\|)\s*(["'`])(?<v>[^"'`]*)\2/g,
      /process\.env\[["']([A-Z][A-Z0-9_]*)["']\]\s*(?:\?\?|\|\|)\s*(["'`])(?<v>[^"'`]*)\2/g,
    ],
  },
  statementEnd: ";",
  code: {
    assertStart: /(?:^|[^\w.$])(?:assert(?:\.\w+)?|expect)\s*\(/g,
    assign: /(?:^|[;{}\n])[ \t]*(?:export\s+)?(?:const|let|var)?\s*([A-Za-z_$][\w$]*)\s*(?::[^=\n;]+)?=(?![=>])/g,
    loop: /\bfor\s*\(\s*(?:const|let|var)\s+([A-Za-z_$][\w$]*)\s+of\s+/g,
  },
  reads: {
    read: /\breadFile(?:Sync)?\s*\(/,
    negated: /\bdoesNotMatch\b|\bnot(?:Strict|Deep)*Equal\b|\.not\.|(?<![\w$])!\s*[\w$./\\]|,\s*false\s*\)|\btoBe\(\s*false\s*\)|\btoBeFalsy\b|===?\s*-1\b/,
    expressionFunctions(t) {
      const out = [];
      for (const m of t.structure.matchAll(ARROW)) {
        const from = m.index + m[0].length;
        if (t.structure[from] !== "{") out.push({ name: m[1], body: t.code.slice(from, statementEnd(t.structure, from, ";")) });
      }
      return out;
    },
  },
  gates: {
    sites: [
      { re: /\bskip\s*:\s*/g, end: argEnd },
      { re: /\.skipIf\s*\(\s*/g, end: argEnd },
      { re: /\bif\s*\((?=[^\n]*\)\s*\{?\s*(?:return\s+)?\w+\.skip\()/g, end: (s, from) => s.indexOf("\n", from) },
    ],
    envMark: (expr, name, mark) => expr.replace(new RegExp(`process\\.env(?:\\.${name}\\b|\\[["']${name}["']\\])|import\\.meta\\.env\\.${name}\\b`, "g"), mark + name),
    gated,
    imports(line) {
      const m = /\bimport\s*\{([^}]*)\}\s*from\s*["']([^"']+)["']/.exec(line);
      return m ? [{ module: m[2], names: m[1].split(",").map((n) => n.trim().split(/\s+/)[0]) }] : [];
    },
  },
  tests: {
    definitions: DEFINITIONS,
    assertion: String.raw`\b(?:expect|assert|should|t\.(?:equal|deepEqual|strictEqual|ok|is|not|true|false|throws|rejects|match|like|same|assert)\w*|sinon\.assert)\s*[.(]|\.should\b`,
    bodies,
    expressionArrows: true,
  },
  equality,
  golden: { cond: /\bif\s*\([^\n]*!\s*(?:fs\.)?existsSync\(\s*([\w$.]+)/g, write: /\bwriteFile(?:Sync)?\s*\(/ },
  sleeps: [
    new RegExp(String.raw`new\s+Promise\s*\(\s*\(?\s*([\w$]+)\s*\)?\s*=>\s*setTimeout\(\s*\1\s*,\s*(${NONZERO})\s*\)`, "g"),
    new RegExp(String.raw`\b(?:waitForTimeout|sleep|delay)\s*\(\s*(${NONZERO})\s*\)`, "g"),
    new RegExp(String.raw`\bawait\s+setTimeout\s*\(\s*(${NONZERO})\s*[,)]`, "g"),
  ],
  modules: {
    imports: (line) => IMPORTS.flatMap((re) => [...line.matchAll(re)].map((m) => m[1])),
    relative: relativeModule,
    // `} from "./x"` closes an import spread over lines.
    specifiers: (line, base) => (base.length ? base : [...line.matchAll(/^\s*\}?\s*from\s*["']([^"']+)["']/g)].map((m) => m[1])),
    tail: (spec) => spec.replace(/^[@~#]\//, "").replace(/^\/+/, ""),
    // Bound at load time: `import … from`, `export … from` — not `import type`, erased at compile time.
    isStatic: (line) => /^\s*(?:import|export)\b/.test(line) && !/^\s*(?:import|export)\s+type\b/.test(line),
    resolve: (spec, fromRel) => relativeModule(spec, fromRel),
  },
  mutate: {
    blockStart: /^(?:\}|\)|\]|<|\/[/*]|\*|import\b|export\s+(?:default\s+)?(?:function|class|interface|type|const\s+enum)\b|(?:const|let|var|function|class|interface|type|enum|case|default|else|if|for|while|do|switch|try|catch|finally|break|continue)\b)/,
    guard: (indent, body) => (body.endsWith(";") ? `${indent}if (false) ${body}` : null),
    discard(line) {
      const m = /^(\s*)([\w$.]+)\s*=\s*([^=].*?);\s*$/.exec(line);
      return m && { indent: m[1], name: m[2], rhs: m[3], text: `${m[1]}void (${m[3]});` };
    },
  },
  dispatch: {
    // On the code view: `x.kind === "a"`, `"a" !== x.kind`, `node.kind === SyntaxKind.Identifier`.
    compare: [
      { re: new RegExp(String.raw`(?<![\w$.])${SUBJECT}\s*[!=]==?\s*${TAG(2)}`, "g"), pick: (m) => ({ subject: m[1], value: m[3] ?? m[4] }) },
      { re: new RegExp(String.raw`${TAG(1)}\s*[!=]==?\s*${SUBJECT}(?![\w$(])`, "g"), pick: (m) => ({ subject: m[4], value: m[2] ?? m[3] }) },
    ],
    switches: {
      head: new RegExp(String.raw`\bswitch\s*\(\s*${SUBJECT}\s*\)\s*\{`, "g"),
      subject: (m) => m[1],
      cases: new RegExp(String.raw`\bcase\s+${TAG(1)}\s*:`, "g"),
      value: (m) => m[2] ?? m[3],
      blocks: "braces",
    },
    // `["a", "b", "c"].includes(x.kind)`: every literal in the array is a case.
    within: { re: new RegExp(String.raw`\[([^\]\n]*)\]\s*\.includes\(\s*${SUBJECT}\s*\)`, "g"), pick: (m) => ({ subject: m[2], list: m[1] }), values: /["'\x60]([A-Za-z_][\w.:/-]{0,39})["'\x60]/g },
    // `{ s3: 443, sftp: 22 }` — a per-member table, where a value follows `=`, `(`, `,`, `:`, `?`, `[` or `return`.
    // Its values are what each member maps to, all of one shape — `{ city: a.city, n: count(x) }` is a record.
    table: {
      open: /(?:[=(,?[]|(?<!\w\s*):|\breturn)\s*\{/g,
      key: /\s*(?:(["'])([A-Za-z_][\w.:/-]{0,39})\1|([A-Za-z_$][\w$]*))\s*:(?!:)/y,
      shapes: [
        ["string", /\s*["'\x60]/y], ["number", /\s*-?\d/y], ["regex", /\s*(?:\/(?![/*])|new\s+RegExp\b)/y], ["array", /\s*\[/y],
        ["object", /\s*\{/y], ["function", /\s*(?:(?:async\s*)?(?:\([^()]*\)|[\w$]+)\s*=>|function\b)/y], ["bool", /\s*(?:true|false|null)\b/y],
      ],
    },
    lookup: new RegExp(String.raw`[\w$\])]\s*\[\s*${SUBJECT}\s*\]|\.get\(\s*${SUBJECT}\s*\)`, "g"),
    ignoreBefore: /\btypeof\s*\(?\s*$|\binstanceof\s*$/,
    environment: /^(?:process\.env|import\.meta\.env)\b/,
  },
};
