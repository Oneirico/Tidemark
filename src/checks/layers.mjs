// Separation of concerns as a fitness function. The repository declares its
// layers in `.tidemark/config.json`; this check fails an import that crosses
// one the wrong way. Nothing here knows any repository's layers.
//
//   "layers": { "rules": [
//     { "name": "routes do not touch persistence",
//       "files": ["modules/api/src/routes/**"],
//       "forbid": ["^@prisma/client$", "(^|/)db$"],
//       "because": "routes call services; services own the schema" }
//   ]}
//
// `forbid` entries are regular expressions matched against the import
// specifier as written AND, for a relative import, against the path it
// resolves to (repository-relative, extension dropped) — so `../db` and
// `src/db` are the same thing to a rule. A rule about packages rather than
// paths (`"match": "specifier"`) tests the specifier alone.
import { dirname, posix } from "node:path";
import { matchesAny } from "../engine/glob.mjs";

const IMPORTS = {
  js: [
    /\bimport\s+(?:type\s+)?(?:[\w*{}\s,$]+\s+from\s+)?["']([^"']+)["']/g,
    /\bexport\s+(?:type\s+)?[\w*{}\s,$]+\s+from\s+["']([^"']+)["']/g,
    /\b(?:require|import)\(\s*["']([^"']+)["']\s*\)/g,
  ],
  py: [/^\s*from\s+(\.*[\w.]*)\s+import\b/g, /^\s*import\s+([\w.]+(?:\s*,\s*[\w.]+)*)/g],
  jl: [/^\s*(?:using|import)\s+([\w.]+)/g],
  sh: [/^\s*(?:source|\.)\s+["']?([^\s"']+)/g],
};

export function importsOf(line, lang) {
  const out = [];
  for (const re of IMPORTS[lang] ?? []) {
    for (const m of line.matchAll(re)) {
      if (lang === "py" && /^\s*import\s/.test(line)) out.push(...m[1].split(",").map((s) => s.trim()));
      else out.push(m[1]);
    }
  }
  return out;
}

/** A relative import as a repository path (extension and `/index` dropped); null for a package. */
export function resolveImport(spec, fileRel, lang) {
  if (lang === "py" && spec.startsWith(".")) {
    const dots = spec.match(/^\.+/)[0].length;
    let dir = dirname(fileRel);
    for (let i = 1; i < dots; i++) dir = dirname(dir);
    return posix.join(dir, spec.slice(dots).replace(/\./g, "/"));
  }
  if (spec.startsWith("./") || spec.startsWith("../")) {
    return posix.normalize(posix.join(dirname(fileRel), spec)).replace(/\.(?:[cm]?[jt]sx?)$/, "").replace(/\/index$/, "");
  }
  return null;
}

function compile(rules) {
  return rules.map((r, n) => {
    if (!r.files?.length || !r.forbid?.length) {
      throw new Error(`checks.layers.rules[${n}] needs "files" and "forbid"`);
    }
    if (r.match && !["both", "specifier", "path"].includes(r.match)) {
      throw new Error(`checks.layers.rules[${n}].match must be "both", "specifier" or "path"`);
    }
    return { ...r, name: r.name ?? `rule ${n + 1}`, match: r.match ?? "both", forbid: r.forbid.map((f) => new RegExp(f)) };
  });
}

export default {
  id: "layers",
  title: "Layers are kept apart",
  practice: "open-practices: follow-functional-core-imperative-shell, reduce-coupling-between-abstractions, refactoring-to-clean-architecture",
  description: "Imports that cross a layer boundary the repository declares in its config.",
  settings: {
    rules: {
      type: "array",
      items: {
        type: "object",
        required: ["files", "forbid"],
        properties: {
          name: { type: "string" },
          files: { type: "array", items: { type: "string" }, description: "Globs: the files the rule governs." },
          except: { type: "array", items: { type: "string" } },
          forbid: { type: "array", items: { type: "string" }, description: "Regular expressions over the import specifier and its resolved path." },
          match: { enum: ["both", "specifier", "path"] },
          because: { type: "string" },
        },
        additionalProperties: false,
      },
    },
  },
  run({ files }, settings) {
    const rules = compile(settings.rules ?? []);
    if (!rules.length) return [];
    const out = [];
    for (const file of files) {
      if (file.isTest) continue;
      const applicable = rules.filter((r) => matchesAny(file.rel, r.files) && !matchesAny(file.rel, r.except ?? []));
      if (!applicable.length) continue;
      file.code.forEach((line, i) => {
        for (const spec of importsOf(line, file.lang)) {
          const resolved = resolveImport(spec, file.rel, file.lang);
          for (const r of applicable) {
            const subjects = [r.match !== "path" && spec, r.match !== "specifier" && resolved].filter(Boolean);
            if (!r.forbid.some((re) => subjects.some((x) => re.test(x)))) continue;
            out.push({ rule: "forbidden-import", severity: "high", file: file.rel, line: i + 1, key: `${r.name}|${spec}`,
              message: `imports ${spec} — ${r.name}${r.because ? ` (${r.because})` : ""}` });
          }
        }
      });
    }
    return out;
  },
};
