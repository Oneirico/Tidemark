// Every way to make a gate pass without satisfying it: a suppressed lint, an
// ignored type, a skipped test, an `any`. Each is a decision someone deferred.
// Counted per file and kind, and ratcheted like everything else — the count
// may only fall. Tests ARE scanned: a skipped test lives in a test file.
//
// A hatch that says why it exists (`# noqa: E501 — vendored`, an env-gated
// skip naming its variable) is still counted, but a bare one is worse: it is
// medium, the rest low.
import { LANGS, packOf } from "../lang/index.mjs";

// What counts as a hatch is each language's (src/lang/, capability `hatches`).
const HATCHES = Object.values(LANGS).flatMap((p) => p.hatches ?? []);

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
      items: { enum: [...new Set(HATCHES.map((h) => h.kind))].sort() },
      description: "Hatch kinds this repository does not count.",
    },
  },
  perFile: true,
  run({ files }, settings) {
    const ignoreKinds = new Set(settings.ignore ?? []);
    const out = [];
    for (const file of files) {
      const hatches = (packOf(file).hatches ?? []).filter((h) => !ignoreKinds.has(h.kind));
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
