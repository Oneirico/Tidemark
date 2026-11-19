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
//
// FLOORS are the other direction (#18): a count that may not FALL — a test
// file's number of tests. A check reports them as measurements, not findings;
// the baseline keeps the highest seen, and a run whose count is below it gets
// a finding. Rewriting raises a floor automatically; lowering one takes
// `--accept-new`, the same reviewed step as raising the mark.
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
    if (fell(was, now.get(k))) shrunk.push(k);
  }
  return { fresh, shrunk };
}

/** An entry that is gone, holds fewer findings, or measures less than it did. */
function fell(was, t) {
  if (!t || t.n < was.n) return true;
  return typeof was.m === "number" && typeof t.m === "number" && t.m < was.m;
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
    // Some findings may not be accepted wholesale (a hidden bidi character, #19):
    // only a reasoned waiver on the line clears them.
    const acceptable = !was && acceptNew ? t.findings.filter((f) => !f.noAccept).length : t.n;
    if (!baseline || acceptNew) {
      if (acceptable) entries[k] = clean({ n: acceptable, m: t.m });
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

const checkOf = (k) => k.split("|")[0];

export function readFloors(path) {
  if (!existsSync(path)) return null;
  return new Map(Object.entries(JSON.parse(readFileSync(path, "utf8")).floors ?? {}));
}

/** Findings for every floor the run fell below — a missing measurement counts as 0. */
export function compareFloors(now, was, ran = null) {
  const fell = [];
  for (const [k, floor] of was ?? []) {
    if (ran && !ran.includes(checkOf(k))) continue;
    const value = now.get(k) ?? 0;
    if (value >= floor) continue;
    const [check, file, ...rest] = k.split("|");
    fell.push({
      check, rule: "fell", file, line: 0, key: rest.join("|"), severity: "medium", scope: "runtime", baseline: "new",
      message: `${rest.join("|")} fell from ${floor} to ${value} — what was removed, and why? (\`tidemark baseline --accept-new\` records it, in a reviewed diff)`,
    });
  }
  return fell;
}

/** Floors to write: each rises to what it is now; one falls only with `acceptNew`. */
export function nextFloors(now, was, { acceptNew = false, ran = null } = {}) {
  const out = {};
  for (const [k, floor] of was ?? []) {
    if (ran && !ran.includes(checkOf(k))) out[k] = floor;
  }
  for (const [k, value] of now) {
    const floor = was?.get(k);
    out[k] = acceptNew || floor === undefined ? value : Math.max(floor, value);
  }
  for (const [k, floor] of was ?? []) {
    if (!(k in out) && !acceptNew) out[k] = floor; // a vanished file keeps its floor until accepted
  }
  return Object.fromEntries(Object.entries(out).sort(([a], [b]) => a.localeCompare(b)));
}
