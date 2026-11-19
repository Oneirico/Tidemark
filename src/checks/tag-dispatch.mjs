// Tag dispatch (#44). Code that branches on a tag — `file.lang === "py"`,
// `switch (node.kind)`, `elif view.kind == "table"` — where it could call an
// interface. One branch is not the fault; one closed VOCABULARY switched on in
// many files is: every new member is an edit in each of them, and the one
// that is missed fails quietly (shotgun surgery; Replace Conditional with
// Polymorphism). Graded by spread, because spread is the cost.
//
//   branch site  a function (or a file's top level) that compares one subject
//                with `arms` (default 3) or more distinct tags: `===` ladders,
//                ternaries, switch/case, Python elif/match/`in (…)`,
//                `[…].includes(x)`, Julia symbols;
//   vocabulary   sites joined by their tags, not by the subject's name — "kind"
//                names dozens of unrelated unions, and one union is reached as
//                `a.kind`, `kind` and `start` alike. Two sites join when they
//                share three tags, or two with Jaccard ≥ 0.5;
//   tables       object or dict literals keyed by a vocabulary that is also
//                branched on (a table joins by Jaccard ≥ 0.5 alone, so one
//                wide table does not bridge vocabularies). One table is the registry — the cure, credited;
//                tables in several files are the knowledge about one member
//                spread across them, and each counts as a site;
//   lookups      `PACKS[file.lang]`, `HANDLERS.get(kind)`: credited, never graded.
//
// Not tags: `typeof`/`isinstance` (narrowing, and a copied coercion helper is
// duplication, not dispatch), environment variables (`config-in-code`'s),
// ALL_CAPS constants, one-letter locals, and `ignore` (default: the
// keyboard's `key` and `code`, and `platform`). A sanctioned convention — one
// exhaustive switch per owning component over its own event union — is named
// in `allow` with its reason. Tests are not read. What a language calls a
// comparison, a switch, a table and a lookup is its pack's (`lang/index.mjs`,
// capability `dispatch`). One finding per file, keyed by the vocabulary's
// three most common tags, measured by that file's sites, graded on the spread.
import { functionsOf } from "./functions.mjs";
import { packOf } from "../lang/index.mjs";
import { texts, lineAt, closeBrace, indentOf } from "../lang/spans.mjs";

const DEFAULT_IGNORE = ["key", "code", "platform"];
const DEFAULT_GRADES = { low: { sites: 3, files: 2 }, medium: { sites: 6, files: 3 }, high: { sites: 12, files: 6 } };
const lastName = (subject) => subject.replace(/\?/g, "").split(".").pop();

/** Where each comparison sits: the innermost function holding the line, or the top level. */
function scopes(file) {
  const fns = functionsOf(file).map((f, i) => ({ i, from: f.line, to: f.end, span: f.end - f.line }));
  return (line) => fns.filter((f) => f.from <= line && line <= f.to).sort((a, b) => a.span - b.span)[0]?.i ?? "top";
}

// A one-letter name is a loop's local and an ALL_CAPS one a constant: neither
// is a discriminator anyone else shares.
const sharedName = (name, ignore) => !ignore.has(name) && name.length >= 2 && !/^[A-Z0-9_]+$/.test(name);

/** A tag compared in code (not inside a string), with what it is compared to. `on`: { d, t, ignore }. */
function accept({ d, t, ignore }, at, subject, value) {
  if (t.structure[at] !== t.code[at] || d.ignoreBefore?.test(t.code.slice(Math.max(0, at - 14), at))) return null;
  if (d.environment?.test(subject) || value === undefined) return null;
  const name = lastName(subject);
  return sharedName(name, ignore) ? name : null;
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
// The three shapes a comparison takes, each calling add(at, subject, value).
function compared(t, d, add) {
  for (const c of d.compare ?? []) for (const m of t.code.matchAll(c.re)) { const p = c.pick(m); add(m.index + m[0].indexOf(p.subject), p.subject, p.value); }
}

function switched(t, s, add) {
  for (const m of t.code.matchAll(s.head)) {
    const subject = s.subject(m);
    const body = t.code.slice(m.index, bodyEnd(t, m, s.blocks));
    for (const c of body.matchAll(s.cases)) add(m.index + m[0].indexOf(subject), subject, s.value(c));
  }
}

function listed(t, w, add) {
  for (const m of t.code.matchAll(w.re)) {
    const { subject, list } = w.pick(m);
    for (const v of list.matchAll(w.values)) add(m.index + m[0].indexOf(subject), subject, v[1]);
  }
}

function comparisons(file, t, d, ignore) {
  const out = [];
  const add = (at, subject, value) => {
    const name = accept({ d, t, ignore }, at, subject, value);
    if (name) out.push({ name, value, line: lineAt(t.starts, at) });
  };
  compared(t, d, add);
  if (d.switches) switched(t, d.switches, add);
  if (d.within) listed(t, d.within, add);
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

/**
 * Per-member tables: object / dict literals with `arms` or more keys, two
 * thirds of whose values have one shape (the pack's `table.shapes`: strings,
 * regexes, handlers …) — what each member maps to. A record, whose values are
 * names and calls of every kind, is not one.
 */
function tables(t, d, arms) {
  const out = [];
  for (const m of t.structure.matchAll(d.table?.open ?? /$^/g)) {
    const open = m.index + m[0].length - 1;
    const close = closeBrace(t.structure, open);
    const keys = new Set();
    const shapes = new Map();
    let depth = 0;
    for (let k = open; k < close; k++) {
      const c = t.structure[k];
      if ("([{".includes(c)) depth++;
      else if (")]}".includes(c)) depth--;
      if (depth !== 1 || (c !== "{" && c !== ",")) continue;
      d.table.key.lastIndex = k + 1;
      const key = d.table.key.exec(t.code);
      if (!key) continue;
      keys.add(key[2] ?? key[3]);
      const at = d.table.key.lastIndex;
      const shape = d.table.shapes.find(([, re]) => { re.lastIndex = at; return re.test(t.code); })?.[0];
      if (shape) shapes.set(shape, (shapes.get(shape) ?? 0) + 1);
    }
    if (keys.size >= arms && Math.max(0, ...shapes.values()) * 3 >= keys.size * 2) out.push({ line: lineAt(t.starts, open), values: keys });
  }
  return out;
}

/** Branch sites and tables in one file — a scope comparing one subject with `arms`+ tags. */
export function sitesIn(file, ignore, arms = 3) {
  const d = packOf(file).dispatch;
  const t = texts(file);
  const scopeOf = scopes(file);
  const byScope = new Map();
  for (const c of comparisons(file, t, d, ignore)) {
    const k = `${scopeOf(c.line)}|${c.name}`;
    const site = byScope.get(k) ?? byScope.set(k, { file: file.rel, name: c.name, form: "branch", values: new Set(), line: c.line }).get(k);
    site.values.add(c.value);
    site.line = Math.min(site.line, c.line);
  }
  const all = [...byScope.values()];
  return {
    sites: all.filter((s) => s.values.size >= arms),
    // Two tags and an `else`: `lang === "js" ? … : lang === "py" ? … : …`. Counted only inside a vocabulary others establish.
    weak: all.filter((s) => s.values.size >= 2 && s.values.size < arms),
    tables: tables(t, d, arms).map((x) => ({ ...x, file: file.rel, name: "table", form: "table" })),
    lookups: lookups(t, d),
  };
}

// One vocabulary: three tags in common, or two with Jaccard ≥ 0.5 — one
// common word ("refused", "table") does not join two unions.
export function sameVocabulary(a, b) {
  let shared = 0;
  for (const v of a) if (b.has(v)) shared++;
  return shared >= 3 || (shared >= 2 && shared / (a.size + b.size - shared) >= 0.5);
}

const jaccard = (a, b) => {
  let shared = 0;
  for (const v of a) if (b.has(v)) shared++;
  return shared / (a.size + b.size - shared);
};

// A table joins by Jaccard alone: a twenty-key entity table shares three keys
// with many small vocabularies, and must not bridge them into one.
const joins = (a, b) => (a.form === "table" || b.form === "table" ? jaccard(a.values, b.values) >= 0.5 : sameVocabulary(a.values, b.values));

/** Sites (branch sites and tables) joined into vocabularies: [[site, …], …]. */
function clusters(sites) {
  const parent = sites.map((_, i) => i);
  const find = (i) => (parent[i] === i ? i : (parent[i] = find(parent[i])));
  for (let i = 0; i < sites.length; i++) {
    for (let j = i + 1; j < sites.length; j++) if (joins(sites[i], sites[j])) parent[find(j)] = find(i);
  }
  const groups = new Map();
  sites.forEach((s, i) => (groups.get(find(i)) ?? groups.set(find(i), []).get(find(i))).push(s));
  return [...groups.values()];
}

/** The tags of a vocabulary, most used first. */
function tagsOf(group) {
  const freq = new Map();
  for (const s of group) for (const v of s.values) freq.set(v, (freq.get(v) ?? 0) + 1);
  return [...freq].sort((a, b) => b[1] - a[1] || a[0].localeCompare(b[0])).map(([v]) => v);
}

function grade(sites, files, grades) {
  for (const g of ["high", "medium", "low"]) if (sites >= grades[g].sites && files >= grades[g].files) return g;
  return null;
}

/** The findings for one vocabulary: one per file holding its sites. */
function report(group, registry, lookupCount, grades) {
  const files = new Map();
  for (const s of group) (files.get(s.file) ?? files.set(s.file, []).get(s.file)).push(s);
  const severity = grade(group.length, files.size, grades);
  if (!severity) return [];
  const tags = tagsOf(group);
  const key = tags.slice(0, 3).sort().join("|");
  const subjects = [...new Set(group.filter((s) => s.form === "branch").map((s) => s.name))].sort();
  const tableCount = group.filter((s) => s.form === "table").length;
  const cure = registry ? `the table at ${registry.file}:${registry.line} already holds it — route these through it`
    : lookupCount ? `${lookupCount} lookup(s) by ${subjects.join("/")} already dispatch through a table — route these through it`
      : "an interface (a table of handlers, a method per member) makes a new member one edit";
  return [...files].map(([file, here]) => ({
    rule: "branch", severity, file, line: Math.min(...here.map((s) => s.line)), key, measure: here.length,
    message: `{${tags.slice(0, 5).join(", ")}${tags.length > 5 ? ", …" : ""}} is dispatched on in ${group.length} places across ${files.size} files ` +
      `(${here.length} here; by ${subjects.join(", ") || "tables"}${tableCount ? `; ${tableCount} of them per-member tables` : ""}) — ${cure}`,
  }));
}

/** Every file's branch sites, weak sites, tables and lookups, gathered once. */
function gather(files, ignore, arms) {
  const all = { sites: [], weak: [], tables: [], lookups: new Map() };
  for (const file of files) {
    if (file.isTest || !packOf(file).dispatch) continue;
    const r = sitesIn(file, ignore, arms);
    all.sites.push(...r.sites);
    all.weak.push(...r.weak);
    all.tables.push(...r.tables);
    for (const [n, k] of r.lookups) all.lookups.set(n, (all.lookups.get(n) ?? 0) + k);
  }
  return all;
}

/** One vocabulary's findings, or none when nobody branches on it or it is allowed. */
function judgeGroup(group, all, allowed, grades) {
  const branches = group.filter((s) => s.form === "branch");
  const tags = new Set(group.flatMap((s) => [...s.values]));
  // A vocabulary nobody branches on is data (a family of records), not dispatch.
  const joined = all.weak.filter((w) => [...w.values].every((v) => tags.has(v)));
  if (!branches.length && !joined.length) return [];
  if (allowed.some((a) => [...a].every((v) => tags.has(v)))) return [];
  // Tables keyed by this vocabulary, one per file (rows of one matrix are one table): one is its registry; several are its knowledge scattered.
  const keyed = [...new Map(group.filter((s) => s.form === "table").map((x) => [x.file, x])).values()];
  const scattered = new Set(keyed.map((x) => x.file)).size > 1;
  const counted = [...branches, ...joined, ...(scattered ? keyed : [])];
  const lookupCount = [...new Set(counted.map((s) => s.name))].reduce((n, name) => n + (all.lookups.get(name) ?? 0), 0);
  return report(counted, scattered ? null : keyed[0], lookupCount, grades);
}

export default {
  id: "tag-dispatch",
  title: "Build on an interface, not on a tag",
  practice: "open-practices: reduce-coupling-between-abstractions; Fowler, Replace Conditional with Polymorphism",
  description: "One vocabulary of tags switched on across files (`kind === \"a\"`, `switch (lang)`, per-member tables), graded by how far it has spread.",
  settings: {
    ignore: { type: "array", items: { type: "string" }, description: "Subject names that are not tags here, beside the defaults (key, code, platform)." },
    arms: { type: "number", description: "Distinct tags one place must compare a subject with to be a branch site. Default 3." },
    allow: {
      type: "array",
      description: "Vocabularies a convention here dispatches on by design (one exhaustive switch per owning component over its own event union): a vocabulary holding all of `tags` is not reported.",
      items: {
        type: "object",
        properties: { tags: { type: "array", items: { type: "string" } }, because: { type: "string" } },
        required: ["tags", "because"],
        additionalProperties: false,
      },
    },
    grades: {
      type: "object",
      description: "Sites and files a vocabulary needs for each severity. Defaults: low 3 in 2 files, medium 6 in 3, high 12 in 6.",
      properties: Object.fromEntries(Object.keys(DEFAULT_GRADES).map((g) => [g, {
        type: "object", properties: { sites: { type: "number" }, files: { type: "number" } }, additionalProperties: false,
      }])),
      additionalProperties: false,
    },
  },
  run({ files }, settings) {
    const ignore = new Set([...DEFAULT_IGNORE, ...(settings.ignore ?? [])]);
    const grades = Object.fromEntries(Object.entries(DEFAULT_GRADES).map(([g, v]) => [g, { ...v, ...settings.grades?.[g] }]));
    const allowed = (settings.allow ?? []).map((a) => new Set(a.tags));
    const all = gather(files, ignore, settings.arms ?? 3);
    return clusters([...all.sites, ...all.tables]).flatMap((group) => judgeGroup(group, all, allowed, grades));
  },
};
