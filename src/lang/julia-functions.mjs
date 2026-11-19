// Where Julia functions begin and end, for `size` (#21) and every check that
// asks a function's span. Reads the structure view (comments and string
// contents blanked). A body ends at the `end` that closes `function`/`macro`,
// counting the other block keywords in between, and ignoring all of them
// inside brackets (`x[end]`, `[f(x) for x in xs if p]`). Returns [{ name,
// line, end, lines, params }] — `params` counts positional and keyword ones.
import { countItems } from "./spans.mjs";

const countCode = (lines) => lines.filter((l) => l.trim() !== "").length;

function params(structure, i) {
  const text = structure.slice(i, i + 30).join("\n");
  const open = text.search(/(?:function|macro)\s+[\w.!]+\s*(?:\{[^}]*\}\s*)?\(/);
  if (open < 0) return 0;
  const at = text.indexOf("(", open);
  let depth = 0, close = at;
  for (; close < text.length; close++) {
    if (text[close] === "(") depth++;
    else if (text[close] === ")" && --depth === 0) break;
  }
  return countItems(text.slice(0, close).replace(/;/g, ","), at + 1, close);
}

const JL_OPEN = /\b(function|macro|begin|if|for|while|let|do|try|struct|module|baremodule|quote)\b|\b(end)\b|([[({])|([\])}])/g;

export default function juliaFunctions(code, structure) {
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
        if (b.name !== null) out.push({ name: b.name, line: b.line + 1, end: i + 1, lines: countCode(code.slice(b.line, i + 1)), params: params(structure, b.line) });
      }
    }
  });
  return out.sort((a, b) => a.line - b.line);
}

