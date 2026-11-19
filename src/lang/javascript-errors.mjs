// TS/JS handlers that swallow the error, for `error-handling` (whose header
// says why each counts). Returns findings without `file`.
import { documented, nextCodeLine } from "./spans.mjs";

const JS_EMPTY_CATCH = /\bcatch\s*(?:\([^)]*\))?\s*\{\s*\}/;
const JS_EMPTY_PROMISE_CATCH = /\.catch\(\s*(?:\([^)]*\)|\w+)?\s*=>\s*\{\s*\}\s*\)/;
// `.catch(() => null)` turns the failure into a value the caller must handle —
// lossy (the error is gone) but visible, so it counts low.
const JS_PROMISE_TO_VALUE = /\.catch\(\s*(?:\([^)]*\)|\w+)?\s*=>\s*(?:undefined|null|void 0|false|\[\]|\{\s*\})\s*\)/;

// Handlers are matched on the structure view (string contents blanked), so a
// `catch {}` inside a string is not one; `documented` compares raw with code.
export default function javascript(file) {
  const out = [];
  const code = file.structure;
  code.forEach((line, i) => {
    const next = nextCodeLine(code, i);
    const multiLineEmpty = /\bcatch\s*(?:\([^)]*\))?\s*\{\s*$/.test(line) && next && /^\s*\}/.test(next.text);
    // An empty handler discards the error; a promise mapped to a value at least says what it becomes.
    const empty = JS_EMPTY_CATCH.test(line) || multiLineEmpty || JS_EMPTY_PROMISE_CATCH.test(line);
    if (empty || JS_PROMISE_TO_VALUE.test(line)) {
      const why = documented(file, i, multiLineEmpty ? next.at : i) || !empty;
      out.push({ rule: "swallowed", severity: why ? "low" : "medium", line: i + 1, key: line.trim().replace(/\s+/g, " ").slice(0, 80),
        message: "an empty catch: the error is discarded without a trace" });
    }
  });
  return out;
}

