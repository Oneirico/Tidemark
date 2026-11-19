// Where Python functions begin and end, for `size` (#21) and every check that
// asks a function's span. Reads the structure view (comments and string
// contents blanked); a body ends by indentation. Returns [{ name, line, end,
// lines, params }] — 1-based first line, exclusive end line index, non-blank
// code lines, and how many parameters it declares (`self`, `cls` and the bare
// `*` and `/` markers are not parameters).
import { countItems } from "./spans.mjs";

const countCode = (lines) => lines.filter((l) => l.trim() !== "").length;

function params(structure, i) {
  const text = structure.slice(i, i + 30).join("\n");
  const open = text.indexOf("(");
  if (open < 0) return 0;
  let depth = 0, close = open;
  for (; close < text.length; close++) {
    if (text[close] === "(") depth++;
    else if (text[close] === ")" && --depth === 0) break;
  }
  const list = text.slice(open + 1, close);
  const skipped = (list.match(/(?:^|,)\s*(?:self|cls|\*|\/)\s*(?=,|$|:)/g) ?? []).length;
  return countItems(text, open + 1, close) - skipped;
}

export default function pythonFunctions(code, structure) {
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
    out.push({ name: m[2], line: i + 1, end, lines: countCode(code.slice(i, end)), params: params(structure, i) });
  }
  return out;
}
