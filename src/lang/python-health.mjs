// How tangled a Python function is, for `complexity` (#49). Reads one body on
// the structure view (strings and comments blanked, nested functions blanked
// by the caller). Members are those `index.mjs` names under `health`.
import { indentOf } from "./spans.mjs";

// Decision points, as Lizard counts them: branches, loops, `except`, `case`
// and the boolean operators. `case` is a soft keyword, a decision only as a
// clause header.
const decisions = /(?<![\w.])(?:if|elif|for|while|except|and|or)\b|^[ \t]*case\b(?=[^\n]*:[ \t]*$)/gm;
const booleans = /(?<![\w.])(?:and|or)\b/g;

// A header that nests what follows: `with` does not branch, and a `case`
// nests nothing beyond its `match`.
const CLAUSE = /^\s*(?:elif|else|except|finally)\b/;
const BLOCK = /^\s*(?:if|elif|else|for|async\s+for|while|try|except|finally|match)\b/;

/** Bracket depth at the start of each line: a line that starts inside one continues a statement. */
function continued(lines) {
  const out = [];
  let depth = 0;
  for (const l of lines) {
    out.push(depth > 0);
    for (const c of l) {
      if ("([{".includes(c)) depth++;
      else if (")]}".includes(c)) depth = Math.max(0, depth - 1);
    }
  }
  return out;
}

/**
 * Nesting of control blocks by indentation: `max`, and per line its depth —
 * -1 for a blank line or a continuing clause (`else:`, `except:`), which
 * starts no statement of its own.
 */
function depths(body) {
  const lines = body.split("\n");
  const inside = continued(lines);
  const stack = [], out = [];
  let max = 0, last = 0;
  lines.forEach((l, i) => {
    if (l.trim() === "") { out.push(-1); return; }
    if (inside[i]) { out.push(last); return; }
    const ind = indentOf(l);
    while (stack.length && stack.at(-1) >= ind) stack.pop();
    last = stack.length;
    out.push(CLAUSE.test(l) ? -1 : last);
    if (BLOCK.test(l)) max = Math.max(max, stack.push(ind));
  });
  return { max, lines: out };
}

// A header ends at a newline or a `:` that is not the walrus `:=`.
const endsHeader = (body, k) => body[k] === "\n" || (body[k] === ":" && body[k + 1] !== "=");

/** The conditions of `if`, `elif` and `while` headers, up to their `:`: [{ at, text }]. */
function conditions(body) {
  const out = [];
  for (const m of body.matchAll(/^[ \t]*(?:if|elif|while)\b/gm)) {
    const from = m.index + m[0].length;
    let depth = 0, k = from;
    for (; k < body.length; k++) {
      const c = body[k];
      if ("([{".includes(c)) depth++;
      else if (")]}".includes(c)) depth--;
      else if (depth === 0 && endsHeader(body, k)) break;
    }
    out.push({ at: m.index, text: body.slice(from, k) });
  }
  return out;
}

export default { decisions, booleans, depths, conditions };
