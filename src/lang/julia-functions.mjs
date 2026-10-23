// Where Julia functions begin and end, for `size` (#21) and every check that
// asks a function's span. Reads the structure view (comments and string
// contents blanked). A body ends at the `end` that closes `function`/`macro`,
// counting the other block keywords in between, and ignoring all of them
// inside brackets (`x[end]`, `[f(x) for x in xs if p]`). Returns [{ name, line, end, lines }].

const countCode = (lines) => lines.filter((l) => l.trim() !== "").length;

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
        if (b.name !== null) out.push({ name: b.name, line: b.line + 1, end: i + 1, lines: countCode(code.slice(b.line, i + 1)) });
      }
    }
  });
  return out.sort((a, b) => a.line - b.line);
}

