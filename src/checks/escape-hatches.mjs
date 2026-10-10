// Every way to make a gate pass without satisfying it: a suppressed lint, an
// ignored type, a skipped test, an `any`. Each is a decision someone deferred.
// Counted per file and kind, and ratcheted like everything else — the count
// may only fall. Tests ARE scanned: a skipped test lives in a test file.
//
// A hatch that says why it exists (`# noqa: E501 — vendored`, an env-gated
// skip naming its variable) is still counted, but a bare one is worse: it is
// medium, the rest low.

const HATCHES = {
  py: [
    { kind: "noqa-bare", re: /#\s*noqa(?!\s*:)/i, severity: "medium", what: "bare `# noqa` silences every rule on the line" },
    { kind: "noqa", re: /#\s*noqa\s*:/i, severity: "low", what: "`# noqa:` suppresses a lint rule" },
    { kind: "type-ignore-bare", re: /#\s*type:\s*ignore(?!\[)/, severity: "medium", what: "bare `# type: ignore` silences every type error" },
    { kind: "type-ignore", re: /#\s*type:\s*ignore\[/, severity: "low", what: "`# type: ignore[...]` suppresses a type error" },
    { kind: "pyright-ignore", re: /#\s*pyright:\s*ignore/, severity: "low", what: "`# pyright: ignore` suppresses a type error" },
    { kind: "no-cover", re: /#\s*pragma:\s*no\s*cover/, severity: "low", what: "`# pragma: no cover` hides code from coverage" },
    { kind: "test-skip", re: /@(?:pytest\.mark\.skip|unittest\.skip)\b(?!if)|\bpytest\.skip\(/, severity: "low", what: "a test is skipped unconditionally" },
    { kind: "test-xfail", re: /@pytest\.mark\.xfail\b/, severity: "low", what: "a test is expected to fail" },
  ],
  js: [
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
  jl: [
    { kind: "test-skip", re: /@test_skip\b/, code: true, severity: "low", what: "a test is skipped" },
    { kind: "test-broken", re: /@test_broken\b/, code: true, severity: "low", what: "a test is marked broken" },
  ],
  sh: [
    { kind: "shellcheck-disable", re: /#\s*shellcheck\s+disable=/, severity: "low", what: "a shellcheck rule is suppressed" },
  ],
};

// A comment-borne hatch counts only where the match sits in a comment — the
// blanked copy has spaces there — so a string that merely MENTIONS a hatch
// (this file's own messages, a docs generator) is not one.
// A code-borne hatch is matched on the structure view, where string contents
// are blanked: `"it.only("` in a fixture string is text, not a focused test.
function hit(h, raw, code, structure) {
  if (h.code) return h.re.test(structure);
  const m = h.re.exec(raw);
  if (!m) return false;
  const at = m.index + m[0].search(/\S/);
  return code.length <= at || code[at] === " ";
}

export default {
  id: "escape-hatches",
  title: "Escape hatches are counted",
  practice: "open-practices: automate-coding-standards; agent-written code takes the shortest path to green",
  description: "Lint and type suppressions, skipped and focused tests, `any` — counted per file, ratcheted so the count only falls.",
  settings: {
    ignore: {
      type: "array",
      items: { enum: [...new Set(Object.values(HATCHES).flat().map((h) => h.kind))].sort() },
      description: "Hatch kinds this repository does not count.",
    },
  },
  run({ files }, settings) {
    const ignoreKinds = new Set(settings.ignore ?? []);
    const out = [];
    for (const file of files) {
      const hatches = (HATCHES[file.lang] ?? []).filter((h) => !ignoreKinds.has(h.kind));
      if (!hatches.length) continue;
      file.raw.forEach((raw, i) => {
        for (const h of hatches) {
          if (!hit(h, raw, file.code[i] ?? "", file.structure[i] ?? "")) continue;
          out.push({ rule: h.kind, severity: h.severity, file: file.rel, line: i + 1, key: h.kind, message: h.what });
        }
      });
    }
    return out;
  },
};
