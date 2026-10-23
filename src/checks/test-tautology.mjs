// Tests that cannot fail (#41). Each passes whatever the code does:
//
//   self-equal     the same expression on both sides of an equality
//                  (`assert.equal(slug(d), slug(d))`) — low;
//   constant-echo  an imported CONSTANT asserted equal to a literal
//                  (`assert.equal(MAX_COMPARE, 4)`): a second copy of the
//                  value, checked against the first; nothing reads it — low;
//   self-golden    a test that writes its golden fixture when the fixture is
//                  missing, then compares the code with what the code just
//                  wrote — medium: delete the fixture and the test passes.
//
// An expected value computed by the code's own rule is the same defect in
// general, and needs a reader to see it (ADR-0002 §2.1).
import { texts, assertions, lineAt } from "./test-text.mjs";

/** Top-level arguments of the call whose `(` is at `open` (code-view slices), and where the call ends. */
function args(t, open) {
  const list = [];
  let depth = 0, start = open + 1;
  for (let k = open; k < t.structure.length; k++) {
    const c = t.structure[k];
    if ("([{".includes(c)) depth++;
    else if (")]}".includes(c) && --depth === 0) { list.push(t.code.slice(start, k)); return { list, end: k }; }
    else if (c === "," && depth === 1) { list.push(t.code.slice(start, k)); start = k + 1; }
  }
  return { list, end: t.structure.length };
}

const norm = (s) => s.replace(/\s+/g, "");
const CONSTANT = /^(?:[\w$]+\.)?[A-Z][A-Z0-9_]{2,}$/; // `MAX`, `mod.MAX` — not `row.totals.USD`, which is data
const LITERAL = /^(?:-?[\d_]+(?:\.[\d_]+)?|(["'`])(?:(?!\1)[^\\]|\\.)*\1|true|false|True|False)$/;

/** The two sides of an equality assertion, or null. */
function sides(as, t, lang) {
  if (lang === "js") {
    const eq = /^assert\.(?:equal|strictEqual|deepEqual|deepStrictEqual)\s*\(/.exec(as.code);
    if (eq) return args(t, as.at + eq[0].length - 1).list.slice(0, 2);
    const ex = /^expect\s*\(/.exec(as.code);
    if (!ex) return null;
    const actual = args(t, as.at + ex[0].length - 1);
    const m = /^\s*\.(?:toBe|toEqual|toStrictEqual)\s*\(/.exec(t.structure.slice(actual.end + 1));
    if (!m) return null;
    return [actual.list[0], args(t, actual.end + m[0].length).list[0] ?? ""];
  }
  const m = (lang === "py" ? /^assert\s+(.+?)\s*==\s*(.+?)\s*(?:,\s*["f].*)?$/s : /^@test\s+(.+?)\s*==\s*(.+?)\s*$/s).exec(as.code.trim());
  return m ? [m[1], m[2]] : null;
}

// Writes the expected file when it is absent: `if (!existsSync(F)) writeFileSync(F, …)`.
const GOLDEN = {
  js: { cond: /\bif\s*\([^\n]*!\s*(?:fs\.)?existsSync\(\s*([\w$.]+)/g, write: /\bwriteFile(?:Sync)?\s*\(/ },
  py: { cond: /\bif\s+[^\n]*\bnot\s+(?:os\.path\.exists\(\s*)?([\w.]+?)(?:\.exists\(\)|\))/g, write: /\.write_(?:text|bytes)\s*\(|\bjson\.dump\s*\(|\bopen\([^)]*["'][wa]/ },
  jl: { cond: /\bif\s+[^\n]*!\s*isfile\(\s*([\w.]+)/g, write: /\bwrite\s*\(/ },
};

function goldens(file, t) {
  const g = GOLDEN[file.lang];
  const out = [];
  // On the structure view: a fixture's source quoted in a string is not code.
  for (const m of t.structure.matchAll(g.cond)) {
    const line = lineAt(t.starts, m.index);
    const window = file.structure.slice(line - 1, line + 3).join("\n");
    if (g.write.test(window)) out.push({ line, key: m[1] });
  }
  return out;
}

export default {
  id: "test-tautology",
  title: "Tests can fail",
  practice: "open-practices: implement-tdd; a test whose expected value is the code's own output proves nothing",
  description: "Assertions of an expression against itself, of a constant against its own literal, and golden fixtures a test regenerates when missing.",
  run({ files }) {
    const out = [];
    for (const file of files) {
      if (!file.isTest || !GOLDEN[file.lang]) continue;
      const t = texts(file);
      for (const as of assertions(file, t)) {
        const pair = sides(as, t, file.lang);
        if (!pair || pair.length < 2) continue;
        const [a, b] = pair.map((s) => s.trim());
        if (a && norm(a) === norm(b)) {
          out.push({ rule: "self-equal", severity: "low", file: file.rel, line: as.line, key: norm(a),
            message: `${a.slice(0, 60)} is asserted equal to itself — it cannot fail` });
        } else {
          const [name, lit] = CONSTANT.test(a) && LITERAL.test(b) ? [a, b] : CONSTANT.test(b) && LITERAL.test(a) ? [b, a] : [];
          if (name) out.push({ rule: "constant-echo", severity: "low", file: file.rel, line: as.line, key: name,
            message: `${name} is asserted equal to its own value, ${lit.slice(0, 40)} — a second copy, not a check of anything that reads it` });
        }
      }
      for (const g of goldens(file, t)) {
        out.push({ rule: "self-golden", severity: "medium", file: file.rel, line: g.line, key: g.key,
          message: `the expected file ${g.key} is written by the test when it is missing — delete it and the test passes against whatever the code does` });
      }
    }
    return out;
  },
};
