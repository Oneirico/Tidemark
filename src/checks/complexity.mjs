// How tangled a function is, where `size` only says how long (#49). Agents
// break hard-to-read code about twice as often as healthy code, and fix most
// of what they are shown — so each message says what to do, not only what is
// wrong. Five rules, per function, in every language whose pack has `health`:
//
//   cyclomatic   1 + decision points over `maxComplexity` (15, Lizard's CCN);
//   nesting      control blocks nested over `maxNesting` (4, ESLint max-depth);
//   bumpy-road   more than `maxBumps` (1) of the body's top-level statements
//                nest `bumpDepth` (2) deep — each a function waiting to be extracted;
//   parameters   over `maxParameters` (5; ESLint's 3 fails most code wholesale);
//   conditional  one `if`/`while` condition with over `maxConditionOperators`
//                (2) boolean operators.
//
// A nested function is measured on its own: its body is blanked out of the
// one around it. Every rule is measured and keyed by the function's name, so
// a function already over a limit fails again when it gets worse.
//
// Every function's measures, over a limit or not, also go out as a
// `measured` record — not a finding — for the health score (#59).
import { functionsOf } from "./functions.mjs";
import { packOf } from "../lang/index.mjs";
import { texts, lineAt } from "../lang/spans.mjs";

const DEFAULTS = { tests: false, maxComplexity: 15, maxNesting: 4, maxBumps: 1, bumpDepth: 2, maxParameters: 5, maxConditionOperators: 2 };

const count = (text, re) => (text.match(re) ?? []).length;

/** Each function's body as offsets [from, to] in the joined structure view. */
function spans(fns, starts, length) {
  return fns.map((fn) => ({
    fn,
    from: fn.open ?? starts[fn.line - 1],
    to: fn.close ?? (fn.end < starts.length ? starts[fn.end] - 1 : length),
  }));
}

/** `s`'s own body: the text from..to with every function nested in it blanked (newlines kept). */
function ownBody(structure, s, all) {
  const chars = structure.slice(s.from, s.to + 1).split("");
  for (const inner of all) {
    if (inner === s || inner.from <= s.from || inner.to > s.to) continue;
    for (let k = inner.from; k <= inner.to; k++) if (chars[k - s.from] !== "\n") chars[k - s.from] = " ";
  }
  return chars.join("");
}

/**
 * Top-level statements of the body that nest `depth` deep or more. A line at
 * depth 0 starts a statement; a continuing clause (`else`, `catch`) is -1 in
 * the pack's depths, so an `if`/`else` is one statement, not two.
 */
function bumps(lines, depth) {
  let n = 0, deep = false;
  for (const d of lines) {
    if (d === 0) { if (deep) n++; deep = false; }
    else if (d >= depth) deep = true;
  }
  return n + (deep ? 1 : 0);
}

/** What one function measures: { complexity, nesting, bumps, params, conditions: [{ line, operators }] }. */
function measure(health, body, s, starts, limits) {
  const { max, lines } = health.depths(body);
  return {
    complexity: 1 + count(body, health.decisions),
    nesting: max,
    bumps: bumps(lines, limits.bumpDepth),
    params: s.fn.params ?? 0,
    conditions: health.conditions(body).map((c) => ({ line: lineAt(starts, s.from + c.at), operators: count(c.text, health.booleans) })),
  };
}

function findingsOf(file, fn, m, limits) {
  const out = [];
  const at = (rule, severity, measured, message, line = fn.line) =>
    out.push({ rule, severity, file: file.rel, line, key: fn.name, measure: measured, message });
  const name = `${fn.name}()`;
  if (m.complexity > limits.maxComplexity) {
    at("cyclomatic", "medium", m.complexity, `${name} has cyclomatic complexity ${m.complexity} (limit ${limits.maxComplexity}) — extract branches into named functions, or turn a chain of cases into a table`);
  }
  if (m.nesting > limits.maxNesting) {
    at("nesting", "medium", m.nesting, `${name} nests control blocks ${m.nesting} deep (limit ${limits.maxNesting}) — return early, or extract the inner block into a function`);
  }
  if (m.bumps > limits.maxBumps) {
    at("bumpy-road", "medium", m.bumps, `${name} has ${m.bumps} separately nested chunks (a bumpy road; limit ${limits.maxBumps}) — extract each chunk into a function of its own`);
  }
  if (m.params > limits.maxParameters) {
    at("parameters", "low", m.params, `${name} takes ${m.params} parameters (limit ${limits.maxParameters}) — group the ones that travel together into one object`);
  }
  for (const c of m.conditions) {
    if (c.operators <= limits.maxConditionOperators) continue;
    at("conditional", "low", c.operators, `a condition in ${name} has ${c.operators} boolean operators (limit ${limits.maxConditionOperators}) — name it: extract it into a well-named variable or function`, c.line);
  }
  return out;
}

/** The measures the health score reads (src/engine/health.mjs); the worst condition stands for them all. */
const measuredOf = (file, fn, m) => ({
  measured: true, file: file.rel, key: fn.name, line: fn.line,
  measures: { complexity: m.complexity, nesting: m.nesting, bumps: m.bumps, params: m.params,
    conditionOperators: Math.max(0, ...m.conditions.map((c) => c.operators)), lines: fn.lines },
});

const LIMIT = (what, dflt) => ({ type: "integer", minimum: 1, description: `${what} (default ${dflt}).` });

export default {
  id: "complexity",
  title: "Functions stay simple enough to change safely",
  practice: "open-practices: refactor; CodeScene code health: Complex Method, Deep Nesting, Bumpy Road, Excess Function Arguments, Complex Conditional",
  description: "Per function in TS/JS, Python and Julia: cyclomatic complexity, nesting depth, bumpy roads (several nested chunks), too many parameters, and conditions with many boolean operators. A function over a limit fails again when it gets worse.",
  settings: {
    maxComplexity: LIMIT("Cyclomatic complexity a function may have: 1 + its decision points", 15),
    maxNesting: LIMIT("Control blocks a function may nest", 4),
    maxBumps: LIMIT("Separately nested chunks a function may have", 1),
    bumpDepth: LIMIT("How deep a chunk must nest to count as a bump", 2),
    maxParameters: LIMIT("Parameters a function may take (self and cls are not counted)", 5),
    maxConditionOperators: LIMIT("Boolean operators one if/while condition may have", 2),
    tests: { type: "boolean", description: "Measure test files too (default false): for a repository that is mostly tests." },
  },
  perFile: true,
  run({ files }, settings) {
    const limits = { ...DEFAULTS, ...settings };
    const out = [];
    for (const file of files) {
      const health = packOf(file).health;
      if ((file.isTest && !limits.tests) || !health) continue;
      const fns = functionsOf(file);
      if (!fns.length) continue;
      const { structure, starts } = texts(file);
      const all = spans(fns, starts, structure.length);
      for (const s of all) {
        const m = measure(health, ownBody(structure, s, all), s, starts, limits);
        out.push(...findingsOf(file, s.fn, m, limits), measuredOf(file, s.fn, m));
      }
    }
    return out;
  },
};
