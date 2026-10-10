// Size as a proxy for cohesion: a 2,000-line module is several modules that
// have not been separated yet. Counts non-blank, non-comment lines.
//
//   file      a file over `maxFileLines` (default 400), every language;
//   function  a Python function over `maxFunctionLines` (default 80) — Python
//             because indentation makes a body's end certain; TS/JS bodies are
//             left to ESLint's max-lines-per-function, which parses them.
//
// Both are measured findings: the baseline records the size, and a file that
// was already too big fails again when it GROWS.

const DEFAULTS = { maxFileLines: 400, maxFunctionLines: 80 };

const countCode = (lines) => lines.filter((l) => l.trim() !== "").length;

function pythonFunctions(code) {
  const out = [];
  const indentOf = (l) => l.length - l.trimStart().length;
  for (let i = 0; i < code.length; i++) {
    const m = /^(\s*)(?:async\s+)?def\s+([A-Za-z_]\w*)/.exec(code[i]);
    if (!m) continue;
    const indent = m[1].length;
    let end = i + 1;
    for (; end < code.length; end++) {
      const l = code[end];
      if (l.trim() === "") continue;
      if (indentOf(l) <= indent && !/^\s*[)\]}]/.test(l)) break;
    }
    out.push({ name: m[2], line: i + 1, lines: countCode(code.slice(i, end)) });
  }
  return out;
}

export default {
  id: "size",
  title: "Modules and functions stay small",
  practice: "open-practices: refactor, reduce-coupling-between-abstractions",
  description: "Files over the line limit in every language; Python functions over the function limit. Growth of an over-limit file fails.",
  run({ files }, settings) {
    const { maxFileLines, maxFunctionLines } = { ...DEFAULTS, ...settings };
    const out = [];
    for (const file of files) {
      if (file.isTest) continue;
      const n = countCode(file.code);
      if (n > maxFileLines) {
        out.push({ rule: "file", severity: "medium", file: file.rel, line: 1, key: "file", measure: n,
          message: `${n} code lines (limit ${maxFileLines})` });
      }
      if (file.lang !== "py") continue;
      for (const fn of pythonFunctions(file.code)) {
        if (fn.lines <= maxFunctionLines) continue;
        out.push({ rule: "function", severity: "medium", file: file.rel, line: fn.line, key: fn.name, measure: fn.lines,
          message: `${fn.name}() is ${fn.lines} code lines (limit ${maxFunctionLines})` });
      }
    }
    return out;
  },
};
