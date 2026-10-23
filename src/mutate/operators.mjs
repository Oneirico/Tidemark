// Which bugs to plant, and where (#42). Pure: text in, text out.
//
// A pin's assertion names the lines it claims to guard — its regex or string,
// unescaped, is found in the target file. On each such line the mutants that
// KEEP the pinned text come first, because they are what a pin cannot see
// (ADR-0002 §2.2):
//
//   guard    the statement runs never: `if (false) …`, `if False: …`,
//            `false && (…)` — the auth call made conditional, the `return`
//            or `throw` that refuses skipped;
//   discard  a re-assignment's result is dropped: `x = gate(x)` → `gate(x)` —
//            the gate's answer thrown away;
//   flip     one ordinary operator turned: `===`/`!==`, `>`/`>=`, `&&`/`||`,
//            `true`/`false`, `ASC`/`DESC` — the pin may see this one.

/** The runs of plain text in a regular expression's source, unescaped: `a\\(b\\);\\s*c` → ["a(b);", "c"]. */
export function plainRuns(source) {
  const runs = [];
  let cur = "";
  const cut = () => { runs.push(cur); cur = ""; };
  for (let i = 0; i < source.length; i++) {
    const c = source[i];
    if (c === "\\") {
      const n = source[++i] ?? "";
      if (/[\w]/.test(n)) cut(); else cur += n; // `\s`, `\d`, `\b`, `\n` end a run; `\(` is a `(`
    } else if (c === "[") {
      while (i < source.length && source[i] !== "]") i += source[i] === "\\" ? 2 : 1;
      cut();
    } else if ("*+?".includes(c) || (c === "{" && /^\{\d*,?\d*\}/.test(source.slice(i)))) {
      cur = cur.slice(0, -1); // the quantified character is not certain to be there
      cut();
      if (c === "{") i = source.indexOf("}", i);
    } else if ("().|^$".includes(c)) cut();
    else cur += c;
  }
  cut();
  return runs.map((r) => r.trim()).filter((r) => r.length >= 6);
}

/** The literal pieces of a pin's assertion worth looking for in the target, longest first. */
export function fragments(assertion, literal) {
  const out = [];
  for (const m of assertion.matchAll(/(?<![\w$)\]])\/((?:\\.|\[(?:\\.|[^\]])*\]|[^/\\\n[])+)\/[dgimsuy]*/g)) out.push(...plainRuns(m[1]));
  for (const m of assertion.matchAll(/(?:\b[rRbBfF]{1,2})?(["'`])((?:\\.|(?!\1).)+?)\1/g)) {
    if (m[2] === literal || /\.(?:[cm]?[jt]sx?|py|jl|sh)$/.test(m[2])) continue;
    // A Python raw string is a regex; any other string is text as written.
    out.push(...(/^[rR]/.test(m[0]) ? plainRuns(m[2]) : [m[2].replace(/\\(["'`\\])/g, "$1")].filter((p) => p.trim().length >= 6)));
  }
  return [...new Set(out)].sort((a, b) => b.length - a.length);
}

const BLOCK_START = {
  js: /^(?:\}|\)|\]|<|\/[/*]|\*|import\b|export\s+(?:default\s+)?(?:function|class|interface|type|const\s+enum)\b|(?:const|let|var|function|class|interface|type|enum|case|default|else|if|for|while|do|switch|try|catch|finally|break|continue)\b)/,
  py: /^(?:def|class|if|elif|else|for|while|with|try|except|finally|import|from|global|nonlocal|pass|break|continue|yield|async|await\s+\w+\s*$|@|#|\)|\]|\}|"""|''')/,
  jl: /^(?:function|macro|module|struct|mutable|abstract|if|elseif|else|for|while|let|begin|try|catch|finally|end|using|import|export|const|#|@)/,
};

/** Whether brackets close on the line: a statement that continues onto the next cannot be wrapped. */
const balanced = (s) => {
  let d = 0;
  for (const c of s) { if ("([{".includes(c)) d++; else if (")]}".includes(c)) d--; }
  return d === 0;
};

/** Whether a line is code from its first character, brackets closed — not the inside of a string, not half a call. */
const wholeStatement = (line, structure) => {
  const at = line.search(/\S/);
  return at >= 0 && structure[at] === line[at] && balanced(structure);
};

function guard(line, lang) {
  const indent = line.match(/^\s*/)[0], body = line.trim();
  if (!body || BLOCK_START[lang].test(body)) return null;
  if (lang === "js") return body.endsWith(";") ? `${indent}if (false) ${body}` : null;
  if (lang === "py") return /[:,\\]$/.test(body) || /^\w+\s*:/.test(body) ? null : `${indent}if False: ${body}`;
  if (lang === "jl") return /[,\\]$/.test(body) ? null : `${indent}false && (${body})`;
  return null;
}

function discard(line, lang) {
  const m = (lang === "js" ? /^(\s*)([\w$.]+)\s*=\s*([^=].*?);\s*$/ : /^(\s*)([\w.]+)\s*=\s*([^=].*?)\s*$/).exec(line);
  if (!m || !new RegExp(`(?<![\\w$.])${m[2].replace(/[.$]/g, "\\$&")}(?![\\w$])`).test(m[3])) return null;
  return lang === "js" ? `${m[1]}void (${m[3]});` : `${m[1]}${m[3]}`;
}

const FLIPS = [
  [" === ", " !== "], [" !== ", " === "], [" == ", " != "], [" != ", " == "],
  [" >= ", " > "], [" <= ", " < "], [" > ", " >= "], [" < ", " <= "],
  [" && ", " || "], [" || ", " && "], [" and ", " or "], [" or ", " and "],
  [/\btrue\b/, "false"], [/\bfalse\b/, "true"], [/\bTrue\b/, "False"], [/\bFalse\b/, "True"],
  [/\bDESC\b/, "ASC"], [/\bASC\b/, "DESC"],
];

function flip(line) {
  const comment = line.search(/\s(?:\/\/|#)\s/);
  const code = comment < 0 ? line : line.slice(0, comment);
  for (const [from, to] of FLIPS) {
    const at = typeof from === "string" ? code.indexOf(from) : code.search(from);
    if (at < 0) continue;
    const len = typeof from === "string" ? from.length : code.slice(at).match(from)[0].length;
    return { op: `flip ${(typeof from === "string" ? from : code.slice(at, at + len)).trim()}`, text: line.slice(0, at) + to + line.slice(at + len) };
  }
  return null;
}

/**
 * The mutants of one line: [{ op, text }], text-preserving first. `structure`
 * is the line with string contents blanked (`comments.mjs`): a line inside a
 * multi-line string is flipped, never wrapped as if it were a statement.
 */
export function mutantsOf(line, lang, structure = line) {
  const out = [];
  if (wholeStatement(line, structure)) {
    const g = guard(line, lang);
    if (g) out.push({ op: "guard", text: g });
    const d = discard(line, lang);
    if (d) out.push({ op: "discard", text: d });
  }
  const f = flip(line);
  if (f) out.push(f);
  return out;
}

/** The lines (0-based) of `lines` a pin names: those holding its longest fragment that is found at all. */
export function pinnedLines(lines, assertion, literal) {
  for (const piece of fragments(assertion, literal)) {
    const hits = [];
    lines.forEach((l, i) => { if (l.includes(piece)) hits.push(i); });
    if (hits.length) return hits;
  }
  return [];
}
