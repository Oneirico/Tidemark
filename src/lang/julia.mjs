// Julia, for the checks that know a language through a pack (index.mjs
// names the capabilities). Julia's own answer to tag dispatch is multiple
// dispatch on types; a chain of `x == :a` / `x === "b"` is what it replaces.
import { indentOf, countIn, relativeModule } from "./spans.mjs";
import functions from "./julia-functions.mjs";
import health from "./julia-health.mjs";
import errors from "./julia-errors.mjs";

// A Julia test is an assertion macro; @testset only groups them.
const DEFINITIONS = /@test(?:_throws|_logs|_warn|_nowarn|_broken|_skip)?\b(?!set)/g;

/** The `@test`s inside the `if` on line `line`, up to its `end`. */
function gated(file, t, at, line) {
  const s = file.structure, i = line - 1;
  let end = i + 1;
  while (end < s.length && !(indentOf(s[end]) <= indentOf(s[i]) && /^\s*(?:end|else|elseif)\b/.test(s[end]))) end++;
  return countIn(s.slice(i + 1, end), DEFINITIONS);
}

const NONZERO = String.raw`(?!0\s*[,)])[\w$.]+`;
const SUBJECT = String.raw`((?:[A-Za-z_]\w*\.)*[A-Za-z_]\w*)`;
// A tag: a symbol (`:table`) or a short identifier-like string.
const TAG = String.raw`(?::([A-Za-z_]\w*)|"([A-Za-z_][\w.:/-]{0,39})")`;

export default {
  id: "jl",
  extensions: [".jl"],
  syntax: {
    quotes: ['"""', '"'], multiline: ['"""'], line: "#", block: ["#=", "=#"], special: /["#]/g,
    lineCommentAt: (src, i) => (i === 0 || /[\s;(]/.test(src[i - 1])) && src[i + 1] !== "=",
  },
  functions,
  health,
  errors,
  stubs: { notImplemented: /\berror\(\s*"\s*(?:not\s+implemented|todo|unimplemented)\b/i },
  // Ways to make a gate pass without satisfying it (escape-hatches); `code: true` matches the structure view.
  hatches: [
      { kind: "test-skip", re: /@test_skip\b/, code: true, severity: "low", what: "a test is skipped" },
      { kind: "test-broken", re: /@test_broken\b/, code: true, severity: "low", what: "a test is marked broken" },
  ],
  // `reads`: group 1 names a variable read; `defaults`: a read with a fallback, the fallback in group `v` (config-in-code).
  env: {
    reads: [/ENV\[\s*"([A-Z][A-Z0-9_]*)"\s*\]/g, /(?:get|haskey)\(\s*ENV\s*,\s*"([A-Z][A-Z0-9_]*)"/g],
    defaults: [/get\(\s*ENV\s*,\s*"([A-Z][A-Z0-9_]*)"\s*,\s*(")(?<v>[^"]*)"/g],
  },
  tests: { definitions: DEFINITIONS },
  modules: { imports: (line) => [...line.matchAll(/^\s*(?:using|import)\s+([\w.]+)/g)].map((m) => m[1]), relative: relativeModule },
  statementEnd: null,
  code: {
    assertStart: /@test\b/g,
    assign: /^[ \t]*(?:const\s+)?([A-Za-z_]\w*)\s*=(?!=)/gm,
    loop: /\bfor\s+([A-Za-z_]\w*)\s+(?:in|=|∈)\s+/g,
  },
  reads: {
    read: /\bread(?:lines)?\s*\(/,
    negated: /!\s*occursin|@test\s+!|\bisnothing\b|===?\s*nothing\b/,
  },
  gates: {
    // Julia runs the block when the variable IS set: `if haskey(ENV, "X")`.
    sites: [{ re: /^\s*if\s+(?=[^\n]*\bENV\b)/gm, end: (s, from) => s.indexOf("\n", from) }],
    runsWhenSet: true,
    envMark: (expr, name, mark) => expr.replace(new RegExp(`ENV\\[\\s*"${name}"\\s*\\]|(?:get|haskey)\\(\\s*ENV\\s*,\\s*"${name}"[^)]*\\)`, "g"), mark + name),
    gated,
    imports: () => [],
  },
  equality: (as) => {
    const m = /^@test\s+(.+?)\s*==\s*(.+?)\s*$/s.exec(as.code.trim());
    return m ? [m[1], m[2]] : null;
  },
  golden: { cond: /\bif\s+[^\n]*!\s*isfile\(\s*([\w.]+)/g, write: /\bwrite\s*\(/ },
  sleeps: [new RegExp(String.raw`\bsleep\s*\(\s*(${NONZERO})\s*\)`, "g")],
  mutate: {
    blockStart: /^(?:function|macro|module|struct|mutable|abstract|if|elseif|else|for|while|let|begin|try|catch|finally|end|using|import|export|const|#|@)/,
    guard: (indent, body) => (/[,\\]$/.test(body) ? null : `${indent}false && (${body})`),
    discard(line) {
      const m = /^(\s*)([\w.]+)\s*=\s*([^=].*?)\s*$/.exec(line);
      return m && { indent: m[1], name: m[2], rhs: m[3], text: `${m[1]}${m[3]}` };
    },
  },
  dispatch: {
    compare: [
      { re: new RegExp(String.raw`(?<![\w.:])${SUBJECT}\s*[!=]==?\s*${TAG}`, "g"), pick: (m) => ({ subject: m[1], value: m[2] ?? m[3] }) },
    ],
    lookup: new RegExp(String.raw`[\w\])]\s*\[\s*${SUBJECT}\s*\]|\bget\(\s*\w+\s*,\s*${SUBJECT}\s*,`, "g"),
    ignoreBefore: /\btypeof\s*\(\s*$/,
    environment: /^ENV\b/,
  },
};
