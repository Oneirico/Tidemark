// What the hollow-test checks (#41) share: a test file read as statements,
// assertions and loops. Where each starts is the language pack's
// (`lang/index.mjs`, capability `code`); how far it runs is `spans.mjs`'.
import { packOf } from "../lang/index.mjs";
import { texts, lineAt, statementEnd } from "../lang/spans.mjs";

export { texts, lineAt, statementEnd, escapeRe, mentions } from "../lang/spans.mjs";

const CODE_EXT = /\.(?:[cm]?[jt]sx?|py|jl|sh)$/;
const NOTHING = /$^/g;

/** String literals in a span of the code view whose value names a source file. */
export function sourcePaths(span) {
  const out = [];
  for (const m of span.matchAll(/(["'`])((?:\\.|(?!\1).)*?)\1/g)) {
    if (m[1] === "`" && m[2].includes("${")) continue; // built at run time: not one file
    if (m[2].includes("*")) continue; // a glob names many
    if (CODE_EXT.test(m[2])) out.push(m[2]);
  }
  return out;
}

/** Every assertion statement: { line, at, code, structure }. */
export function assertions(file, t = texts(file)) {
  const pack = packOf(file);
  const out = [];
  for (const m of t.structure.matchAll(pack.code?.assertStart ?? NOTHING)) {
    const from = m.index + (m[0].match(/^[^\w@]*/)[0].length);
    const to = statementEnd(t.structure, from, pack.statementEnd);
    out.push({ line: lineAt(t.starts, from), at: from, code: t.code.slice(from, to), structure: t.structure.slice(from, to) });
  }
  return out;
}

/** Every simple assignment: { name, line, at, rhs (code view), rhsStructure }. */
export function assignments(file, t = texts(file)) {
  const pack = packOf(file);
  const out = [];
  for (const m of t.structure.matchAll(pack.code?.assign ?? NOTHING)) {
    const from = m.index + m[0].length;
    const to = statementEnd(t.structure, from, pack.statementEnd);
    out.push({ name: m[1], line: lineAt(t.starts, from), at: from, rhs: t.code.slice(from, to), rhsStructure: t.structure.slice(from, to) });
  }
  return out;
}

/** Every `for (const x of …)` / `for x in …`: { name, at, over (code view) }. */
export function loops(file, t = texts(file)) {
  const out = [];
  for (const m of t.structure.matchAll(packOf(file).code?.loop ?? NOTHING)) {
    const from = m.index + m[0].length;
    let to = from, depth = 0;
    for (; to < t.structure.length; to++) {
      const c = t.structure[to];
      if ("([".includes(c)) depth++;
      else if (")]".includes(c) && --depth < 0) break;
      else if (depth === 0 && /[:\n{]/.test(c)) break;
    }
    out.push({ name: m[1], at: m.index, over: t.code.slice(from, to) });
  }
  return out;
}
