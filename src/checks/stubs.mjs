// Scaffolding left in runtime code (#16). Generated code says "later" a lot:
// a TODO where the auth check should be, a function that raises
// NotImplementedError, a body that is only `pass`. Each is a decision
// deferred into production.
//
//   marker           TODO / FIXME / XXX / HACK in a comment — low, medium when
//                    it names auth, security, validation, a secret or a permission;
//   not-implemented  NotImplementedError, `throw new Error("not implemented")`,
//                    Julia `error("not implemented")` — medium; an abstract
//                    method (`@abstractmethod`) is a contract, not a stub;
//   empty-body       a Python function whose whole body is `pass` or returns an
//                    empty literal — low; `...` is a Protocol or overload stub
//                    by convention and is left alone;
//   placeholder      "lorem ipsum" in a runtime string — low.
//
// Runtime code only: tests and fixtures stub on purpose.

const MARKER = /\b(TODO|FIXME|XXX|HACK)\b[:(\s]?(.*)$/;
const SENSITIVE = /\b(auth\w*|secur\w*|validat\w*|sanitis\w*|sanitiz\w*|secret\w*|password\w*|token\w*|permission\w*|csrf|xss|inject\w*)\b/i;
const NOT_IMPLEMENTED = {
  py: /\braise\s+NotImplementedError\b/,
  js: /\bthrow\s+new\s+Error\(\s*(["'`])\s*(?:not\s+implemented|todo|unimplemented)\b/i,
  jl: /\berror\(\s*"\s*(?:not\s+implemented|todo|unimplemented)\b/i,
};
const PLACEHOLDER = /lorem\s+ipsum/i;

// A marker is the first word of its comment — `// TODO: x`, `# FIXME(x)`, a
// block comment's ` * HACK` line. Prose that mentions one, or quotes an
// example of one, is not a marker. The comment starts where the code view
// (comments blanked) ends.
const ONLY_OPENER = /^\s*(?:\/\/+|#+|\/\*+|\*+|--)?\s*$/;

function markerAt(raw, code) {
  const m = MARKER.exec(raw);
  if (!m) return null;
  const commentStart = code.trimEnd().length;
  if (m.index < commentStart) return null; // in code or a string
  return ONLY_OPENER.test(raw.slice(commentStart, m.index)) ? m : null;
}

/** Whether the `def` on line `defLine` is decorated `@abstractmethod` — its own decorators only. */
function isAbstract(structure, defLine) {
  for (let j = defLine - 1; j >= 0 && /^\s*@/.test(structure[j]); j--) {
    if (/@(?:abc\.)?abstractmethod\b/.test(structure[j])) return true;
  }
  return false;
}

/** The line of the `def` enclosing line `i` (nearest one above, less indented), or -1. */
function enclosingDef(structure, i) {
  const indent = structure[i].length - structure[i].trimStart().length;
  for (let j = i - 1; j >= 0; j--) {
    const m = /^(\s*)(?:async\s+)?def\s/.exec(structure[j]);
    if (m && m[1].length < indent) return j;
  }
  return -1;
}

function pythonEmptyBodies(file) {
  const out = [];
  const s = file.structure;
  s.forEach((l, i) => {
    const m = /^(\s*)(?:async\s+)?def\s+(\w+)\s*\(.*\)\s*(?:->[^:]*)?:\s*(\S.*)?$/.exec(l);
    if (!m) return;
    const body = [];
    if (m[3]) body.push(m[3]);
    else for (let j = i + 1; j < s.length && (s[j].trim() === "" || s[j].length - s[j].trimStart().length > m[1].length); j++) if (s[j].trim()) body.push(s[j].trim());
    if (body.length !== 1 || !/^(?:pass|return(?:\s+(?:None|\{\}|\[\]|""|''|0|False))?)$/.test(body[0])) return;
    if (isAbstract(s, i) || /^__\w+__$/.test(m[2])) return;
    out.push({ rule: "empty-body", severity: "low", line: i + 1, key: m[2], message: `${m[2]}() does nothing (\`${body[0]}\`) — finish it, or say why it is empty` });
  });
  return out;
}

export default {
  id: "stubs",
  title: "No scaffolding left in runtime code",
  practice: "Decisions deferred into production; generated code says \"later\" a lot",
  description: "TODO/FIXME markers, not-implemented raises, empty Python bodies and placeholder text in runtime code.",
  run({ files }) {
    const out = [];
    for (const file of files) {
      if (file.isTest) continue;
      file.raw.forEach((raw, i) => {
        const marker = markerAt(raw, file.code[i] ?? "");
        if (marker) {
          const sensitive = SENSITIVE.test(marker[2]);
          out.push({ rule: "marker", severity: sensitive ? "medium" : "low", file: file.rel, line: i + 1,
            key: `${marker[1]}|${marker[2].trim().slice(0, 60)}`,
            message: `${marker[1]}${sensitive ? " on a security-relevant line" : ""}: ${marker[2].trim().slice(0, 100)}` });
        }
        const ni = NOT_IMPLEMENTED[file.lang];
        if (ni && ni.test(file.code[i] ?? "") && !(file.lang === "py" && isAbstract(file.structure, enclosingDef(file.structure, i)))) {
          out.push({ rule: "not-implemented", severity: "medium", file: file.rel, line: i + 1, key: (file.code[i] ?? "").trim().slice(0, 80),
            message: "not implemented — a caller reaching this fails at run time, not at review" });
        }
        if (PLACEHOLDER.test(file.code[i] ?? "") && (file.structure[i] ?? "") !== (file.code[i] ?? "")) {
          out.push({ rule: "placeholder", severity: "low", file: file.rel, line: i + 1, key: "lorem-ipsum",
            message: "placeholder text in runtime code" });
        }
      });
      if (file.lang === "py") for (const f of pythonEmptyBodies(file)) out.push({ ...f, file: file.rel });
    }
    return out;
  },
};
