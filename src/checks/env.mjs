// The environment as an interface. Two rules:
//
//   undeclared        a variable the code reads that the nearest .env.example
//                     never mentions — a knob nobody can find without reading code;
//   outside-boundary  a read outside the files the config names as the config
//                     boundary (`checks.env.boundary`) — config entering the
//                     system everywhere instead of in one place. Off until the
//                     repository names its boundary.
import { existsSync, readFileSync } from "node:fs";
import { join, dirname } from "node:path";
import { matchesAny } from "../engine/glob.mjs";

const READS = {
  js: [/process\.env\.([A-Z][A-Z0-9_]*)/g, /process\.env\[["']([A-Z][A-Z0-9_]*)["']\]/g, /import\.meta\.env\.([A-Z][A-Z0-9_]*)/g],
  py: [/os\.(?:environ\.get|getenv)\(\s*["']([A-Z][A-Z0-9_]*)["']/g, /environ\[["']([A-Z][A-Z0-9_]*)["']\]/g],
  jl: [/ENV\[\s*"([A-Z][A-Z0-9_]*)"\s*\]/g, /(?:get|haskey)\(\s*ENV\s*,\s*"([A-Z][A-Z0-9_]*)"/g],
  sh: [],
};

// Read by every process of the platform; never configuration the app declares.
const PLATFORM = new Set([
  "NODE_ENV", "PATH", "HOME", "PWD", "CI", "TZ", "LANG", "USER", "SHELL", "TMPDIR", "HOSTNAME",
  "NEXT_RUNTIME", "GITHUB_ACTIONS", "PYTHONPATH", "JULIA_PROJECT", "JULIA_NUM_THREADS",
]);
const EXAMPLE_NAMES = [".env.example", ".env.sample", ".env.template"];

export function envReads(line, lang) {
  const names = [];
  for (const re of READS[lang] ?? []) for (const m of line.matchAll(re)) names.push(m[1]);
  return names;
}

function nearestExample(root, rel) {
  for (let d = dirname(rel); ; d = dirname(d)) {
    for (const n of EXAMPLE_NAMES) {
      const p = d === "." ? n : `${d}/${n}`;
      if (existsSync(join(root, p))) return p;
    }
    if (d === "." || d === "/") return null;
  }
}

const declaredCache = new Map();
function declared(root, example) {
  if (!declaredCache.has(example)) {
    const names = new Set();
    for (const line of readFileSync(join(root, example), "utf8").split("\n")) {
      const m = /^\s*#?\s*(?:export\s+)?([A-Z][A-Z0-9_]*)\s*=/.exec(line);
      if (m) names.add(m[1]);
    }
    declaredCache.set(example, names);
  }
  return declaredCache.get(example);
}

export default {
  id: "env",
  title: "The environment is a declared interface",
  practice: "12-factor III (Config); open-practices: separate-config-from-code (allow local overrides)",
  description: "Env vars read but missing from .env.example; env reads outside the configured config boundary.",
  settings: {
    boundary: { type: "array", items: { type: "string" }, description: "The files where configuration enters the system; an env read anywhere else is a finding." },
  },
  run({ root, files }, settings) {
    declaredCache.clear();
    const boundary = settings.boundary ?? null;
    const out = [];
    const reported = new Set();
    for (const file of files) {
      if (file.isTest || file.scope === "tooling") continue;
      const example = nearestExample(root, file.rel);
      file.code.forEach((line, i) => {
        for (const name of envReads(line, file.lang)) {
          if (PLATFORM.has(name) || name.startsWith("npm_")) continue;
          if (boundary && !matchesAny(file.rel, boundary)) {
            out.push({ rule: "outside-boundary", severity: "medium", file: file.rel, line: i + 1, key: name,
              message: `${name} is read outside the config boundary (${boundary.join(", ")})` });
          }
          const where = example ?? "(none)";
          if (reported.has(`${where}|${name}`)) continue;
          if (example && declared(root, example).has(name)) continue;
          reported.add(`${where}|${name}`);
          // Reported against the .env.example (stable across which file happens
          // to read it first), pointing at the first read.
          out.push({ rule: "undeclared", severity: "low", file: example ?? file.rel, line: example ? 0 : i + 1, key: name,
            message: example ? `${name} is read (first at ${file.rel}:${i + 1}) but not listed in ${example}`
              : `${name} is read but no .env.example covers this file` });
        }
      });
    }
    return out;
  },
};
