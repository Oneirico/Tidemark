// A repository's settings for Tidemark: `.tidemark/config.json` at its root.
// Everything that names the repository — its domains, its layers, its paths —
// lives there, never in Tidemark's code. Missing file = the defaults.
import { readFileSync, existsSync } from "node:fs";
import { join } from "node:path";
import { DEFAULT_TEST_GLOBS, DEFAULT_TOOLING_GLOBS, DEFAULT_EXCLUDE_GLOBS } from "./files.mjs";
import { validate } from "./validate.mjs";
import { configSchema } from "./schema.mjs";

export const CONFIG_DIR = ".tidemark";
export const CONFIG_FILE = "config.json";
export const BASELINE_FILE = "baseline.json";

export class ConfigError extends Error {}

/**
 * Lists in the file EXTEND the defaults (`exclude`, `tests`, `tooling`) unless
 * the list starts with "!defaults", which replaces them — the common case is
 * adding a path, and forgetting the defaults would silently scan node_modules'
 * neighbours.
 */
function mergeList(defaults, given) {
  if (!given) return defaults;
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
  // Every key, at every depth: a misspelt setting must not fall back silently
  // to its default — the very habit Tidemark flags in other people's code (#13).
  const errors = validate(file, configSchema());
  if (errors.length) {
    throw new ConfigError(`${CONFIG_DIR}/${CONFIG_FILE}:\n${errors.map((e) => `  ${e}`).join("\n")}`);
  }
  return {
    ownDomains: file.ownDomains ?? [],
    exclude: mergeList(DEFAULT_EXCLUDE_GLOBS, file.exclude),
    tests: mergeList(DEFAULT_TEST_GLOBS, file.tests),
    tooling: mergeList(DEFAULT_TOOLING_GLOBS, file.tooling),
    checks: file.checks ?? {},
    sarif: file.sarif ?? {},
    mutate: file.mutate ?? {},
  };
}

/** A check's own settings, or false when the config switches it off. */
export function checkSettings(config, id) {
  const s = config.checks[id];
  if (s === false) return false;
  return s && typeof s === "object" ? s : {};
}
