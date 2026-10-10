// Blank the comments out of a source file, keeping its line count, so a URL in
// a doc comment is not a finding and a finding's line number stays right.
//
// A per-line character scanner, not a tokenizer: it tracks string quotes so a
// `//`, `#` or `/*` inside a string ("src/**/x", "add # noqa") stays code, and
// it carries an open block comment across lines. It does not track strings
// that span lines (template literals, Python triple-quoted values) — those
// are rare in the places findings come from, and the error is toward keeping
// code. A Python triple quote counts as a docstring only when it opens a
// line; an assigned `x = """...` is a value and is kept.

const SYNTAX = {
  js: { quotes: "\"'`", line: "//", block: ["/*", "*/"] },
  py: { quotes: "\"'", line: "#", block: null },
  jl: { quotes: "\"", line: "#", block: ["#=", "=#"] },
  sh: { quotes: "\"'", line: "#", block: null },
};

// `#` opens a comment only at the start of a word: not `$#`, `${#x}` or `a#b`.
const hashStartsComment = (line, i) => i === 0 || /[\s;(]/.test(line[i - 1]);

/** Scan one line from `from`. Returns { text, openBlock } — the code kept, and whether a block is left open. */
function scanLine(line, lang, from = 0) {
  const s = SYNTAX[lang];
  let out = line.slice(0, from);
  let quote = null;
  for (let i = from; i < line.length; i++) {
    const c = line[i];
    if (quote) {
      out += c;
      if (c === "\\") { out += line[i + 1] ?? ""; i++; }
      else if (c === quote) quote = null;
      continue;
    }
    if (s.quotes.includes(c)) { quote = c; out += c; continue; }
    if (s.block && line.startsWith(s.block[0], i)) {
      const end = line.indexOf(s.block[1], i + s.block[0].length);
      if (end < 0) return { text: out, openBlock: s.block[1] };
      out += " ".repeat(end + s.block[1].length - i);
      i = end + s.block[1].length - 1;
      continue;
    }
    if (line.startsWith(s.line, i) && (lang === "js" ? line[i - 1] !== ":" : hashStartsComment(line, i))) {
      return { text: out, openBlock: null };
    }
    out += c;
  }
  return { text: out, openBlock: null };
}

function docstringOpen(line) {
  const m = /^(\s*)[rRbBuU]{0,2}("""|''')/.exec(line);
  return m ? { q: m[2], at: line.indexOf(m[2]) } : null;
}

/** Returns the file's lines with comments (and Python docstrings) replaced by blanks. */
export function blankComments(src, lang) {
  const out = [];
  let closer = null;
  for (const line of src.split("\n")) {
    let from = 0;
    let text = line;
    if (closer) {
      const end = line.indexOf(closer);
      if (end < 0) { out.push(""); continue; }
      from = end + closer.length;
      text = " ".repeat(from) + line.slice(from);
      closer = null;
    } else if (lang === "py") {
      const doc = docstringOpen(line);
      if (doc) {
        const end = line.indexOf(doc.q, doc.at + 3);
        if (end < 0) { closer = doc.q; out.push(""); continue; }
        from = end + 3;
        text = " ".repeat(from) + line.slice(from);
      }
    }
    if (!SYNTAX[lang]) { out.push(text); continue; }
    const r = scanLine(text, lang, from);
    closer = r.openBlock;
    out.push(r.text);
  }
  return out;
}
