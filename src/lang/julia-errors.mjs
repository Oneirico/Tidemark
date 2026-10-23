// Julia's empty `catch`, for `error-handling` (whose header says why it
// counts). Returns findings without `file`.
import { nextCodeLine } from "./spans.mjs";

// Handlers are matched on the structure view (string contents blanked), so a
// `catch {}` inside a string is not one; `documented` compares raw with code.
export default function julia(file) {
  const out = [];
  const code = file.structure;
  code.forEach((line, i) => {
    if (!/\bcatch\b/.test(line)) return;
    const next = nextCodeLine(code, i);
    const sameLine = /\bcatch(?:\s+\w+)?\s*;?\s*(?:nothing\s*;?\s*)?end\b/.test(line);
    const nextLine = /\bcatch(?:\s+\w+)?\s*$/.test(line) && next && /^\s*(?:nothing\s*)?end\b/.test(next.text);
    if (sameLine || nextLine) {
      out.push({ rule: "swallowed", severity: "medium", line: i + 1, key: line.trim().slice(0, 80),
        message: "an empty catch: the error is discarded without a trace" });
    }
  });
  return out;
}

