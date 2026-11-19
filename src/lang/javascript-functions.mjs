// Where TS/JS functions begin and end, for `size` (#21) and every check that
// asks a function's span. Reads the structure view (comments and string
// contents blanked). A body ends at the matching brace, and a `{` opens a
// FUNCTION body when it follows `=>`, or follows `)` (with an optional return
// type) whose `(` is not preceded by a control keyword — `if (…) {` is a
// block, `load(…) {` can only be a method. Returns [{ name, line, end, lines,
// open, close, params }]: `open`/`close` are the body's braces as offsets in
// the joined structure view, `params` how many parameters it declares.

import { countItems } from "./spans.mjs";

const countCode = (lines) => lines.filter((l) => l.trim() !== "").length;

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

/** The `(` that opens the parameter list ending at the `)` at `close`. */
function openParen(text, close) {
  let depth = 0;
  for (let j = close; j >= 0; j--) {
    if (text[j] === ")") depth++;
    else if (text[j] === "(" && --depth === 0) return j;
  }
  return -1;
}

// The parameters of the function whose body opens at `at`: `(a, { b, c }) =>`
// is two, `x =>` one, and a TS `this:` parameter is not one.
function paramsBefore(text, at) {
  let j = at - 1;
  while (j >= 0 && /\s/.test(text[j])) j--;
  if (text[j] === ">" && text[j - 1] === "=") {
    j -= 2;
    const typed = /\)\s*:\s*[^(){};=]+$/.exec(text.slice(Math.max(0, j - 200), j + 1));
    if (typed) j -= typed[0].length - 1;
    while (j >= 0 && /\s/.test(text[j])) j--;
    if (text[j] !== ")") return 1;
  } else {
    const typed = /\)\s*:\s*[^(){};=]+$/.exec(text.slice(Math.max(0, j - 200), j + 1));
    if (typed) j -= typed[0].length - 1;
  }
  const open = openParen(text, j);
  if (open < 0) return 0;
  const n = countItems(text, open + 1, j, true);
  return /^\s*this\s*:/.test(text.slice(open + 1, j)) ? n - 1 : n;
}

export default function jsFunctions(code, structure) {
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
      out.push({ name: o.name, line: from + 1, end: to + 1, lines: countCode(code.slice(from, to + 1)),
        open: o.at, close: k, params: paramsBefore(text, o.at) });
    }
  }
  return out.sort((a, b) => a.line - b.line);
}

