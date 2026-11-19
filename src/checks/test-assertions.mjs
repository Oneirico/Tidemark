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
import { functionsOf } from "./functions.mjs";
import { packOf } from "../lang/index.mjs";

const TRIVIAL = /\.(?:toBeDefined|toBeTruthy|toBeInstanceOf)\(\s*[\w.]*\s*\)|\bassert\s+True\b|\bassert\.ok\(\s*true\s*\)|\bexpect\(\s*true\s*\)/g;

const EXPRESSION_ARROW = /^\s*(?:export\s+)?(?:const|let)\s+([A-Za-z_$][\w$]*)\s*(?::[^=]+)?=\s*(?:async\s*)?(?:\([^()]*\)|[A-Za-z_$][\w$]*)\s*(?::\s*[^=]+)?=>\s*([^{\s].*)$/;
const escapeRe = (s) => s.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");

/** The assertion pattern for a file: the language's own, configured helpers, and local helpers that assert. */
function assertionPattern(file, base) {
  const fns = functionsOf(file)
    .filter((f) => f.name !== "<anonymous>" && !/^test/.test(f.name))
    .map((f) => ({ name: f.name, body: file.structure.slice(f.line - 1, f.end).join("\n") }));
  // Expression-bodied arrows have no braces for the finder: `const named = (…) => assert.ok(…)`.
  for (const line of packOf(file).tests?.expressionArrows ? file.structure : []) {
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
  perFile: true,
  run({ files }, settings) {
    const extra = (settings.assertions ?? []).map((a) => `\\b(?:${a})\\s*\\(`);
    const out = [];
    for (const file of files) {
      const tests = packOf(file).tests;
      if (!file.isTest || !tests?.bodies) continue;
      const assert = assertionPattern(file, [tests.assertion, ...extra]);
      for (const t of tests.bodies(file)) {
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
