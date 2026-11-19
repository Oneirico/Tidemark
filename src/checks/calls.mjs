// Call boundaries (#17). `layers` governs imports; many boundaries are about
// calls instead — `fetch(` is a global, `os.environ` comes with an import
// every module has, `prisma.` arrives through a shared client. The
// repository names a call pattern and the files allowed to make it; a call
// anywhere else is a finding.
//
//   "calls": { "rules": [
//     { "name": "outbound HTTP only through clients", "pattern": "\\bfetch\\(",
//       "allowedIn": ["**/*Client.ts"], "languages": ["js"],
//       "because": "each fetch elsewhere is a request-forgery surface to review" }
//   ]}
//
// Matched on the structure view: a pattern in a comment or inside a string
// is not a call.
import { matchesAny } from "../engine/glob.mjs";
import { LANGS } from "../lang/index.mjs";

const LANGUAGES = Object.keys(LANGS);

function compile(rules) {
  return rules.map((r, n) => ({ ...r, name: r.name ?? `rule ${n + 1}`, re: new RegExp(r.pattern, "g") }));
}

export default {
  id: "calls",
  title: "Calls stay inside their boundary",
  practice: "open-practices: reduce-coupling-between-abstractions, decouple-from-third-parties",
  description: "A call pattern the repository allows only in named files, made somewhere else.",
  settings: {
    rules: {
      type: "array",
      items: {
        type: "object",
        required: ["pattern", "allowedIn"],
        properties: {
          name: { type: "string" },
          pattern: { type: "string", description: "A regular expression over code (comments and string contents blanked)." },
          allowedIn: { type: "array", items: { type: "string" }, description: "Globs: the only files that may make the call." },
          languages: { type: "array", items: { enum: LANGUAGES } },
          severity: { enum: ["high", "medium", "low"] },
          because: { type: "string" },
        },
        additionalProperties: false,
      },
    },
  },
  perFile: true,
  run({ files }, settings) {
    const rules = compile(settings.rules ?? []);
    if (!rules.length) return [];
    const out = [];
    for (const file of files) {
      if (file.isTest) continue;
      const applicable = rules.filter((r) => (!r.languages || r.languages.includes(file.lang)) && !matchesAny(file.rel, r.allowedIn));
      if (!applicable.length) continue;
      file.structure.forEach((line, i) => {
        for (const r of applicable) {
          for (const m of line.matchAll(r.re)) {
            out.push({ rule: "outside-boundary", severity: r.severity ?? "medium", file: file.rel, line: i + 1,
              key: `${r.name}|${m[0]}`, message: `${m[0].trim()} — ${r.name}${r.because ? ` (${r.because})` : ""}` });
          }
        }
      });
    }
    return out;
  },
};
