// How tangled a Julia function is, for `complexity` (#49). Reads one body on
// the structure view (strings and comments blanked, nested functions blanked
// by the caller). Members are those `index.mjs` names under `health`.

// Decision points: branches, loops, `catch`, the short-circuit operators and
// the ternary (which Julia writes with spaces around `?`).
const decisions = /(?<![\w.])(?:if|elseif|for|while|catch)\b|&&|\|\||(?<=\s)\?(?=\s)/g;
const booleans = /&&|\|\|/g;

const TOKENS = /\b(if|for|while|try)\b|\b(function|macro|begin|let|do|quote|struct|module|baremodule)\b|\b(end)\b|([[({])|([\])}])/g;
const CLOSES_LINE = /^\s*(?:end|else|elseif|catch|finally)\b/;

/**
 * Nesting of control blocks by keyword (`if`… `end`), ignoring keywords
 * inside brackets (`x[end]`, a generator's `for`): `max`, and per line its
 * depth — -1 for a blank line or one that closes or continues a block
 * (`end`, `else`), which starts no statement of its own.
 */
function depths(body) {
  const stack = [], out = [];
  let ctl = 0, max = 0, brackets = 0;
  for (const l of body.split("\n")) {
    if (l.trim() === "") { out.push(-1); continue; }
    out.push(!brackets && CLOSES_LINE.test(l) ? -1 : ctl);
    for (const m of l.matchAll(TOKENS)) {
      if (m[4]) { brackets++; continue; }
      if (m[5]) { brackets = Math.max(0, brackets - 1); continue; }
      if (brackets) continue;
      if (m[1] || m[2]) {
        stack.push(Boolean(m[1]));
        if (m[1]) max = Math.max(max, ++ctl);
      } else if (stack.length && stack.pop()) ctl--;
    }
  }
  return { max, lines: out };
}

/** The conditions of `if`, `elseif` and `while`, to the end of the line (or of a line ending in `&&`/`||`). */
function conditions(body) {
  const out = [];
  for (const m of body.matchAll(/^[ \t]*(?:if|elseif|while)\b/gm)) {
    const from = m.index + m[0].length;
    let k = body.indexOf("\n", from);
    while (k >= 0 && /(?:&&|\|\|)\s*$/.test(body.slice(from, k))) k = body.indexOf("\n", k + 1);
    out.push({ at: m.index, text: body.slice(from, k < 0 ? body.length : k) });
  }
  return out;
}

export default { decisions, booleans, depths, conditions };
