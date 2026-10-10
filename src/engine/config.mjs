// A repository's settings for Tidemark: `.tidemark/config.json` at its root.
// Everything that names the repository — its domains, its layers, its paths —
// lives there, never in Tidemark's code. Missing file = the defaults.
import { readFileSync, existsSync } from "node:fs";
import { join } from "node:path";
import { DEFAULT_TEST_GLOBS, DEFAULT_TOOLING_GLOBS, DEFAULT_EXCLUDE_GLOBS } from "./files.mjs";

export const CONFIG_DIR = ".tidemark";
export const CONFIG_FILE = "config.json";
export const BASELINE_FILE = "baseline.json";

const KNOWN_KEYS = new Set(["$schema", "ownDomains", "exclude", "tests", "tooling", "checks"]);

export class ConfigError extends Error {}

/**
 * Lists in the file EXTEND the defaults (`exclude`, `tests`, `tooling`) unless
 * the list starts with "!defaults", which replaces them — the common case is
 * adding a path, and forgetting the defaults would silently scan node_modules'
 * neighbours.
 */
function mergeList(defaults, given) {
  if (!given) return defaults;
  if (!Array.isArray(given)) throw new ConfigError("exclude/tests/tooling must be arrays of globs");
  return given[0] === "!defaults" ? given.slice(1) : [...defaults, ...given];
}

export function loadConfig(root) {
  const path = join(root, CONFIG_DIR, CONFIG_FILE);
  let file = {};
  if (existsSync(path)) {
    try {
      file = JSON.parse(readFileSync(path, "utf8"));
    } catch (e) {
      throw new ConfigError(`${CONFIG_DIR}/${CONFIG_FILE}: ${e.message}`);
    }
  }
  for (const k of Object.keys(file)) {
    if (!KNOWN_KEYS.has(k)) throw new ConfigError(`${CONFIG_DIR}/${CONFIG_FILE}: unknown key "${k}"`);
  }
  return {
    ownDomains: file.ownDomains ?? [],
    exclude: mergeList(DEFAULT_EXCLUDE_GLOBS, file.exclude),
    tests: mergeList(DEFAULT_TEST_GLOBS, file.tests),
    tooling: mergeList(DEFAULT_TOOLING_GLOBS, file.tooling),
    checks: file.checks ?? {},
  };
}

/** A check's own settings, or false when the config switches it off. */
export function checkSettings(config, id) {
  const s = config.checks[id];
  if (s === false) return false;
  return s && typeof s === "object" ? s : {};
}
