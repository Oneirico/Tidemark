// How tangled a TS/JS function is, for `complexity` (#49). Reads one body on
// the structure view (strings and comments blanked, nested functions blanked
// by the caller). Members are those `index.mjs` names under `health`.

// Decision points, as ESLint's `complexity` counts them: branches, loops,
// `case`, `catch`, the short-circuit operators and the ternary. A keyword
// after `.` is a method (`promise.catch(`); `?.` and a TS `x?:` are not ternaries.
const decisions = /(?<![\w$.])(?:if|for|while|case|catch)\b|&&|\|\||\?\?|(?<!\?)\?(?![.?:),\]])/g;
const booleans = /&&|\|\|/g;

const BLOCK_AFTER_PAREN = /(?<![\w$.])(?:if|for|while|switch|catch|with)(?:\s+await)?\s*$/;
const CLAUSE = /^(?:else|catch|finally)\b/;
const BLOCK_AFTER_WORD = /(?<![\w$.])(?:else|try|finally|do)\s*$/;

function openParen(text, close) {
  let depth = 0;
  for (let j = close; j >= 0; j--) {
    if (text[j] === ")") depth++;
    else if (text[j] === "(" && --depth === 0) return j;
  }
  return -1;
}

/** Whether the `{` at `k` opens a control block (`if (…) {`, `else {`, `try {`), not an object or a function. */
function opensBlock(text, k) {
  let j = k - 1;
  while (j >= 0 && /\s/.test(text[j])) j--;
  if (text[j] !== ")") return BLOCK_AFTER_WORD.test(text.slice(Math.max(0, j - 10), j + 1));
  const open = openParen(text, j);
  return open > 0 && BLOCK_AFTER_PAREN.test(text.slice(Math.max(0, open - 20), open));
}

/**
 * Nesting of control blocks: `max`, and per line the depth its first token
 * sits at — -1 for a line that only closes a block or continues one
 * (`} else {`, `} catch (e) {`), which starts no statement of its own.
 */
function depths(body) {
  const stack = [], lines = [];
  let ctl = 0, max = 0, pending = true, closed = false, line = 0;
  for (let k = 0; k < body.length; k++) {
    const c = body[k];
    if (c === "\n") { if (pending) lines[line] = -1; line++; pending = true; closed = false; continue; }
    if (c === "}") { if (stack.pop()) ctl--; closed ||= pending; continue; }
    if (pending && !/\s/.test(c)) { lines[line] = closed && CLAUSE.test(body.slice(k, k + 8)) ? -1 : ctl; pending = false; }
    if (c === "{") {
      const block = opensBlock(body, k);
      stack.push(block);
      if (block) max = Math.max(max, ++ctl);
    }
  }
  if (pending) lines[line] = -1;
  return { max, lines };
}

/** The conditions of `if (…)` and `while (…)`: [{ at, text }]. */
function conditions(body) {
  const out = [];
  for (const m of body.matchAll(/(?<![\w$.])(?:if|while)\s*\(/g)) {
    const open = m.index + m[0].length - 1;
    let depth = 0, k = open;
    for (; k < body.length; k++) {
      if (body[k] === "(") depth++;
      else if (body[k] === ")" && --depth === 0) break;
    }
    out.push({ at: m.index, text: body.slice(open + 1, k) });
  }
  return out;
}

export default { decisions, booleans, depths, conditions };
