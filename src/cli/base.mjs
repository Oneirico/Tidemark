// What a run is judged against, when it is not the committed baseline (#51),
// which files it judges (#52), and the files a feature keeps changing (#53).
// All through read-only git (src/git/): the old tree is written to a
// temporary folder, read like any checkout, and deleted.
import { mkdtempSync, rmSync, existsSync, readFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { resolveCommit, changedSince, extractTree, commitsPerFile, prefixOf, workFiles } from "../git/git.mjs";
import { runChecks } from "../engine/run.mjs";
import { CONFIG_DIR, BASELINE_FILE } from "../engine/config.mjs";
import { tally } from "../engine/baseline.mjs";

// Imported tools cannot be re-run on an old tree without running them; their
// mark is the baseline file as committed then.
const FROM_OLD_BASELINE = /^sarif:/;

function oldEntries(dir) {
  const path = join(dir, CONFIG_DIR, BASELINE_FILE);
  if (!existsSync(path)) return [];
  return Object.entries(JSON.parse(readFileSync(path, "utf8")).entries ?? {}).filter(([k]) => FROM_OLD_BASELINE.test(k));
}

/** The mark as it stood at `commit`: Tidemark's findings on that tree, judged by today's config. */
export function markAt(root, commit, { only, config, changed = null }) {
  const dir = mkdtempSync(join(tmpdir(), "tidemark-base-"));
  try {
    extractTree(root, commit, dir);
    // The same files as today's run: `changed` names paths, which are the same in both trees.
    const run = runChecks(dir, { only, config, changed });
    const mark = new Map([...tally(run.findings)].map(([k, t]) => [k, { n: t.n, m: t.m }]));
    for (const [k, v] of oldEntries(dir)) mark.set(k, v);
    return { mark, floors: run.floors };
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
}

/**
 * The commit a run is judged from — `--base`, or HEAD for `--changed` alone;
 * `within`, the files git tracks or would (an ignored build output is not in
 * any commit, so it would all look new); and for `--changed`, which of those
 * differ from the commit.
 */
export function scopeOf(root, { base, changed }) {
  if (!base && !changed) return { commit: null, changed: null, within: null };
  prefixOf(root); // a plain message outside a repository, before anything else
  const commit = resolveCommit(root, base ?? "HEAD");
  const work = workFiles(root);
  const within = (rel) => work.has(rel);
  const differs = changed ? changedSince(root, commit) : null;
  return { commit, within, changed: differs && ((rel) => within(rel) && differs(rel)) };
}

// Entries of other files are not this run's business: keys are check|rule|file|key, floors check|file|key.
export const inFiles = (map, changed, at) => changed && map ? new Map([...map].filter(([k]) => changed(k.split("|")[at]))) : map;

const HOTSPOT_CHECKS = new Set(["size", "complexity"]);
const TOP = 10;

/** The files changed in most commits since `commit`, with their size and complexity findings (report only). */
export function hotspots(root, commit, run) {
  const counts = commitsPerFile(root, commit);
  const byRel = new Map(run.files.map((f) => [f.rel, f]));
  return [...counts].filter(([rel]) => byRel.has(rel))
    .sort(([a, x], [b, y]) => y - x || a.localeCompare(b))
    .slice(0, TOP)
    .map(([rel, commits]) => {
      const file = byRel.get(rel);
      return {
        file: rel, commits, lines: file.code.filter((l) => l.trim() !== "").length, test: file.isTest,
        findings: run.findings.filter((f) => f.file === rel && HOTSPOT_CHECKS.has(f.check))
          .map(({ check, rule, key, measure, message }) => ({ check, rule, key, measure, message })),
      };
    });
}
