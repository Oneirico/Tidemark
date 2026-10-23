// What the hollow-test checks (#41) share: a test file read as statements
// and assertions, on the two views `comments.mjs` gives. Positions are the
// same in both views, so a span found on the structure view (strings blanked,
// brackets trustworthy) is read back from the code view (string values kept).

/** The file as one string per view, and the offset each line starts at. */
export function texts(file) {
  const code = file.code.join("\n");
  const structure = file.structure.join("\n");
  const starts = [0];
  for (let i = 0; i < structure.length; i++) if (structure[i] === "\n") starts.push(i + 1);
  return { code, structure, starts };
}

export const lineAt = (starts, offset) => {
  let lo = 0, hi = starts.length - 1;
  while (lo < hi) {
    const mid = (lo + hi + 1) >> 1;
    if (starts[mid] <= offset) lo = mid; else hi = mid - 1;
  }
  return lo + 1;
};

// A statement runs to a `;` or a newline outside brackets — a call split over
// lines is one statement, a block opened by `{` on the line is not followed.
const MAX_LINES = 30;

/** The end offset of the statement starting at `from`, read on the structure view. */
export function statementEnd(structure, from, lang) {
  let depth = 0, lines = 0;
  for (let k = from; k < structure.length; k++) {
    const c = structure[k];
    if (c === "(" || c === "[" || (c === "{" && depth > 0)) depth++;
    else if (c === ")" || c === "]" || (c === "}" && depth > 0)) depth--;
    else if (c === "{" && depth === 0) return k; // a block: the statement is its head
    if (depth < 0) return k;
    if (depth === 0 && c === ";" && lang === "js") return k;
    if (c === "\n" && (depth === 0 || ++lines > MAX_LINES)) return k;
  }
  return structure.length;
}

const CODE_EXT = /\.(?:[cm]?[jt]sx?|py|jl|sh)$/;

/** String literals in a span of the code view whose value names a source file. */
export function sourcePaths(span) {
  const out = [];
  for (const m of span.matchAll(/(["'`])((?:\\.|(?!\1).)*?)\1/g)) {
    if (m[1] === "`" && m[2].includes("${")) continue; // built at run time: not one file
    if (m[2].includes("*")) continue; // a glob names many
    if (CODE_EXT.test(m[2])) out.push(m[2]);
  }
  return out;
}

// The calls that open an assertion, per language.
const ASSERT_START = {
  js: /(?:^|[^\w.$])(?:assert(?:\.\w+)?|expect)\s*\(/g,
  py: /^[ \t]*(?:assert\b|self\.assert\w+\s*\()/gm,
  jl: /@test\b/g,
};

/** Every assertion statement: { line, at, code, structure }. */
export function assertions(file, t = texts(file)) {
  const out = [];
  for (const m of t.structure.matchAll(ASSERT_START[file.lang] ?? /$^/g)) {
    const from = m.index + (m[0].match(/^[^\w@]*/)[0].length);
    const to = statementEnd(t.structure, from, file.lang);
    out.push({ line: lineAt(t.starts, from), at: from, code: t.code.slice(from, to), structure: t.structure.slice(from, to) });
  }
  return out;
}

const ASSIGN = {
  js: /(?:^|[;{}\n])[ \t]*(?:export\s+)?(?:const|let|var)?\s*([A-Za-z_$][\w$]*)\s*(?::[^=\n;]+)?=(?![=>])/g,
  py: /^[ \t]*([A-Za-z_]\w*)\s*(?::[^=\n]+)?=(?!=)/gm,
  jl: /^[ \t]*(?:const\s+)?([A-Za-z_]\w*)\s*=(?!=)/gm,
};

/** Every simple assignment: { name, line, at, rhs (code view), rhsStructure }. */
export function assignments(file, t = texts(file)) {
  const out = [];
  for (const m of t.structure.matchAll(ASSIGN[file.lang] ?? /$^/g)) {
    const from = m.index + m[0].length;
    const to = statementEnd(t.structure, from, file.lang);
    out.push({ name: m[1], line: lineAt(t.starts, from), at: from, rhs: t.code.slice(from, to), rhsStructure: t.structure.slice(from, to) });
  }
  return out;
}

const LOOP = {
  js: /\bfor\s*\(\s*(?:const|let|var)\s+([A-Za-z_$][\w$]*)\s+of\s+/g,
  py: /\bfor\s+([A-Za-z_]\w*)\s+in\s+/g,
  jl: /\bfor\s+([A-Za-z_]\w*)\s+(?:in|=|∈)\s+/g,
};

/** Every `for (const x of …)` / `for x in …`: { name, at, over (code view) }. */
export function loops(file, t = texts(file)) {
  const out = [];
  for (const m of t.structure.matchAll(LOOP[file.lang] ?? /$^/g)) {
    const from = m.index + m[0].length;
    let to = from, depth = 0;
    for (; to < t.structure.length; to++) {
      const c = t.structure[to];
      if ("([".includes(c)) depth++;
      else if (")]".includes(c) && --depth < 0) break;
      else if (depth === 0 && /[:\n{]/.test(c)) break;
    }
    out.push({ name: m[1], at: m.index, over: t.code.slice(from, to) });
  }
  return out;
}

export const escapeRe = (s) => s.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
export const mentions = (span, name) => new RegExp(`(?<![\\w$.])${escapeRe(name)}(?![\\w$])`).test(span);
