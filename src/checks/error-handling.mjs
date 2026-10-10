// Fail loudly, at the right layer. Two rules:
//
//   broad-catch  `except Exception`, a bare `except:` — catches the bug along
//                with the failure it meant to handle;
//   swallowed    a handler that does nothing: `except …: pass`, an empty
//                `catch {}`, `.catch(() => {})`, Julia's `catch; end`. The
//                error is gone and so is the evidence.
//
// A linter's own suppression (`# noqa: BLE001`) does not waive these: that
// comment is exactly the habit this check counts. Use `tidemark: allow`.
// A handler whose author wrote down why (a comment on the handler or in its
// body) is still counted, one severity lower: documented, not hidden.

const PY_BROAD = /^\s*except\s*(?::|(?:\(\s*)?(?:Exception|BaseException)\b)/;
// A broad handler that returns or continues hides every failure; a NARROW one
// doing the same is often the point (`except KeyError: return None`), so only
// `pass` / `...` count as swallowing there.
const PY_SWALLOW_BROAD = /^(?:pass|\.\.\.|continue|return(?:\s+None)?)$/;
const PY_SWALLOW_NARROW = /^(?:pass|\.\.\.)$/;
const JS_EMPTY_CATCH = /\bcatch\s*(?:\([^)]*\))?\s*\{\s*\}/;
const JS_EMPTY_PROMISE_CATCH = /\.catch\(\s*(?:\([^)]*\)|\w+)?\s*=>\s*\{\s*\}\s*\)/;
// `.catch(() => null)` turns the failure into a value the caller must handle —
// lossy (the error is gone) but visible, so it counts low.
const JS_PROMISE_TO_VALUE = /\.catch\(\s*(?:\([^)]*\)|\w+)?\s*=>\s*(?:undefined|null|void 0|false|\[\]|\{\s*\})\s*\)/;

const LOWER = { high: "medium", medium: "low", low: "low" };
// Comment text the blanked copy dropped, on lines from..to — the author's "why".
function documented(file, from, to) {
  for (let j = from; j <= to && j < file.raw.length; j++) {
    if (file.raw[j].trim() !== file.code[j].trim()) return true;
  }
  return false;
}

function nextCodeLine(code, i) {
  for (let j = i + 1; j < code.length; j++) if (code[j].trim() !== "") return { text: code[j], at: j };
  return null;
}

// Handlers are matched on the structure view (string contents blanked), so a
// `catch {}` inside a string is not one; `documented` compares raw with code.
function python(file) {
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

function javascript(file) {
  const out = [];
  const code = file.structure;
  code.forEach((line, i) => {
    const next = nextCodeLine(code, i);
    const multiLineEmpty = /\bcatch\s*(?:\([^)]*\))?\s*\{\s*$/.test(line) && next && /^\s*\}/.test(next.text);
    if (JS_EMPTY_CATCH.test(line) || multiLineEmpty || JS_EMPTY_PROMISE_CATCH.test(line) || JS_PROMISE_TO_VALUE.test(line)) {
      const why = documented(file, i, multiLineEmpty ? next.at : i) ||
        (!JS_EMPTY_CATCH.test(line) && !multiLineEmpty && !JS_EMPTY_PROMISE_CATCH.test(line));
      out.push({ rule: "swallowed", severity: why ? "low" : "medium", line: i + 1, key: line.trim().replace(/\s+/g, " ").slice(0, 80),
        message: "an empty catch: the error is discarded without a trace" });
    }
  });
  return out;
}

function julia(file) {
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

const BY_LANG = { py: python, js: javascript, jl: julia };

export default {
  id: "error-handling",
  title: "Errors fail loudly",
  practice: "Fail closed; open-practices: treat-broken-builds-like-outages (in code: never hide a failure)",
  description: "Broad exception handlers and handlers that swallow the error.",
  run({ files }) {
    const out = [];
    for (const file of files) {
      if (file.isTest) continue;
      const scan = BY_LANG[file.lang];
      if (scan) for (const f of scan(file)) out.push({ ...f, file: file.rel });
    }
    return out;
  },
};
