// Tests that assert nothing (#22). A test with no assertion passes forever
// and proves only that the code did not throw; generated suites produce them
// — a body that calls the function and stops, or `expect(x).toBeDefined()`
// on a value that was just built.
//
//   none     no assertion in the test's body — medium;
//   trivial  only assertions that cannot fail usefully (`toBeDefined()`,
//            `toBeTruthy()`, `assert True`, `assert.ok(true)`) — low.
//
// JS/TS: the body is the argument list of `it(…)`/`test(…)`; Python: the
// indented body of `def test_…`. Julia's tests ARE assertions (`@test`), so
// there is nothing to check. Helpers that assert on a test's behalf are
// named in `assertions` (`["expectSnapshot", "assertValid\\w*"]`) — and found
// on their own when they live in the test file: a local function whose body
// asserts (`const refused = async (…) => { … assert.match(…) }`) is an
// assertion wherever a test calls it, as is one that calls such a helper.
import { FINDERS } from "./functions.mjs";

const JS_TEST = /(?:^|[^\w.$])(?:it|test)(?:\.(?:each\s*(?:\([^)]*\)|`)|concurrent|serial|failing|only))*\s*\(/g;
const JS_ASSERT = String.raw`\b(?:expect|assert|should|t\.(?:equal|deepEqual|strictEqual|ok|is|not|true|false|throws|rejects|match|like|same|assert)\w*|sinon\.assert)\s*[.(]|\.should\b`;
const PY_ASSERT = String.raw`\bassert\b|\bpytest\.(?:raises|warns|fail)\b|\bself\.assert\w*\s*\(|\.assert_\w+\s*\(|\bself\.fail\s*\(`;
const TRIVIAL = /\.(?:toBeDefined|toBeTruthy|toBeInstanceOf)\(\s*[\w.]*\s*\)|\bassert\s+True\b|\bassert\.ok\(\s*true\s*\)|\bexpect\(\s*true\s*\)/g;

function closeParen(text, open) {
  let depth = 0;
  for (let k = open; k < text.length; k++) {
    if (text[k] === "(") depth++;
    else if (text[k] === ")" && --depth === 0) return k;
  }
  return text.length;
}

function jsTests(file) {
  const text = file.structure.join("\n");
  const code = file.code.join("\n");
  const out = [];
  for (const m of text.matchAll(JS_TEST)) {
    const open = m.index + m[0].length - 1;
    const close = closeParen(text, open);
    const args = text.slice(open + 1, close);
    if (!/=>|function\b/.test(args)) continue; // `it.todo("x")`, `test("x")` — no body to judge
    const name = (/^\s*(["'`])((?:\\.|(?!\1).)*)\1/.exec(code.slice(open + 1, close)) ?? [, , "<unnamed>"])[2];
    out.push({ name, line: text.slice(0, m.index + m[0].length).split("\n").length, body: args });
  }
  return out;
}

function pyTests(file) {
  const out = [];
  const s = file.structure;
  const indentOf = (l) => l.length - l.trimStart().length;
  s.forEach((l, i) => {
    const m = /^(\s*)(?:async\s+)?def\s+(test\w*)\s*\(/.exec(l);
    if (!m) return;
    let end = i + 1;
    while (end < s.length && (s[end].trim() === "" || indentOf(s[end]) > m[1].length)) end++;
    out.push({ name: m[2], line: i + 1, body: s.slice(i + 1, end).join("\n") });
  });
  return out;
}

const EXPRESSION_ARROW = /^\s*(?:export\s+)?(?:const|let)\s+([A-Za-z_$][\w$]*)\s*(?::[^=]+)?=\s*(?:async\s*)?(?:\([^()]*\)|[A-Za-z_$][\w$]*)\s*(?::\s*[^=]+)?=>\s*([^{\s].*)$/;
const escapeRe = (s) => s.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");

/** The assertion pattern for a file: the language's own, configured helpers, and local helpers that assert. */
function assertionPattern(file, base) {
  const fns = FINDERS[file.lang](file.code, file.structure)
    .filter((f) => f.name !== "<anonymous>" && !/^test/.test(f.name))
    .map((f) => ({ name: f.name, body: file.structure.slice(f.line - 1, f.end).join("\n") }));
  // Expression-bodied arrows have no braces for the finder: `const named = (…) => assert.ok(…)`.
  for (const line of file.lang === "js" ? file.structure : []) {
    const m = EXPRESSION_ARROW.exec(line);
    if (m) fns.push({ name: m[1], body: m[2] });
  }
  const parts = [...base];
  for (let pass = 0; pass < 3; pass++) {
    const re = new RegExp(parts.join("|"));
    const helpers = fns.filter((f) => re.test(f.body) && !parts.includes(`\\b${escapeRe(f.name)}\\s*\\(`));
    if (!helpers.length) break;
    parts.push(...helpers.map((f) => `\\b${escapeRe(f.name)}\\s*\\(`));
  }
  return new RegExp(parts.join("|"), "g");
}

export default {
  id: "test-assertions",
  title: "Every test asserts something",
  practice: "open-practices: implement-tdd, build-consistent-testing-strategy",
  description: "Tests with no assertion, or only assertions that cannot fail usefully.",
  settings: {
    assertions: {
      type: "array", items: { type: "string" },
      description: "Regular expressions naming helpers that assert on a test's behalf, e.g. \"expectSnapshot\".",
    },
  },
  run({ files }, settings) {
    const extra = (settings.assertions ?? []).map((a) => `\\b(?:${a})\\s*\\(`);
    const out = [];
    for (const file of files) {
      if (!file.isTest || (file.lang !== "js" && file.lang !== "py")) continue;
      const assert = assertionPattern(file, [file.lang === "js" ? JS_ASSERT : PY_ASSERT, ...extra]);
      for (const t of file.lang === "js" ? jsTests(file) : pyTests(file)) {
        const all = t.body.match(assert) ?? [];
        if (all.length) {
          const trivial = (t.body.match(TRIVIAL) ?? []).length;
          if (trivial < all.length) continue;
          out.push({ rule: "trivial", severity: "low", file: file.rel, line: t.line, key: t.name,
            message: `"${t.name}" asserts only what cannot fail usefully (${t.body.match(TRIVIAL)[0].trim()})` });
        } else {
          out.push({ rule: "none", severity: "medium", file: file.rel, line: t.line, key: t.name,
            message: `"${t.name}" asserts nothing — it passes whatever the code does, as long as it does not throw` });
        }
      }
    }
    return out;
  },
};
