// Candidates (#128, ADR-0008): the pure rules, then the cut itself against a
// repository of its own and a stand-in for `gh`.
import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { execFileSync, spawnSync } from "node:child_process";
import { copyFileSync, mkdirSync, mkdtempSync, readFileSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import { test } from "node:test";

import { awaitBuild, candidateRefusal, committedSums, parseName, tagsOf } from "../scripts/release-candidate.mjs";
import { TARGETS, assetOf } from "../scripts/release-cut.mjs";

test("parseName tells a candidate from a release, and takes nothing else", () => {
  assert.deepEqual(parseName("1.2.0"), { version: "1.2.0", rc: null, name: "1.2.0" });
  assert.deepEqual(parseName("v1.2.0-rc.10"), { version: "1.2.0", rc: 10, name: "1.2.0-rc.10" });
  for (const no of ["1.2", "1.2.0-rc", "1.2.0-rc.0", "1.2.0-rc.01", "1.2.0-beta.1", "1.2.0 ", undefined]) assert.equal(parseName(no), null, no);
});

test("tagsOf reads the commit a tag names, orders candidates by number and leaves other versions out", () => {
  const ls = ["t1\trefs/tags/v1.2.0-rc.10", "c10\trefs/tags/v1.2.0-rc.10^{}", "t2\trefs/tags/v1.2.0-rc.2", "c2\trefs/tags/v1.2.0-rc.2^{}", "x\trefs/tags/v1.2.01"].join("\n");
  assert.deepEqual(tagsOf(ls, "1.2.0"), { released: null, candidates: [{ rc: 2, commit: "c2" }, { rc: 10, commit: "c10" }] });
  assert.equal(tagsOf(`${ls}\nt\trefs/tags/v1.2.0\nc\trefs/tags/v1.2.0^{}`, "1.2.0").released, "c");
  assert.deepEqual(tagsOf("", "1.2.0"), { released: null, candidates: [] });
});

test("a candidate takes the next number, and none follows the release", () => {
  const tags = { released: null, candidates: [{ rc: 1, commit: "c" }] };
  assert.equal(candidateRefusal({ version: "1.2.0", rc: 2 }, tags), null);
  assert.match(candidateRefusal({ version: "1.2.0", rc: 1 }, tags), /next candidate of 1\.2\.0 is 1\.2\.0-rc\.2/);
  assert.match(candidateRefusal({ version: "1.2.0", rc: 3 }, tags), /not rc\.3/);
  assert.match(candidateRefusal({ version: "1.2.0", rc: 2 }, { ...tags, released: "c" }), /is released/);
});

/** awaitBuild over a scripted `gh run view`; what it asked for again is recorded. */
function build(...states) {
  const asked = [];
  let i = 0;
  const view = () => states[Math.min(i++, states.length - 1)];
  return { asked, run: () => awaitBuild("7", { view, watch() {}, rerun: (names) => asked.push(names), pause: async () => {}, tries: 2 }) };
}
const job = (name, conclusion, steps = 0) => ({ name, conclusion, steps: Array(steps).fill({}) });
const ended = (attempt, conclusion, ...jobs) => ({ status: "completed", conclusion, attempt, jobs });
const noMac = (attempt) => ended(attempt, "failure", job("linux", "success", 9), job("mac", "cancelled"), job("draft", "skipped"));

test("awaitBuild asks again for a job that got no runner, past GitHub's stale answer, and passes when it passes", async () => {
  const b = build({ status: "queued", attempt: 1, jobs: [] }, noMac(1), noMac(1), { status: "queued", attempt: 2, jobs: [] }, ended(2, "success"));
  await b.run();
  assert.deepEqual(b.asked, [["mac"]]);
});

test("awaitBuild refuses a job that failed, or was stopped while it ran, and does not ask again", async () => {
  // fail-fast cancels the jobs beside the one that failed: those are not a missing runner.
  const broke = build(ended(1, "failure", job("linux", "failure", 5), job("mac", "cancelled")));
  await assert.rejects(broke.run, /did not pass: linux/);
  const stopped = build(ended(1, "cancelled", job("mac", "cancelled", 4)));
  await assert.rejects(stopped.run, /did not pass: cancelled/);
  assert.deepEqual([broke.asked, stopped.asked], [[], []]);
});

test("awaitBuild gives up when no runner ever comes", async () => {
  const b = build(noMac(1), noMac(2), noMac(3));
  await assert.rejects(b.run, /no runner in 3 attempts/);
  assert.equal(b.asked.length, 2);
});

const sha = (text) => createHash("sha256").update(text).digest("hex");
const ACTION = 'runs:\n  env:\n    TIDEMARK_VERSION: ""\n    TIDEMARK_SHA256: ""\n';
const CHANGELOG = "# Changelog\n\n## [Unreleased]\n\n## [1.2.0] — 2026-12-20\n\n### Added\n- a thing\n";

/** A repository whose main is 1.2.0, its origin, and a release-build run 42 that built main's tip. */
function world({ says = "1.2.0", ci = "success" } = {}) {
  const dir = mkdtempSync(path.join(tmpdir(), "candidate-"));
  const repo = path.join(dir, "repo");
  const git = (...args) => execFileSync("git", ["-C", repo, ...args], { encoding: "utf8", stdio: ["ignore", "pipe", "pipe"] }).trim();
  execFileSync("git", ["init", "-q", "--bare", path.join(dir, "origin.git")]);
  execFileSync("git", ["init", "-q", "-b", "main", repo]);
  for (const [k, v] of [["user.email", "t@example.invalid"], ["user.name", "t"], ["commit.gpgsign", "false"], ["tag.gpgsign", "false"]]) git("config", k, v);
  git("remote", "add", "origin", path.join(dir, "origin.git"));
  const commit = (files, message) => {
    for (const [f, text] of Object.entries(files)) {
      mkdirSync(path.dirname(path.join(repo, f)), { recursive: true });
      writeFileSync(path.join(repo, f), text);
    }
    git("add", "-A");
    git("commit", "-q", "-m", message);
    git("push", "-q", "origin", "main");
    return git("rev-parse", "HEAD");
  };
  const built = commit({ "action.yml": ACTION, "CHANGELOG.md": CHANGELOG, "rust/Cargo.toml": '[package]\nversion = "1.2.0"\n' }, "1.2.0");

  const bin = path.join(dir, "bin");
  mkdirSync(bin);
  copyFileSync(path.resolve("test/fixtures/release/gh.mjs"), path.join(bin, "gh"));
  // Copied without its .mjs, so Node is told what it is.
  writeFileSync(path.join(bin, "package.json"), '{"type":"module"}');
  const bytes = Object.fromEntries(TARGETS.map((t) => [`7-${assetOf(t)}`, `#!/bin/sh\necho ${says} # ${t}\n`.replace(" #", "\n#")]));
  const names = TARGETS.map(assetOf);
  const draft = {
    id: 7, tag_name: "v1.2.0", draft: true, prerelease: false, assets: names.map((name) => ({ id: `7-${name}`, name })),
    body: `release-build run 42 from ${built}\n\n${names.map((n) => `${sha(bytes[`7-${n}`])}  ${n}`).join("\n")}`,
  };
  const statePath = path.join(dir, "state.json");
  const state = (change) => {
    const now = JSON.parse(readFileSync(statePath, "utf8"));
    if (change) writeFileSync(statePath, JSON.stringify((change(now), now)));
    return now;
  };
  writeFileSync(statePath, JSON.stringify({ log: [], ci, built, bytes, releases: [draft], run: { status: "completed", conclusion: "success", attempt: 1, jobs: [] } }));
  const env = { ...process.env, PATH: `${bin}:${process.env.PATH}`, GH_STATE: statePath };
  const cut = (args, input = "") => spawnSync("node", [path.resolve("scripts/release-cut.mjs"), ...args], { cwd: repo, env, input, encoding: "utf8" });
  return { git, commit, built, state, cut, tags: () => git("ls-remote", "--tags", "origin").match(/refs\/tags\/\S+(?<!\^\{\})$/gm) ?? [] };
}

test("a candidate is a pre-release of its build's commit, and the release ships its very bytes though main moved on", () => {
  const w = world();
  // main moves after the build: the candidate is still the commit that was built.
  w.commit({ "later.md": "x\n" }, "a later merge");
  const rc = w.cut(["1.2.0-rc.1", "--run", "42"]);
  assert.equal(rc.status, 0, rc.stderr);
  const pre = w.state().releases.find((r) => r.tag_name === "v1.2.0-rc.1");
  assert.deepEqual([pre.draft, pre.prerelease, pre.make_latest], [false, true, "false"]);
  assert.match(pre.body, /^Release candidate 1 of 1\.2\.0[\s\S]*a thing/);
  assert.equal(w.git("rev-parse", "v1.2.0-rc.1^{commit}^"), w.built);
  assert.match(w.git("show", "v1.2.0-rc.1:action.yml"), /TIDEMARK_VERSION: "1\.2\.0-rc\.1"/);

  const release = w.cut(["1.2.0"], "1.2.0\n");
  assert.equal(release.status, 0, release.stderr);
  assert.match(release.stdout, /1\.2\.0 ships v1\.2\.0-rc\.1/);
  assert.match(release.stdout, /1 later merge\(s\) on main are NOT in it/);
  const { releases, bytes, log } = w.state();
  const out = releases.find((r) => r.tag_name === "v1.2.0");
  assert.deepEqual([out.draft, out.prerelease, out.make_latest], [false, false, "true"]);
  assert.deepEqual(out.assets.map((a) => a.name).sort(), ["SHA256SUMS", ...TARGETS.map(assetOf)].sort());
  for (const a of out.assets) assert.equal(bytes[a.id], bytes[pre.assets.find((p) => p.name === a.name).id], a.name);
  assert.equal(w.git("rev-parse", "v1.2.0^{commit}^"), w.built);
  const sums = (tag) => committedSums(w.git("show", `${tag}:action.yml`));
  assert.equal(sums("v1.2.0").length, TARGETS.length);
  assert.deepEqual(sums("v1.2.0"), sums("v1.2.0-rc.1"));
  assert.ok(!log.some((l) => l.startsWith("workflow run")), "the release built something");
});

test("a release is refused without a candidate, and when it is not confirmed; a dry run tags nothing", () => {
  const w = world();
  const none = w.cut(["1.2.0"], "1.2.0\n");
  assert.equal(none.status, 1);
  assert.match(none.stderr, /1\.2\.0 has no candidate/);
  assert.match(w.cut(["1.2.0-rc.1", "--run", "42", "--dry-run"]).stdout, /dry run: nothing tagged/);
  assert.deepEqual(w.tags(), []);
  assert.equal(w.cut(["1.2.0-rc.1", "--run", "42"]).status, 0);
  const no = w.cut(["1.2.0"], "yes\n");
  assert.equal(no.status, 1);
  assert.match(no.stderr, /not confirmed/);
  assert.deepEqual(w.tags(), ["refs/tags/v1.2.0-rc.1"]);
});

test("a candidate's binary replaced after it was published is not released", () => {
  const w = world();
  assert.equal(w.cut(["1.2.0-rc.1", "--run", "42"]).status, 0);
  w.state((s) => (s.bytes[`7-${assetOf(TARGETS[1])}`] = "#!/bin/sh\necho 1.2.0 # replaced\n"));
  const r = w.cut(["1.2.0"], "1.2.0\n");
  assert.equal(r.status, 1);
  assert.match(r.stderr, /its SHA-256 should be [0-9a-f]{64}, the download is/);
  assert.deepEqual(w.tags(), ["refs/tags/v1.2.0-rc.1"]);
});

test("a candidate is refused when CI failed, when a change is left under Unreleased, or when the binary is another version's", () => {
  const red = world({ ci: "failure" }).cut(["1.2.0-rc.1", "--run", "42"]);
  assert.match(red.stderr, /ci\.yml has not passed/);
  const w = world();
  const tip = w.commit({ "CHANGELOG.md": CHANGELOG.replace("## [Unreleased]\n", "## [Unreleased]\n\n- late\n") }, "late");
  w.state((s) => (s.built = tip));
  assert.match(w.cut(["1.2.0-rc.1", "--run", "42"]).stderr, /entries under Unreleased/);
  assert.match(world({ says: "1.1.0" }).cut(["1.2.0-rc.1", "--run", "42"]).stderr, /says 1\.1\.0, not 1\.2\.0/);
  assert.deepEqual(w.tags(), []);
});

test("the cut takes one name, and --run only for a candidate", () => {
  const w = world();
  for (const args of [[], ["1.2"], ["1.2.0-rc.1", "1.2.0"], ["1.2.0", "--run", "42"]]) assert.match(w.cut(args).stderr, /usage:/, args.join(" "));
});
