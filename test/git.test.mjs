// Judging against a commit (#51), only the changed files (#52), and the files
// a feature keeps changing (#53) — over throwaway git repositories.
import { test } from "node:test";
import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { writeFileSync, readdirSync, statSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { repo } from "./helpers.mjs";

const BIN = fileURLToPath(new URL("../bin/tidemark.mjs", import.meta.url));
const tidemark = (root, ...args) => spawnSync(process.execPath, [BIN, ...args, "--root", root], { encoding: "utf8" });
const ENV = { ...process.env, GIT_AUTHOR_NAME: "t", GIT_AUTHOR_EMAIL: "t@example.test", GIT_COMMITTER_NAME: "t",
  GIT_COMMITTER_EMAIL: "t@example.test", GIT_CONFIG_GLOBAL: "/dev/null", GIT_CONFIG_NOSYSTEM: "1" };
const git = (root, ...args) => {
  const r = spawnSync("git", args, { cwd: root, encoding: "utf8", env: ENV });
  assert.equal(r.status, 0, r.stderr);
  return r.stdout.trim();
};
const lines = (n, name = "x") => Array.from({ length: n }, (_, i) => `export const ${name}${i} = ${i};`).join("\n") + "\n";

function gitRepo(files) {
  const root = repo({ ".tidemark/config.json": { checks: { size: { maxFileLines: 5, maxFunctionLines: 4 } } }, ...files });
  git(root, "init", "-q", "-b", "main");
  commit(root, "start");
  return root;
}
function commit(root, message, files = {}) {
  for (const [path, content] of Object.entries(files)) writeFileSync(join(root, path), content);
  git(root, "add", "-A");
  git(root, "commit", "-q", "--allow-empty", "-m", message);
  return git(root, "rev-parse", "HEAD");
}
const listing = (dir) => readdirSync(dir, { recursive: true }).sort().map((p) => `${p}:${statSync(join(dir, p)).size}`).join("\n");

test("--base: a file that grew over the limit across two stories fails against the feature's start, though the baseline accepted it (#51)", () => {
  const root = gitRepo({ "src/a.ts": lines(4) });
  const start = git(root, "rev-parse", "HEAD");
  commit(root, "story 1", { "src/a.ts": lines(5) });
  commit(root, "story 2", { "src/a.ts": lines(7) });
  assert.equal(tidemark(root, "baseline", "--accept-new").status, 0);
  commit(root, "story 2: accept");
  assert.equal(tidemark(root, "check").status, 0, "the committed baseline holds the grown file");
  const r = tidemark(root, "check", "--base", start);
  assert.equal(r.status, 1);
  assert.match(r.stdout, /size[\s\S]*src\/a\.ts:1 {2}7 code lines[\s\S]*judged against the mark at/);
  const json = JSON.parse(tidemark(root, "check", "--base", start, "--format", "json").stdout);
  assert.deepEqual(json.mark, { kind: "commit", commit: start, ref: start });
  assert.deepEqual(JSON.parse(tidemark(root, "report", "--format", "json").stdout).mark, { kind: "baseline", path: ".tidemark/baseline.json" });
});

test("--base: debt already there at the base is not new; an unknown ref, or baseline --base, exits 2 (#51)", () => {
  const root = gitRepo({ "src/a.ts": lines(9) });
  const start = git(root, "rev-parse", "HEAD");
  commit(root, "story", { "src/b.ts": lines(2) });
  assert.equal(tidemark(root, "check", "--base", start).status, 0);
  assert.equal(tidemark(root, "check").status, 1, "without a baseline file, everything is new");
  const bad = tidemark(root, "check", "--base", "no-such-ref");
  assert.equal(bad.status, 2);
  assert.match(bad.stderr, /"no-such-ref" is not a commit/);
  assert.equal(tidemark(root, "baseline", "--base", start).status, 2);
});

test("--base reads the old tree without touching the checkout or .git (#51)", () => {
  const root = gitRepo({ "src/a.ts": lines(3) });
  const start = git(root, "rev-parse", "HEAD");
  commit(root, "story", { "src/a.ts": lines(4) });
  writeFileSync(join(root, "src/wip.ts"), lines(2));
  const before = [listing(root), git(root, "status", "--porcelain"), git(root, "worktree", "list")];
  tidemark(root, "report", "--base", start);
  assert.deepEqual([listing(root), git(root, "status", "--porcelain"), git(root, "worktree", "list")], before);
});

test("--changed: only the touched files — new debt is named, old debt elsewhere is not; untracked files count (#52)", () => {
  const root = gitRepo({ "src/old.ts": lines(9, "o") });
  assert.equal(tidemark(root, "baseline").status, 0);
  commit(root, "adopt");
  const long = "export function grow(a) {\n" + "  a++;\n".repeat(6) + "  return a;\n}\n";
  writeFileSync(join(root, "src/new.ts"), long);
  const r = tidemark(root, "check", "--changed");
  assert.equal(r.status, 1);
  assert.match(r.stdout, /^tidemark: 2 to fix in 1 changed file, against the baseline:\n/);
  assert.match(r.stdout, /\n {2}src\/new\.ts:1 {2}grow\(\) is 9 code lines \(limit 4\) {2}\[size\/function\]\n/);
  assert.doesNotMatch(r.stdout, /old\.ts/);
  writeFileSync(join(root, "src/new.ts"), "export const grow = (a) => a + 6;\n");
  const ok = tidemark(root, "check", "--changed");
  assert.equal(ok.status, 0);
  assert.match(ok.stdout, /^tidemark: clean — 1 changed file, against the baseline; cycles, .*tag-dispatch run in the full check\n$/);
});

test("--changed: an edit to an already-over file that grows it fails; an edit that does not passes (#52)", () => {
  const root = gitRepo({ "src/old.ts": lines(9, "o") });
  tidemark(root, "baseline");
  commit(root, "adopt");
  writeFileSync(join(root, "src/old.ts"), lines(9, "p"));
  assert.equal(tidemark(root, "check", "--changed").status, 0);
  writeFileSync(join(root, "src/old.ts"), lines(10, "p"));
  assert.equal(tidemark(root, "check", "--changed").status, 1);
});

test("--changed outside a git repository exits 2 with a plain message (#52)", () => {
  const root = repo({ "src/a.ts": lines(2) });
  const r = tidemark(root, "check", "--changed");
  assert.equal(r.status, 2);
  assert.match(r.stderr, /is not inside a git repository/);
});

test("hotspots: with --base, the files changed in most commits come first, with their size findings; the gate is unchanged (#53)", () => {
  const root = gitRepo({ "src/hot.ts": lines(2, "h"), "src/warm.ts": lines(1, "w"), "test/hot.test.ts": "" });
  const start = git(root, "rev-parse", "HEAD");
  commit(root, "s1", { "src/hot.ts": lines(4, "h"), "src/warm.ts": lines(2, "w") });
  commit(root, "s2", { "src/hot.ts": lines(6, "h") });
  commit(root, "s3", { "src/hot.ts": lines(8, "h"), "test/hot.test.ts": "// t\n" });
  commit(root, "s4", { "README.md": "x\n" });
  const json = JSON.parse(tidemark(root, "report", "--base", start, "--format", "json").stdout);
  assert.deepEqual(json.hotspots.map((h) => [h.file, h.commits, h.lines, h.test]),
    [["src/hot.ts", 3, 8, false], ["src/warm.ts", 1, 2, false], ["test/hot.test.ts", 1, 0, true]]);
  assert.deepEqual(json.hotspots[0].findings.map((f) => `${f.check}/${f.rule}:${f.measure}`), ["size/file:8"]);
  assert.match(tidemark(root, "report", "--base", start).stdout, /hotspots since \w{10} \([0-9a-f]+\)[\s\S]*3 commits\s+8 lines {2}src\/hot\.ts {2}— size\/file file 8/);
  assert.equal(JSON.parse(tidemark(root, "report", "--format", "json").stdout).hotspots, undefined);
  assert.equal(tidemark(root, "check", "--base", start).status, 1);
});

test("--base and --changed judge only what git tracks or would: an ignored build output is not new (#51, #52)", () => {
  const root = gitRepo({ ".gitignore": "gen/\n", "src/a.ts": lines(2) });
  const start = git(root, "rev-parse", "HEAD");
  writeFileSync(join(root, "src/b.ts"), lines(2));
  spawnSync("mkdir", ["-p", join(root, "gen")]);
  writeFileSync(join(root, "gen/client.ts"), lines(40, "g")); // what a build writes, never committed
  assert.equal(tidemark(root, "check", "--base", start).status, 0);
  assert.equal(tidemark(root, "check", "--changed").status, 0);
  assert.equal(tidemark(root, "check").status, 1, "the full run, without git, still reads it");
});
