// Source pins (#41). A test that reads ONE production file as text and
// asserts the text CONTAINS something guards the spelling, not the
// behaviour: `assert.match(src, /await assertAllowed\(req\);/)` still passes
// when the line becomes `if (req.id === "never") await assertAllowed(req);`.
// The first adopter's hand audit planted 23 such bugs; 17 survived.
//
// What counts, and what does not (ADR-0002 §2.1):
//   - the file is named by a literal path — in the read itself, in a local
//     helper's call (`src("services/x.ts")`), or through a variable derived
//     from either (`const tail = src.slice(…)`);
//   - the assertion is positive. A ban (`doesNotMatch`, `not in`,
//     `!occursin`) fails when the forbidden thing appears — the property it
//     claims — so it is a guardrail, not a pin. So is a read inside a walk
//     over a directory: there is no literal path;
//   - the path resolves to a runtime file, not a test or a fixture: a fixture
//     read as text is input to the code under test.
//
// One measured finding per test file and target: the pins are the measure,
// so a new pin on an already-pinned file is growth.
import { posix } from "node:path";
import { FINDERS } from "./functions.mjs";
import { texts, assertions, assignments, loops, sourcePaths, mentions, escapeRe, statementEnd } from "./test-text.mjs";
import { matchesAny } from "../engine/glob.mjs";

const READ = {
  js: /\breadFile(?:Sync)?\s*\(/,
  py: /\.read_(?:text|bytes)\s*\(|\bopen\s*\(|\bread_text\s*\(/,
  jl: /\bread(?:lines)?\s*\(|\bread\s*\(/,
};

// A positive assert reads "contains"; these read "does not contain".
const NEGATED = {
  js: /\bdoesNotMatch\b|\bnot(?:Strict|Deep)*Equal\b|\.not\.|(?<![\w$])!\s*[\w$./\\]|,\s*false\s*\)|\btoBe\(\s*false\s*\)|\btoBeFalsy\b|===?\s*-1\b/,
  py: /\bnot\s+in\b|^\s*assert\s+not\b|\bassertNot\w*|\bassertFalse\b|==\s*-1\b/,
  jl: /!\s*occursin|@test\s+!|\bisnothing\b|===?\s*nothing\b/,
};

// Text handed to a parser is read for its structure — an AST walk is a
// guardrail (ADR-0002 §2.1), not a pin on spelling.
const PARSED = /\b(?:createSourceFile|parse(?:Module|Script|Expression)?|ast\.parse|Meta\.parse(?:all)?|tokenize|compile)\s*\(/;

// Text derives from text by method or concatenation (`src.slice(…)`, `a + b`),
// not by being passed to something that returns a different thing.
const derives = (rhs, name) => {
  const n = escapeRe(name);
  return new RegExp(`^\\s*(?:await\\s+)?${n}(?![\\w$])|\\+\\s*${n}(?![\\w$])|(?<![\\w$.])${n}\\s*\\+`).test(rhs);
};

// `const read = (p) =>` with an expression body, on its line or the next:
// the function finder sees only braced bodies.
const ARROW = /(?:const|let)\s+([A-Za-z_$][\w$]*)\s*(?::[^=\n]+)?=\s*(?:async\s*)?(?:\([^()]*\)|[A-Za-z_$][\w$]*)\s*(?::\s*[^=\n]+?)?=>\s*/g;

function localFunctions(file, t) {
  const fns = (FINDERS[file.lang]?.(file.code, file.structure) ?? [])
    .filter((f) => f.name !== "<anonymous>" && !/^test/i.test(f.name))
    .map((f) => ({ name: f.name, body: file.code.slice(f.line - 1, f.end).join("\n") }));
  if (file.lang === "js") {
    for (const m of t.structure.matchAll(ARROW)) {
      const from = m.index + m[0].length;
      if (t.structure[from] !== "{") fns.push({ name: m[1], body: t.code.slice(from, statementEnd(t.structure, from, "js")) });
    }
  }
  return fns;
}

/**
 * Local functions that read a file: those taking the path (readers — and any
 * that call a reader) and those reading fixed files (named targets).
 */
function localReaders(file, t) {
  const fns = localFunctions(file, t);
  const readers = new Set(), fixed = new Map();
  for (let pass = 0; pass < 3; pass++) {
    const before = readers.size + fixed.size;
    for (const f of fns) {
      if (readers.has(f.name) || fixed.has(f.name)) continue;
      if (!READ[file.lang].test(f.body) && ![...readers].some((r) => calls(f.body, r))) continue;
      const paths = sourcePaths(f.body);
      if (paths.length) fixed.set(f.name, paths);
      else readers.add(f.name);
    }
    if (readers.size + fixed.size === before) break;
  }
  return { readers, fixed };
}

const calls = (span, name) => new RegExp(`(?<![\\w$.])${escapeRe(name)}\\s*\\(`).test(span);

/**
 * The literal paths a span reads — none for a read of a path built at run
 * time. The read is looked for in the structure view (a `readFileSync` inside
 * a string is text), the paths in the code view.
 */
function readsLiterals(code, structure, lang, readers, paths) {
  const reads = READ[lang].test(structure) || [...readers].some((r) => calls(structure, r));
  if (!reads) return [];
  return [...sourcePaths(code), ...[...paths].filter(([name]) => mentions(structure, name)).flatMap(([, list]) => list)];
}

/** A literal as a repository path: relative to the test, else the closest file that ends with it. */
export function resolveTarget(literal, testRel, byRel) {
  if (literal.startsWith(".")) {
    const rel = posix.join(posix.dirname(testRel), literal);
    if (byRel.has(rel)) return rel;
  }
  const tail = "/" + literal.replace(/^(?:\.\.?\/)+/, "");
  let best = null, bestShared = -1;
  for (const rel of byRel.keys()) {
    if (!("/" + rel).endsWith(tail)) continue;
    let shared = 0;
    while (shared < rel.length && rel[shared] === testRel[shared]) shared++;
    if (shared > bestShared) { best = rel; bestShared = shared; }
  }
  return best;
}

/**
 * What a test file's names hold, in the order the file binds them: text read
 * from literal paths (`tainted`), and lists of literal paths a loop walks
 * (`paths`) — `for (const p of ["a.ts", "b.ts"]) assert.match(read(p), …)`
 * pins both files.
 */
function bindings(file, t, readers, fixed) {
  const events = [
    ...assignments(file, t).map((a) => ({ ...a, kind: "assign" })),
    ...loops(file, t).map((l) => ({ ...l, kind: "loop" })),
    ...assertions(file, t).map((a) => ({ ...a, kind: "assert" })),
  ].sort((x, y) => x.at - y.at);
  const tainted = new Map([...fixed].map(([name, list]) => [name, list]));
  const paths = new Map();
  const listed = (span) => [...sourcePaths(span), ...[...paths].filter(([n]) => mentions(span, n)).flatMap(([, l]) => l)];
  const out = [];
  for (const e of events) {
    if (e.kind === "loop") {
      const list = listed(e.over);
      if (list.length) paths.set(e.name, list); else paths.delete(e.name);
    } else if (e.kind === "assign") {
      if (/^\s*(?:async\s*)?(?:\([^)]*\)\s*=>|function\b|lambda\b)/.test(e.rhs)) continue;
      const read = PARSED.test(e.rhsStructure) ? [] : readsLiterals(e.rhs, e.rhsStructure, file.lang, readers, paths);
      const from = read.length ? read : [...tainted].filter(([name]) => derives(e.rhsStructure, name)).flatMap(([, l]) => l);
      tainted.delete(e.name); paths.delete(e.name); // reassigned: whatever it held before is gone
      if (from.length) tainted.set(e.name, from);
      else if (/^\s*[[(]/.test(e.rhsStructure) && sourcePaths(e.rhs).length) paths.set(e.name, sourcePaths(e.rhs));
    } else if (!NEGATED[file.lang].test(e.code)) {
      const literals = readsLiterals(e.code, e.structure, file.lang, readers, paths);
      const held = [...tainted].filter(([name]) => mentions(e.structure, name)).flatMap(([, l]) => l);
      for (const literal of new Set([...literals, ...held])) out.push({ literal, line: e.line, code: e.code });
    }
  }
  return out;
}

/** The pins in one test file: [{ target, resolved, literal, line, code }] — what `mutate` (#42) plants under. */
export function pinsIn(file, byRel, config) {
  if (!READ[file.lang]) return [];
  const t = texts(file);
  const { readers, fixed } = localReaders(file, t);
  const out = [];
  for (const pin of bindings(file, t, readers, fixed)) {
    const target = resolveTarget(pin.literal, file.rel, byRel);
    const isTest = target ? byRel.get(target).isTest : matchesAny(pin.literal.replace(/^(?:\.\.?\/)+/, ""), config.tests);
    if (!isTest) out.push({ ...pin, target: target ?? pin.literal, resolved: !!target });
  }
  return out;
}

export default {
  id: "source-pins",
  title: "Tests call the code, not read it",
  practice: "open-practices: implement-tdd; a test pinned to source text passes when the behaviour breaks",
  description: "A test that asserts one production file's text contains something — a pin on its spelling, not its behaviour.",
  run({ files, config }) {
    const byRel = new Map(files.map((f) => [f.rel, f]));
    const out = [];
    for (const file of files) {
      if (!file.isTest) continue;
      const byTarget = new Map();
      for (const p of pinsIn(file, byRel, config)) (byTarget.get(p.target) ?? byTarget.set(p.target, []).get(p.target)).push(p);
      for (const [target, pins] of byTarget) {
        out.push({
          rule: "pin", severity: "medium", file: file.rel, line: pins[0].line, key: target, measure: pins.length,
          message: `${pins.length} assertion(s) on the text of ${target} — a conditional or discarded call still contains it; call the code instead`,
        });
      }
    }
    return out;
  },
};
