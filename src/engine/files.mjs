// Which files a run looks at, and what it knows about each: language, whether
// it is a test, whether it is tooling or runtime, its raw lines and its lines
// with comments blanked. Read once per run; every check shares the result.
import { readdirSync, readFileSync, statSync } from "node:fs";
import { join, relative, extname, basename, sep } from "node:path";
import { scanSource } from "./comments.mjs";
import { matchesAny } from "./glob.mjs";

export const LANG = {
  ".ts": "js", ".tsx": "js", ".js": "js", ".jsx": "js", ".mjs": "js", ".cjs": "js", ".mts": "js", ".cts": "js",
  ".py": "py", ".jl": "jl", ".sh": "sh", ".bash": "sh",
};

// Never authored source: dependencies, build output, caches, virtualenvs.
const ALWAYS_SKIPPED_DIRS = new Set([
  "node_modules", ".git", "dist", "build", "out", "coverage", ".turbo", ".venv", "venv",
  "__pycache__", ".pytest_cache", ".mypy_cache", ".ruff_cache", "vendor", "site-packages",
]);
const isAlwaysSkipped = (name) => ALWAYS_SKIPPED_DIRS.has(name) || name.startsWith(".next");

export const DEFAULT_TEST_GLOBS = [
  "**/test/**", "**/tests/**", "**/__tests__/**", "**/e2e/**", "**/fixtures/**",
  "*.test.*", "*.spec.*", "test_*.py", "*_test.py", "conftest.py", "*.stories.*",
];
export const DEFAULT_TOOLING_GLOBS = ["dev/**", "scripts/**", "**/scripts/**", "infra/**", "bin/**", "tools/**"];
export const DEFAULT_EXCLUDE_GLOBS = ["docs/**", "openspec/**", "*.d.ts", "*.min.js"];

// A file this large is generated or bundled, not something a person maintains line by line.
const MAX_BYTES = 1024 * 1024;

function* walk(root, dir) {
  let entries;
  try { entries = readdirSync(dir, { withFileTypes: true }); } catch { return; }
  for (const e of entries.sort((a, b) => a.name.localeCompare(b.name))) {
    const p = join(dir, e.name);
    if (e.isDirectory()) {
      if (!isAlwaysSkipped(e.name)) yield* walk(root, p);
    } else if (e.isFile() && LANG[extname(e.name)]) {
      yield p;
    }
  }
}

const toPosix = (p) => p.split(sep).join("/");

function* walkAll(root, dir) {
  let entries;
  try { entries = readdirSync(dir, { withFileTypes: true }); } catch { return; }
  for (const e of entries.sort((a, b) => a.name.localeCompare(b.name))) {
    const p = join(dir, e.name);
    if (e.isDirectory()) { if (!isAlwaysSkipped(e.name) || e.name === ".github") yield* walkAll(root, p); }
    else if (e.isFile()) yield p;
  }
}

/** Text files of any extension matching `globs` (and not excluded): { rel, raw }. */
export function collectText(root, config, globs) {
  const out = [];
  for (const abs of walkAll(root, root)) {
    const rel = toPosix(relative(root, abs));
    if (!matchesAny(rel, globs) || matchesAny(rel, config.exclude) || LANG[extname(abs)]) continue;
    if (statSync(abs).size > MAX_BYTES) continue;
    try {
      out.push({ rel, raw: readFileSync(abs, "utf8").split("\n") });
    } catch (e) {
      // A file the run may not read is skipped, as git would skip it; anything else is a real failure.
      if (e.code !== "EACCES" && e.code !== "EPERM") throw e;
    }
  }
  return out;
}

/** Every source file under `root` the config does not exclude, with what checks need to know. */
export function collectFiles(root, config) {
  const files = [];
  for (const abs of walk(root, root)) {
    const rel = toPosix(relative(root, abs));
    if (matchesAny(rel, config.exclude)) continue;
    if (statSync(abs).size > MAX_BYTES) continue;
    const lang = LANG[extname(abs)];
    let text;
    try { text = readFileSync(abs, "utf8"); } catch { continue; }
    let views = null;
    files.push({
      abs, rel, lang, name: basename(abs),
      isTest: matchesAny(rel, config.tests),
      scope: matchesAny(rel, config.tooling) ? "tooling" : "runtime",
      raw: text.split("\n"),
      // Scanning is the expensive part; done once, on first use.
      get code() { return (views ??= scanSource(text, lang)).code; },
      get structure() { return (views ??= scanSource(text, lang)).structure; },
    });
  }
  return files;
}
