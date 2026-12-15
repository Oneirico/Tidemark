// What a release candidate is (#128, ADR-0008), apart from the commands that
// cut one: scripts/release-cut.mjs runs those. Pure, so test/ can plant each refusal.

const NAME = /^v?(\d+\.\d+\.\d+)(?:-rc\.([1-9]\d*))?$/;

/** "1.2.3-rc.4" as its name, the version its binaries report and its number; `rc` null for a release; null for neither. */
export function parseName(text) {
  const m = NAME.exec(text ?? "");
  return m && { version: m[1], rc: m[2] ? Number(m[2]) : null, name: m[2] ? `${m[1]}-rc.${m[2]}` : m[1] };
}

/** The commit each of `version`'s tags names, from `git ls-remote --tags`: `released`, and `candidates` in number order. */
export function tagsOf(lsRemote, version) {
  const commits = new Map();
  // An annotated tag is listed twice: itself, then `^{}`, the commit it names.
  for (const line of lsRemote.split("\n")) {
    const [sha, ref = ""] = line.split("\t");
    const named = parseName(ref.replace(/^refs\/tags\//, "").replace(/\^\{\}$/, ""));
    if (named?.version === version && ref.startsWith("refs/tags/v")) commits.set(named.rc, sha);
  }
  const released = commits.get(null) ?? null;
  commits.delete(null);
  const candidates = [...commits].map(([rc, commit]) => ({ rc, commit })).sort((a, b) => a.rc - b.rc);
  return { released, candidates };
}

/** Why candidate `rc` of `version` cannot be cut beside `tags`, or null. Numbers are never skipped or reused. */
export function candidateRefusal({ version, rc }, tags) {
  if (tags.released) return `v${version} is released: a candidate of it would come too late`;
  const next = (tags.candidates.at(-1)?.rc ?? 0) + 1;
  return rc === next ? null : `the next candidate of ${version} is ${version}-rc.${next}, not rc.${rc}`;
}

/** The SHA256SUMS lines a tag's action.yml commits. */
export function committedSums(actionYml) {
  return actionYml.split("\n").map((l) => l.trim()).filter((l) => /^[0-9a-f]{64} {2}tidemark-[\w.-]+$/.test(l));
}

/**
 * Wait until release-build run `id` has passed. A job GitHub cancelled before its first step got no runner,
 * which says nothing about the code: the run's unfinished jobs are asked for again, up to `tries` times. A job
 * that failed, or one stopped while it ran, refuses at once.
 *
 * `view` gives {status, conclusion, attempt, jobs: [{name, conclusion, steps}]}; `watch` blocks while the run
 * goes; `rerun` asks for the jobs again; `pause` waits a moment.
 */
export async function awaitBuild(id, { view, watch, rerun, pause, tries = 24 }) {
  let [asked, idle, stale] = [0, 0, 0];
  for (let reruns = 0; ; ) {
    const run = view();
    if (run.attempt <= asked) {
      // The re-run was accepted, and GitHub still shows the attempt before it.
      if (++stale > 60) throw new Error(`release-build run ${id} did not start again`);
      await pause();
      continue;
    }
    if (run.status !== "completed") {
      // `gh run watch` gives up on a network error: ask again, and not for ever.
      if (++idle > 20) throw new Error(`release-build run ${id} is still ${run.status} after watching it`);
      watch();
      await pause();
      continue;
    }
    if (run.conclusion === "success") return;
    const failed = run.jobs.filter((j) => j.conclusion === "failure").map((j) => j.name);
    const noRunner = run.jobs.filter((j) => j.conclusion === "cancelled" && !j.steps?.length);
    if (failed.length || !noRunner.length) throw new Error(`release-build run ${id} did not pass: ${failed.join(", ") || run.conclusion}`);
    if (reruns++ === tries) throw new Error(`release-build run ${id} got no runner in ${tries + 1} attempts`);
    [asked, idle, stale] = [run.attempt, 0, 0];
    rerun(noRunner.map((j) => j.name));
  }
}
