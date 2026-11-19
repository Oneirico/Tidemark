// Spans of a source file, on the two views `comments.mjs` gives. Positions
// are the same in both views, so a span found on the structure view (string
// contents blanked, brackets trustworthy) is read back from the code view
// (string values kept). Knows no language: what differs is passed in.
import { dirname, posix } from "node:path";

/** The file as one string per view, and the offset each line starts at. */
export function texts(file) {
  const code = file.code.join("\n");
  const structure = file.structure.join("\n");
  const starts = [0];
  for (let i = 0; i < structure.length; i++) if (structure[i] === "\n") starts.push(i + 1);
  return { code, structure, starts };
}

export const lineAt = (starts, offset) => {
  let lo = 0, hi = starts.length - 1;
  while (lo < hi) {
    const mid = (lo + hi + 1) >> 1;
    if (starts[mid] <= offset) lo = mid; else hi = mid - 1;
  }
  return lo + 1;
};

// A statement runs to its ender (`;` where the language has one) or a newline
// outside brackets — a call split over lines is one statement, a block opened
// by `{` on the line is not followed.
const MAX_LINES = 30;

/** The end offset of the statement starting at `from`, read on the structure view. */
// How a character moves the bracket depth: +1, -1, 0, or null for a `{` at
// depth 0, which opens a block — the statement is its head.
function step(c, depth) {
  if (c === "{" || c === "}") return depth === 0 ? (c === "{" ? null : 0) : c === "{" ? 1 : -1;
  return "([".includes(c) ? 1 : ")]".includes(c) ? -1 : 0;
}

export function statementEnd(structure, from, ender = null) {
  let depth = 0, lines = 0;
  for (let k = from; k < structure.length; k++) {
    const c = structure[k];
    const d = step(c, depth);
    if (d === null) return k;
    depth += d;
    if (depth < 0 || (depth === 0 && c === ender)) return k;
    const newline = c === "\n";
    if (newline && depth === 0) return k;
    if (newline && ++lines > MAX_LINES) return k;
  }
  return structure.length;
}

/** The `)` that closes the `(` at `open`. */
export function closeParen(text, open) {
  let depth = 0;
  for (let k = open; k < text.length; k++) {
    if (text[k] === "(") depth++;
    else if (text[k] === ")" && --depth === 0) return k;
  }
  return text.length;
}

/** The end of an argument or option value starting at `from`: a `,`, `}` or `)` outside brackets. */
export function argEnd(structure, from) {
  let depth = 0;
  for (let k = from; k < structure.length; k++) {
    const c = structure[k];
    if ("([{".includes(c)) depth++;
    else if (")]}".includes(c) && --depth < 0) return k;
    else if (depth === 0 && ",\n;".includes(c)) return k;
  }
  return structure.length;
}

/** The `}` that closes the `{` at `open`, on the structure view. */
export function closeBrace(structure, open) {
  let depth = 0;
  for (let k = open; k < structure.length; k++) {
    if (structure[k] === "{") depth++;
    else if (structure[k] === "}" && --depth === 0) return k;
  }
  return structure.length;
}

export const indentOf = (l) => l.length - l.trimStart().length;
export const escapeRe = (s) => s.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
export const mentions = (span, name) => new RegExp(`(?<![\\w$.])${escapeRe(name)}(?![\\w$])`).test(span);

/** How many times `re` (global) matches across `lines`. */
export function countIn(lines, re) {
  let n = 0;
  for (const line of lines) n += (line.match(re) ?? []).length;
  return n;
}

/** A `./` or `../` import as a repository path (extension and `/index` dropped); null otherwise. */
export function relativeModule(spec, fromRel) {
  if (!spec.startsWith("./") && !spec.startsWith("../")) return null;
  return posix.normalize(posix.join(dirname(fromRel), spec)).replace(/\.(?:[cm]?[jt]sx?)$/, "").replace(/\/index$/, "");
}

// Comment text the blanked copy dropped, on lines from..to — the author's "why".
export function documented(file, from, to) {
  for (let j = from; j <= to && j < file.raw.length; j++) {
    if (file.raw[j].trim() !== file.code[j].trim()) return true;
  }
  return false;
}

export function nextCodeLine(code, i) {
  for (let j = i + 1; j < code.length; j++) if (code[j].trim() !== "") return { text: code[j], at: j };
  return null;
}


/**
 * Top-level comma-separated items between `from` and `to` (exclusive) — a
 * destructured `{ a, b }` is one. `angles`: `<…>` brackets too (TS generics).
 */
export function countItems(text, from, to, angles = false) {
  const opens = angles ? "([{<" : "([{", closes = angles ? ")]}>" : ")]}";
  let depth = 0, items = 0, seen = false;
  for (let k = from; k < to; k++) {
    const c = text[k];
    if (opens.includes(c)) depth++;
    else if (closes.includes(c) && !(c === ">" && text[k - 1] === "=")) depth--;
    if (depth === 0 && c === ",") { if (seen) items++; seen = false; }
    else if (!/\s/.test(c)) seen = true;
  }
  return items + (seen ? 1 : 0);
}
