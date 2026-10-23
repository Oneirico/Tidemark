// Python's scaffolding, for `stubs` (whose header says what counts): an
// abstract method is a contract, not a stub; a body of only `pass` is one.

/** Whether the `def` on line `defLine` is decorated `@abstractmethod` — its own decorators only. */
export function isAbstract(structure, defLine) {
  for (let j = defLine - 1; j >= 0 && /^\s*@/.test(structure[j]); j--) {
    if (/@(?:abc\.)?abstractmethod\b/.test(structure[j])) return true;
  }
  return false;
}

/** The line of the `def` enclosing line `i` (nearest one above, less indented), or -1. */
export function enclosingDef(structure, i) {
  const indent = structure[i].length - structure[i].trimStart().length;
  for (let j = i - 1; j >= 0; j--) {
    const m = /^(\s*)(?:async\s+)?def\s/.exec(structure[j]);
    if (m && m[1].length < indent) return j;
  }
  return -1;
}

export function emptyBodies(file) {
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

