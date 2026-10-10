// The tidemark itself: the debt a repository already had, recorded so that it
// passes while anything NEW fails. A finding's key is line-independent
// (check, rule, file and what was found — never the line number), so moving
// code does not make old debt look new.
//
// Per key the baseline stores how many there were (`n`) and, for a measured
// finding such as a file's length, the largest measure (`m`). A run fails a
// key whose count rose or whose measure grew. The baseline may only fall:
// rewriting it keeps, per key, the smaller of then and now — unless the
// caller explicitly accepts new debt, which a reviewer then sees in the diff.
import { readFileSync, writeFileSync, existsSync, mkdirSync } from "node:fs";
import { dirname } from "node:path";

export const BASELINE_VERSION = 1;

export function findingKey(f) {
  return [f.check, f.rule, f.file, f.key].join("|");
}

/** Group findings by key: { key: { n, m, findings } }. */
export function tally(findings) {
  const out = new Map();
  for (const f of findings) {
    const k = findingKey(f);
    const t = out.get(k) ?? { n: 0, m: undefined, findings: [] };
    t.n++;
    if (typeof f.measure === "number") t.m = Math.max(t.m ?? 0, f.measure);
    t.findings.push(f);
    out.set(k, t);
  }
  return out;
}

export function readBaseline(path) {
  if (!existsSync(path)) return null;
  const data = JSON.parse(readFileSync(path, "utf8"));
  if (data.version !== BASELINE_VERSION) {
    throw new Error(`${path}: baseline version ${data.version}, this Tidemark reads ${BASELINE_VERSION}`);
  }
  return new Map(Object.entries(data.entries ?? {}));
}

/**
 * Mark each finding `baseline: "new" | "unchanged"` and return what changed.
 * Within a key the first `n` findings are inherited; the rest are new. When a
 * measured key grew, every finding under it is new — the growth is the news.
 */
export function compare(findings, baseline, ran = null) {
  const now = tally(findings);
  const fresh = [];
  for (const [k, t] of now) {
    const was = baseline?.get(k);
    const grew = was && typeof t.m === "number" && typeof was.m === "number" && t.m > was.m;
    t.findings.forEach((f, i) => {
      const isNew = !was || grew || i >= was.n;
      f.baseline = isNew ? "new" : "unchanged";
      if (isNew) fresh.push(f);
    });
  }
  const shrunk = [];
  for (const [k, was] of baseline ?? []) {
    if (ran && !ran.includes(k.split("|")[0])) continue; // a check this run skipped
    const t = now.get(k);
    if (!t || t.n < was.n || (typeof was.m === "number" && typeof t.m === "number" && t.m < was.m)) shrunk.push(k);
  }
  return { fresh, shrunk };
}

/** The baseline to write: shrink-only unless `acceptNew`; an absent baseline records everything. */
export function nextBaseline(findings, baseline, { acceptNew = false, ran = null } = {}) {
  const now = tally(findings);
  const entries = {};
  // A run limited to some checks (`--only`) leaves the others' entries as they were.
  for (const [k, was] of baseline ?? []) {
    if (ran && !ran.includes(k.split("|")[0])) entries[k] = was;
  }
  for (const [k, t] of [...now].sort(([a], [b]) => a.localeCompare(b))) {
    const was = baseline?.get(k);
    if (!baseline || acceptNew) {
      entries[k] = clean({ n: t.n, m: t.m });
    } else if (was) {
      entries[k] = clean({ n: Math.min(was.n, t.n), m: minDefined(was.m, t.m) });
    }
  }
  const sorted = Object.fromEntries(Object.entries(entries).sort(([a], [b]) => a.localeCompare(b)));
  return { version: BASELINE_VERSION, entries: sorted };
}

const minDefined = (a, b) => (a === undefined ? b : b === undefined ? a : Math.min(a, b));
const clean = (o) => Object.fromEntries(Object.entries(o).filter(([, v]) => v !== undefined));

export function writeBaseline(path, data) {
  mkdirSync(dirname(path), { recursive: true });
  writeFileSync(path, JSON.stringify(data, null, 2) + "\n");
}
