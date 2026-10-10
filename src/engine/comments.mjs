// Two views of a source file, each keeping the line count so a finding's line
// number stays right:
//
//   code       comments (and Python docstrings) blanked, strings kept — for
//              rules that read string VALUES: a URL, an import specifier;
//   structure  string contents blanked too, quotes kept — for rules that
//              match code SHAPE: `it.only(`, `as any`, `catch {}`. A pattern
//              that appears inside a string is text, not code (#9).
//
// One pass, a small state machine. String state carries across lines where
// the language allows it — JS template literals, Python and Julia triple
// quotes (#12) — and resets at a newline where it does not, so one stray
// quote damages a line, not the rest of the file. JS regex literals are
// recognised by what precedes them, so `/["']/` opens no string. Not a
// tokenizer: the error, where there is one, is toward keeping code.

// `special`: the characters that can start a comment, string or regex. The
// scanner copies everything between them in one slice (#12 doubled the cost
// of a run when it went character by character).
const SYNTAX = {
  js: { quotes: ["`", '"', "'"], multiline: ["`"], line: "//", block: ["/*", "*/"], regex: true, special: /[`"'/]/g },
  py: { quotes: ['"""', "'''", '"', "'"], multiline: ['"""', "'''"], line: "#", block: null, docstrings: true, special: /["'#]/g },
  jl: { quotes: ['"""', '"'], multiline: ['"""'], line: "#", block: ["#=", "=#"], special: /["#]/g },
  sh: { quotes: ['"', "'"], multiline: [], line: "#", block: null, special: /["'#]/g },
};

// A `/` starts a regex literal when what precedes it cannot end an expression.
const REGEX_AFTER = /(?:^|[(,=:[!&|?{};+\-*%<>~^]|\breturn|\btypeof|\bcase|\bdo|\belse)\s*$/;
// `#` opens a comment only at the start of a word: not `$#`, `${#x}` or `a#b`.
const hashStartsComment = (src, i) => i === 0 || /[\s;(]/.test(src[i - 1]);

function lineStart(src, i) {
  const nl = src.lastIndexOf("\n", i - 1);
  return nl + 1;
}

/** Index just past a JS regex literal starting at `i` (a `/`), or -1 if it isn't one. */
function regexEnd(src, i) {
  let inClass = false;
  for (let j = i + 1; j < src.length; j++) {
    const c = src[j];
    if (c === "\n") return -1;
    if (c === "\\") { j++; continue; }
    if (c === "[") inClass = true;
    else if (c === "]") inClass = false;
    else if (c === "/" && !inClass) return j + 1;
  }
  return -1;
}

const blank = (s) => s.replace(/[^\n]/g, " ");

function startsComment(src, i, lang, s) {
  if (s.block && src.startsWith(s.block[0], i)) return { close: s.block[1] };
  if (!src.startsWith(s.line, i)) return null;
  if (lang === "js") return src[i - 1] === ":" ? null : { close: "\n" };
  return hashStartsComment(src, i) && src[i + 1] !== "=" ? { close: "\n" } : null;
}

function startsString(src, i, s) {
  const q = s.quotes.find((x) => src.startsWith(x, i));
  return q ? { q, multiline: s.multiline.includes(q) } : null;
}

/**
 * Index just past a JS template literal whose body starts at `from`. A `${…}`
 * is code and may hold strings and templates of its own — a nested backtick
 * must not end the outer one, or every line after it flips (found on a real
 * `${cols.map((c) => `| ${c} |`)}`).
 */
function templateEnd(src, from) {
  for (let j = from; j < src.length; j++) {
    if (src[j] === "\\") { j++; continue; }
    if (src[j] === "`") return j + 1;
    if (src[j] === "$" && src[j + 1] === "{") j = expressionEnd(src, j + 2) - 1;
  }
  return src.length;
}

function expressionEnd(src, from) {
  let depth = 1;
  for (let j = from; j < src.length; j++) {
    const c = src[j];
    if (c === "`") { j = templateEnd(src, j + 1) - 1; continue; }
    if (c === '"' || c === "'") { j = stringEnd(src, j + 1, c, false) - 1; continue; }
    if (c === "{") depth++;
    else if (c === "}" && --depth === 0) return j + 1;
  }
  return src.length;
}

/** Index of the end of a string opened by `q` at `from` (just past the closing quote). */
function stringEnd(src, from, q, multiline) {
  if (q === "`") return templateEnd(src, from);
  for (let j = from; j < src.length; j++) {
    if (src[j] === "\\") { j++; continue; }
    if (src[j] === "\n" && !multiline) return j; // unterminated: stop at the line
    if (src.startsWith(q, j)) return j + q.length;
  }
  return src.length;
}

/** Scan a whole file. Returns { code, structure } — arrays of lines. */
export function scanSource(src, lang) {
  const s = SYNTAX[lang];
  if (!s) {
    const lines = src.split("\n");
    return { code: lines, structure: lines };
  }
  const code = [];
  const shape = [];
  const both = (t) => { code.push(t); shape.push(t); };
  let i = 0;
  while (i < src.length) {
    s.special.lastIndex = i;
    const next = s.special.exec(src);
    const at = next ? next.index : src.length;
    if (at > i) { both(src.slice(i, at)); i = at; continue; }
    const comment = startsComment(src, i, lang, s);
    if (comment) {
      const end = comment.close === "\n" ? src.indexOf("\n", i) : src.indexOf(comment.close, i + 2);
      const stop = end < 0 ? src.length : comment.close === "\n" ? end : end + comment.close.length;
      both(blank(src.slice(i, stop)));
      i = stop;
      continue;
    }
    if (s.regex && src[i] === "/" && REGEX_AFTER.test(src.slice(lineStart(src, i), i))) {
      const end = regexEnd(src, i);
      if (end > 0) {
        const text = src.slice(i, end);
        code.push(text); shape.push("/" + blank(text.slice(1, -1)) + "/"); i = end;
        continue;
      }
    }
    const str = startsString(src, i, s);
    if (str) {
      const end = stringEnd(src, i + str.q.length, str.q, str.multiline);
      const text = src.slice(i, end);
      const isDoc = s.docstrings && str.multiline && /^\s*[rRbBuUfF]{0,2}$/.test(src.slice(lineStart(src, i), i));
      if (isDoc) both(blank(text));
      else {
        const closed = text.endsWith(str.q) && text.length >= 2 * str.q.length;
        const inner = text.slice(str.q.length, closed ? -str.q.length : undefined);
        code.push(text); shape.push(str.q + blank(inner) + (closed ? str.q : ""));
      }
      i = end;
      continue;
    }
    both(src[i]); i++;
  }
  return { code: code.join("").split("\n"), structure: shape.join("").split("\n") };
}

/** The `code` view alone: the file's lines with comments replaced by blanks. */
export function blankComments(src, lang) {
  return scanSource(src, lang).code;
}
