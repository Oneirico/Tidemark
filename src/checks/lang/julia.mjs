// Julia, for the checks that know a language through a pack (index.mjs
// names the capabilities). Julia's own answer to tag dispatch is multiple
// dispatch on types; a chain of `x == :a` / `x === "b"` is what it replaces.
import { countTests } from "../test-count.mjs";
import { indentOf } from "../spans.mjs";

/** The `@test`s inside the `if` on line `line`, up to its `end`. */
function gated(file, t, at, line) {
  const s = file.structure, i = line - 1;
  let end = i + 1;
  while (end < s.length && !(indentOf(s[end]) <= indentOf(s[i]) && /^\s*(?:end|else|elseif)\b/.test(s[end]))) end++;
  return countTests(s.slice(i + 1, end), "jl");
}

const NONZERO = String.raw`(?!0\s*[,)])[\w$.]+`;
const SUBJECT = String.raw`((?:[A-Za-z_]\w*\.)*[A-Za-z_]\w*)`;
// A tag: a symbol (`:table`) or a short identifier-like string.
const TAG = String.raw`(?::([A-Za-z_]\w*)|"([A-Za-z_][\w.:/-]{0,39})")`;

export default {
  id: "jl",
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
