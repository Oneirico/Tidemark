// Tag dispatch (#44). Code that branches on a tag — `file.lang === "py"`,
// `switch (node.kind)`, `elif view.kind == "table"` — where it could call an
// interface. One branch is not the fault; the same tag branched on in many
// places is: every new variant is an edit in each of them, and the one that
// is missed fails quietly (shotgun surgery; Replace Conditional with
// Polymorphism). Graded by spread, because spread is the cost.
//
//   branch site    a function (or a file's top level) that compares one
//                  discriminator with two or more distinct tags; a single
//                  guard is not dispatch;
//   discriminator  the subject's last name (`file.lang` → `lang`). Sites of
//                  one name that share a tag value are one discriminator, so
//                  the DOM's `e.type` and an AST's `node.type` stay apart;
//   lookups        `PACKS[file.lang]`, `HANDLERS.get(kind)` — dispatch through
//                  a table. Counted and shown, never graded: they are the cure.
//
// Not tags: `typeof`/`isinstance` (narrowing), environment variables
// (`config-in-code`'s), ALL_CAPS constants, and `ignore` (default: the
// keyboard's `key` and `code`, and `platform`). Tests are not read. What a
// language calls a comparison, a switch and a lookup is its pack's
// (`lang/index.mjs`, capability `dispatch`). One finding per file holding
// sites, keyed by the discriminator, measured by that file's sites, graded on
// the whole spread.
import { FINDERS } from "./functions.mjs";
import { packOf } from "./lang/index.mjs";
import { texts, lineAt, closeBrace, indentOf } from "./spans.mjs";

const DEFAULT_IGNORE = ["key", "code", "platform"];
const DEFAULT_GRADES = { low: { sites: 3, files: 2 }, medium: { sites: 6, files: 3 }, high: { sites: 12, files: 6 } };
const lastName = (subject) => subject.replace(/\?/g, "").split(".").pop();

/** Where each comparison sits: the innermost function holding the line, or the top level. */
function scopes(file) {
  const fns = (FINDERS[file.lang]?.(file.code, file.structure) ?? []).map((f, i) => ({ i, from: f.line, to: f.end, span: f.end - f.line }));
  return (line) => fns.filter((f) => f.from <= line && line <= f.to).sort((a, b) => a.span - b.span)[0]?.i ?? "top";
}

/** A tag compared in code (not inside a string), with what it is compared to. */
function accept(d, t, at, subject, value, ignore) {
  if (t.structure[at] !== t.code[at] || d.ignoreBefore?.test(t.code.slice(Math.max(0, at - 14), at))) return null;
  if (d.environment?.test(subject)) return null;
  const name = lastName(subject);
  // A one-letter name is a loop's local, not a discriminator anyone else shares.
  if (ignore.has(name) || name.length < 2 || /^[A-Z0-9_]+$/.test(name) || value === undefined) return null;
  return name;
}

/** The end of a switch's body: its braces, or the lines indented under its head. */
function bodyEnd(t, m, blocks) {
  if (blocks === "braces") return closeBrace(t.structure, m.index + m[0].length - 1);
  const head = t.structure.slice(t.starts[lineAt(t.starts, m.index) - 1]).split("\n");
  let n = 1;
  while (n < head.length && (head[n].trim() === "" || indentOf(head[n]) > indentOf(head[0]))) n++;
  return t.starts[lineAt(t.starts, m.index) - 1] + head.slice(0, n).join("\n").length;
}

/** Every comparison of a subject with a tag in one file: [{ name, value, line }]. */
function comparisons(file, t, d, ignore) {
  const out = [];
  const add = (at, subject, value) => {
    const name = accept(d, t, at, subject, value, ignore);
    if (name) out.push({ name, value, line: lineAt(t.starts, at) });
  };
  for (const c of d.compare ?? []) for (const m of t.code.matchAll(c.re)) { const p = c.pick(m); add(m.index + m[0].indexOf(p.subject), p.subject, p.value); }
  if (d.switches) {
    for (const m of t.code.matchAll(d.switches.head)) {
      const subject = d.switches.subject(m);
      const body = t.code.slice(m.index, bodyEnd(t, m, d.switches.blocks));
      for (const c of body.matchAll(d.switches.cases)) add(m.index + m[0].indexOf(subject), subject, d.switches.value(c));
    }
  }
  if (d.within) {
    for (const m of t.code.matchAll(d.within.re)) for (const v of m[2].matchAll(d.within.values)) add(m.index, m[1], v[1]);
  }
  return out;
}

/** Table lookups keyed by a discriminator: name -> count. */
function lookups(t, d) {
  const out = new Map();
  for (const m of t.code.matchAll(d.lookup ?? /$^/g)) {
    const subject = m.slice(1).find(Boolean);
    if (!subject || t.structure[m.index] !== t.code[m.index]) continue;
    out.set(lastName(subject), (out.get(lastName(subject)) ?? 0) + 1);
  }
  return out;
}

/** Branch sites in one file: [{ file, name, values: Set, line }] — a scope comparing a name with 2+ tags. */
export function sitesIn(file, ignore) {
  const d = packOf(file).dispatch;
  const t = texts(file);
  const scopeOf = scopes(file);
  const byScope = new Map();
  for (const c of comparisons(file, t, d, ignore)) {
    const k = `${scopeOf(c.line)}|${c.name}`;
    const site = byScope.get(k) ?? byScope.set(k, { file: file.rel, name: c.name, values: new Set(), line: c.line }).get(k);
    site.values.add(c.value);
    site.line = Math.min(site.line, c.line);
  }
  return { sites: [...byScope.values()].filter((s) => s.values.size >= 2), lookups: lookups(t, d) };
}

// Two sites are one discriminator when they share two tags, and at least half
// the smaller's: one common word ("refused", "table") does not join two unions.
const sameTags = (a, b) => {
  let shared = 0;
  for (const v of a) if (b.has(v)) shared++;
  return shared >= 2 && shared * 2 >= Math.min(a.size, b.size);
};

/** Sites of one name that share their tags, joined: [[site, …], …]. */
function clusters(sites) {
  const parent = sites.map((_, i) => i);
  const find = (i) => (parent[i] === i ? i : (parent[i] = find(parent[i])));
  for (let i = 0; i < sites.length; i++) {
    for (let j = i + 1; j < sites.length; j++) if (sameTags(sites[i].values, sites[j].values)) parent[find(j)] = find(i);
  }
  const groups = new Map();
  sites.forEach((s, i) => (groups.get(find(i)) ?? groups.set(find(i), []).get(find(i))).push(s));
  return [...groups.values()];
}

function grade(sites, files, grades) {
  for (const g of ["high", "medium", "low"]) if (sites >= grades[g].sites && files >= grades[g].files) return g;
  return null;
}

/** The findings for one discriminator: one per file holding its sites. */
function report(key, group, lookupCount, grades) {
  const files = new Map();
  for (const s of group) (files.get(s.file) ?? files.set(s.file, []).get(s.file)).push(s);
  const severity = grade(group.length, files.size, grades);
  if (!severity) return [];
  const name = group[0].name;
  const values = [...new Set(group.flatMap((s) => [...s.values]))].sort();
  const cure = lookupCount
    ? `${lookupCount} lookup(s) by ${name} already dispatch through a table — route these through it`
    : "an interface (a table of handlers, a method per variant) makes a new variant one edit";
  return [...files].map(([file, here]) => ({
    rule: "branch", severity, file, line: Math.min(...here.map((s) => s.line)), key, measure: here.length,
    message: `${name} is branched on in ${group.length} places across ${files.size} files (${here.length} here; ` +
      `${values.slice(0, 5).join(", ")}${values.length > 5 ? ", …" : ""}) — ${cure}`,
  }));
}

export default {
  id: "tag-dispatch",
  title: "Build on an interface, not on a tag",
  practice: "open-practices: reduce-coupling-between-abstractions; Fowler, Replace Conditional with Polymorphism",
  description: "The same tag branched on across files (`kind === \"a\"`, `switch (lang)`), graded by how far it has spread.",
  settings: {
    ignore: { type: "array", items: { type: "string" }, description: "Discriminator names that are not tags here, beside the defaults (key, code, platform)." },
    grades: {
      type: "object",
      description: "Branch sites and files a discriminator needs for each severity. Defaults: low 3 in 2 files, medium 6 in 3, high 12 in 6.",
      properties: Object.fromEntries(Object.keys(DEFAULT_GRADES).map((g) => [g, {
        type: "object", properties: { sites: { type: "number" }, files: { type: "number" } }, additionalProperties: false,
      }])),
      additionalProperties: false,
    },
  },
  run({ files }, settings) {
    const ignore = new Set([...DEFAULT_IGNORE, ...(settings.ignore ?? [])]);
    const grades = Object.fromEntries(Object.entries(DEFAULT_GRADES).map(([g, v]) => [g, { ...v, ...settings.grades?.[g] }]));
    const all = [];
    const lookupsBy = new Map();
    for (const file of files) {
      if (file.isTest || !packOf(file).dispatch) continue;
      const { sites, lookups: found } = sitesIn(file, ignore);
      all.push(...sites);
      for (const [n, k] of found) lookupsBy.set(n, (lookupsBy.get(n) ?? 0) + k);
    }
    const byName = new Map();
    for (const s of all) (byName.get(s.name) ?? byName.set(s.name, []).get(s.name)).push(s);
    const out = [];
    for (const [name, sites] of byName) {
      const groups = clusters(sites);
      for (const group of groups) {
        // One discriminator by this name is keyed by the name; several are told apart by their first tag.
        const key = groups.length === 1 ? name : `${name}:${[...new Set(group.flatMap((s) => [...s.values]))].sort()[0]}`;
        out.push(...report(key, group, lookupsBy.get(name) ?? 0, grades));
      }
    }
    return out;
  },
};
