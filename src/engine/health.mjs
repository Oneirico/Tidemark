// The health score (#59): one open, explained number per function, 1 to 10,
// from the measures `complexity` and `size` already take. Report-only — it
// adds no finding and gates nothing; the ratchet stays on the findings. The
// formula is the model `tidemark/health@1`, written down in docs/health.md;
// changing it bumps the version and goes in the changelog like a key change.
//
// Per rule whose measure is over its limit:
//
//   points = weight × (1 + log2(measure / limit))
//
// so the first step over a limit costs about its weight, and each doubling
// past it costs the weight again. score = max(1, 10 − Σ points). A function
// under every limit scores 10; a worse measure never raises the score.
import { checkSettings } from "./config.mjs";

export const MODEL = "tidemark/health@1";

// rule -> [the measure it reads, the setting that holds its limit, that setting's check, the default, weight].
// Cyclomatic complexity and nesting weigh most: they are what makes a function
// hard to read; a long parameter list or one dense condition is cheaper to fix.
const RULES = [
  ["cyclomatic", "complexity", "maxComplexity", "complexity", 15, 2],
  ["nesting", "nesting", "maxNesting", "complexity", 4, 2],
  ["bumpy-road", "bumps", "maxBumps", "complexity", 1, 1.5],
  ["function", "lines", "maxFunctionLines", "size", 80, 1.5],
  ["parameters", "params", "maxParameters", "complexity", 5, 1],
  ["conditional", "conditionOperators", "maxConditionOperators", "complexity", 2, 1],
];

const round = (x, places) => Math.round(x * 10 ** places) / 10 ** places;

/**
 * The limits this repository sets, by rule. A rule whose check is off
 * (`"size": false`) has no limit and deducts nothing.
 */
export function limitsOf(config) {
  const out = {};
  for (const [rule, , setting, check, dflt] of RULES) {
    const s = checkSettings(config, check);
    if (s !== false) out[rule] = s[setting] ?? dflt;
  }
  return out;
}

/** One function's score and the deductions that explain it. `m`: its measures. */
export function score(m, limits) {
  const deductions = [];
  let lost = 0;
  for (const [rule, key, , , , weight] of RULES) {
    const limit = limits[rule];
    if (limit === undefined || !(m[key] > limit)) continue;
    const points = weight * (1 + Math.log2(m[key] / limit));
    lost += points;
    deductions.push({ rule, measure: m[key], limit, points: round(points, 2) });
  }
  return { score: round(Math.max(1, 10 - lost), 1), deductions };
}

// A function's weight in a mean is its code lines: a long unhealthy function
// is more of the file than a short one. An empty body still counts once.
const weightOf = (fn) => Math.max(1, fn.lines);
const mean = (fns) => {
  const total = fns.reduce((a, f) => a + weightOf(f), 0);
  return round(fns.reduce((a, f) => a + f.score * weightOf(f), 0) / total, 2);
};

/**
 * Every function's score, per file and for the repository. `measured`:
 * [{ file, key, line, measures }] from the `complexity` check.
 */
export function healthOf(measured, config) {
  if (!measured.length) return null;
  const limits = limitsOf(config);
  const byFile = new Map();
  for (const { file, key, line, measures } of measured) {
    if (!byFile.has(file)) byFile.set(file, []);
    byFile.get(file).push({ key, line, lines: measures.lines, ...score(measures, limits), measures });
  }
  const files = [...byFile].sort(([a], [b]) => a.localeCompare(b)).map(([file, functions]) => ({
    file, min: Math.min(...functions.map((f) => f.score)), mean: mean(functions), functions,
  }));
  const all = files.flatMap((f) => f.functions);
  return { model: MODEL, limits, mean: mean(all), functions: all.length, files };
}

/** The `n` lowest-scoring functions, worst first: what the text report shows. */
export function lowest(health, n) {
  if (!health) return [];
  const all = health.files.flatMap((f) => f.functions.map((fn) => ({ file: f.file, ...fn })));
  return all.sort((a, b) => a.score - b.score || a.file.localeCompare(b.file) || a.key.localeCompare(b.key)).slice(0, n);
}
