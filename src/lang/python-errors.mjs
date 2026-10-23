// Python's broad and swallowing exception handlers, for `error-handling`
// (whose header says why each counts). Returns findings without `file`.
import { documented, nextCodeLine } from "./spans.mjs";

const PY_BROAD = /^\s*except\s*(?::|(?:\(\s*)?(?:Exception|BaseException)\b)/;
// A broad handler that returns or continues hides every failure; a NARROW one
// doing the same is often the point (`except KeyError: return None`), so only
// `pass` / `...` count as swallowing there.
const PY_SWALLOW_BROAD = /^(?:pass|\.\.\.|continue|return(?:\s+None)?)$/;
const PY_SWALLOW_NARROW = /^(?:pass|\.\.\.)$/;
const LOWER = { high: "medium", medium: "low", low: "low" };

// Handlers are matched on the structure view (string contents blanked), so a
// `catch {}` inside a string is not one; `documented` compares raw with code.
export default function python(file) {
  const out = [];
  const code = file.structure;
  code.forEach((line, i) => {
    if (!/^\s*except\b/.test(line)) return;
    const inline = /:\s*(\S.*)$/.exec(line.replace(/^\s*except[^:]*/, ""));
    const body = (inline ? inline[1] : nextCodeLine(code, i)?.text ?? "").trim();
    const broad = PY_BROAD.test(line);
    const swallowed = (broad ? PY_SWALLOW_BROAD : PY_SWALLOW_NARROW).test(body);
    const why = documented(file, i, inline ? i : nextCodeLine(code, i)?.at ?? i);
    const sev = (s) => (why ? LOWER[s] : s);
    if (swallowed) {
      out.push({ rule: "swallowed", severity: sev(broad ? "high" : "medium"), line: i + 1, key: line.trim(),
        message: `${broad ? "a broad" : "an"} exception handler that does nothing (\`${body}\`)` });
    } else if (broad) {
      out.push({ rule: "broad-catch", severity: sev("medium"), line: i + 1, key: line.trim(),
        message: "catches every exception; name the failure being handled" });
    }
  });
  return out;
}

