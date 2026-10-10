// Size as a proxy for cohesion: a 2,000-line module is several modules that
// have not been separated yet. Counts non-blank, non-comment lines.
//
//   file      a file over `maxFileLines` (default 400), every language;
//   function  a function over `maxFunctionLines` (default 80) in Python,
//             TS/JS and Julia (#21) — how each body is found: functions.mjs.
//
// Both are measured findings: the baseline records the size, and a file or
// function that was already too big fails again when it GROWS.
import { FINDERS } from "./functions.mjs";

const DEFAULTS = { maxFileLines: 400, maxFunctionLines: 80 };

const countCode = (lines) => lines.filter((l) => l.trim() !== "").length;

export default {
  id: "size",
  title: "Modules and functions stay small",
  practice: "open-practices: refactor, reduce-coupling-between-abstractions",
  description: "Files over the line limit, and functions over the function limit, in Python, TS/JS and Julia. Growth of an over-limit one fails.",
  settings: {
    maxFileLines: { type: "integer", minimum: 1, description: "Code lines a file may have (default 400)." },
    maxFunctionLines: { type: "integer", minimum: 1, description: "Code lines a function may have (default 80)." },
  },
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
      const find = FINDERS[file.lang];
      if (!find) continue;
      for (const fn of find(file.code, file.structure)) {
        if (fn.lines <= maxFunctionLines) continue;
        out.push({ rule: "function", severity: "medium", file: file.rel, line: fn.line, key: fn.name, measure: fn.lines,
          message: `${fn.name}() is ${fn.lines} code lines (limit ${maxFunctionLines})` });
      }
    }
    return out;
  },
};
