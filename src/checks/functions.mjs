// Where functions begin and end, per language, for `size` (#21). Every
// finder reads the structure view — comments and string contents blanked —
// so a brace or an `end` inside a string or a comment is not code. Each
// returns [{ name, line, end, lines }] — 1-based first line, exclusive end
// line index, and `lines` counting non-blank code lines.
//
// Python ends a body by indentation. JS/TS ends it at the matching brace, and
// a `{` opens a FUNCTION body when it follows `=>`, or follows `)` (with an
// optional return type) whose `(` is not preceded by a control keyword —
// `if (…) {` is a block, `load(…) {` can only be a method. Julia ends it at
// the `end` that closes `function`/`macro`, counting the other block keywords
// in between, and ignoring all of them inside brackets (`x[end]`,
// `[f(x) for x in xs if p]`).

const countCode = (lines) => lines.filter((l) => l.trim() !== "").length;

export function pythonFunctions(code, structure) {
  const out = [];
  const indentOf = (l) => l.length - l.trimStart().length;
  for (let i = 0; i < structure.length; i++) {
    const m = /^(\s*)(?:async\s+)?def\s+([A-Za-z_]\w*)/.exec(structure[i]);
    if (!m) continue;
    let end = i + 1;
    for (; end < structure.length; end++) {
      const l = structure[end];
      if (l.trim() !== "" && indentOf(l) <= m[1].length && !/^\s*[)\]}]/.test(l)) break;
    }
    out.push({ name: m[2], line: i + 1, end, lines: countCode(code.slice(i, end)) });
  }
  return out;
}

const CONTROL = new Set(["if", "for", "while", "switch", "catch", "with", "return", "typeof", "await", "yield"]);

/** If the `{` at `at` in `text` opens a function body, its name (or "<anonymous>"); else null. */
function functionBefore(text, at) {
  let j = at - 1;
  while (j >= 0 && /\s/.test(text[j])) j--;
  if (text[j] === ">" && text[j - 1] === "=") return arrowName(text, j - 1);
  // A TS return type between `)` and `{`: `): Promise<Foo> {`.
  const typed = /\)\s*:\s*[^(){};=]+$/.exec(text.slice(Math.max(0, j - 200), j + 1));
  if (typed) j = j - (typed[0].length - 1);
  if (text[j] !== ")") return null;
  let depth = 0;
  for (; j >= 0; j--) {
    if (text[j] === ")") depth++;
    else if (text[j] === "(" && --depth === 0) break;
  }
  const word = /([A-Za-z_$][\w$]*)\s*(?:<[^<>]*>)?\s*$/.exec(text.slice(Math.max(0, j - 120), j));
  if (!word) return /function\s*\*?\s*$/.test(text.slice(Math.max(0, j - 20), j)) ? "<anonymous>" : null;
  if (CONTROL.has(word[1])) return null;
  return word[1] === "function" ? "<anonymous>" : word[1];
}

function arrowName(text, arrowAt) {
  const before = text.slice(Math.max(0, arrowAt - 200), arrowAt);
  const m = /([A-Za-z_$][\w$]*)\s*[:=]\s*(?:async\s*)?(?:\([^()]*(?:\([^()]*\)[^()]*)*\)|[A-Za-z_$][\w$]*)\s*(?::\s*[^=;{}]+)?\s*$/.exec(before);
  return m ? m[1] : "<anonymous>";
}

export function jsFunctions(code, structure) {
  const text = structure.join("\n");
  const lineAt = [];
  let line = 0;
  for (let k = 0; k < text.length; k++) { lineAt.push(line); if (text[k] === "\n") line++; }
  const out = [];
  const open = [];
  for (let k = 0; k < text.length; k++) {
    if (text[k] === "{") open.push({ at: k, name: functionBefore(text, k) });
    else if (text[k] === "}" && open.length) {
      const o = open.pop();
      if (o.name === null) continue;
      const from = lineAt[o.at], to = lineAt[k];
      out.push({ name: o.name, line: from + 1, end: to + 1, lines: countCode(code.slice(from, to + 1)) });
    }
  }
  return out.sort((a, b) => a.line - b.line);
}

const JL_OPEN = /\b(function|macro|begin|if|for|while|let|do|try|struct|module|baremodule|quote)\b|\b(end)\b|([[({])|([\])}])/g;

export function juliaFunctions(code, structure) {
  const out = [];
  const blocks = [];
  let brackets = 0;
  structure.forEach((l, i) => {
    for (const m of l.matchAll(JL_OPEN)) {
      if (m[3]) { brackets++; continue; }
      if (m[4]) { brackets = Math.max(0, brackets - 1); continue; }
      if (brackets) continue;
      if (m[1]) {
        const name = m[1] === "function" || m[1] === "macro" ? (/^\s*([\w.!]+)/.exec(l.slice(m.index + m[1].length)) ?? [, "<anonymous>"])[1] : null;
        blocks.push({ name, line: i });
      } else if (m[2] && blocks.length) {
        const b = blocks.pop();
        if (b.name !== null) out.push({ name: b.name, line: b.line + 1, end: i + 1, lines: countCode(code.slice(b.line, i + 1)) });
      }
    }
  });
  return out.sort((a, b) => a.line - b.line);
}

export const FINDERS = { py: pythonFunctions, js: jsFunctions, jl: juliaFunctions };
