import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { mkdtempSync, readFileSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import { test } from "node:test";

import { TARGETS, awaitCi, cargoVersion, changelogSection, draftOf, draftSha, releaseActionYml, releaseCommit, runsHere, sha256sums } from "../scripts/release-cut.mjs";

const A = "a".repeat(64);
const B = "b".repeat(64);
const C = "9".repeat(64);

test("cargoVersion reads [package], not a dependency's version", () => {
  const toml = '[package]\nname = "tidemark"\nversion = "0.5.0"\n\n[dependencies]\nx = { version = "9.9.9" }\n';
  assert.equal(cargoVersion(toml), "0.5.0");
  assert.equal(cargoVersion('[dependencies]\nversion = "1.0.0"\n'), null);
});

test("changelogSection is the version's section alone, and null for a version it lacks", () => {
  const log = "# Changelog\n\n## [0.5.0] — 2026-11-26\n\n### Added\n- a\n\n## [0.4.0] — 2026-10-01\n\n- old\n";
  assert.equal(changelogSection(log, "0.5.0"), "### Added\n- a\n");
  assert.equal(changelogSection(log, "0.4.0"), "- old\n");
  assert.equal(changelogSection(log, "0.5.1"), null);
  // A heading that only starts the same is not the version's.
  assert.equal(changelogSection("## [0.5.10]\n- x\n", "0.5.1"), null);
});

const YML = '      env:\n        TIDEMARK_VERSION: ""\n        TIDEMARK_SHA256: ""\n        SOURCE: x\n';

test("releaseActionYml fills the version and one SHA-256 line per binary, at the env's indent", () => {
  const out = releaseActionYml(YML, "0.5.0", `${A}  tidemark-aarch64-apple-darwin\n${B}  tidemark-aarch64-unknown-linux-gnu\n`);
  assert.equal(
    out,
    '      env:\n        TIDEMARK_VERSION: "0.5.0"\n        TIDEMARK_SHA256: |\n' +
      `          ${A}  tidemark-aarch64-apple-darwin\n          ${B}  tidemark-aarch64-unknown-linux-gnu\n        SOURCE: x\n`,
  );
});

test("releaseActionYml refuses an action.yml that already names a release", () => {
  const released = YML.replace('VERSION: ""', 'VERSION: "0.4.0"');
  assert.throws(() => releaseActionYml(released, "0.5.0", `${A}  tidemark-x\n`), /no empty TIDEMARK_VERSION/);
});

test("releaseActionYml refuses sums that are not SHA256SUMS lines", () => {
  assert.throws(() => releaseActionYml(YML, "0.5.0", `${A} tidemark-x\n`), /not SHA256SUMS/);
  assert.throws(() => releaseActionYml(YML, "0.5.0", `${A}  evil\n`), /not SHA256SUMS/);
});

test("the filled action.yml is what install-tidemark.sh reads: the asset's SHA-256, and no other", () => {
  const sums = `${A}  tidemark-aarch64-apple-darwin\n${B}  tidemark-aarch64-unknown-linux-gnu\n${C}  tidemark-x86_64-unknown-linux-gnu\n`;
  const out = releaseActionYml(YML, "0.5.0", sums);
  // The block scalar's value, as the runner hands it to the step's env.
  const value = out.split("\n").filter((l) => l.startsWith("          ")).map((l) => l.trim()).join("\n") + "\n";
  const pick = (asset) =>
    execFileSync("awk", ["-v", `a=${asset}`, "$2 == a { print $1 }"], { input: value, encoding: "utf8" }).trim();
  assert.equal(pick("tidemark-aarch64-unknown-linux-gnu"), B);
  // ubuntu-latest's binary (#125) is listed beside the aarch64 ones, one line each.
  assert.equal(pick("tidemark-x86_64-unknown-linux-gnu"), C);
  assert.equal(pick("tidemark-x86_64-apple-darwin"), "");
});

test("sha256sums lists the tidemark-* files, sorted, as sha256sum writes them", () => {
  const dir = mkdtempSync(path.join(tmpdir(), "sums-"));
  writeFileSync(path.join(dir, "tidemark-b"), "b");
  writeFileSync(path.join(dir, "tidemark-a"), "a");
  writeFileSync(path.join(dir, "notes.md"), "not an asset");
  const sums = sha256sums(dir);
  assert.equal(
    sums,
    "ca978112ca1bbdcafac231b39a23dc4da786eff8147c4e72b9807785afee48bb  tidemark-a\n" +
      "3e23e8160039594a33894f6564e1b1348bbd7a0088d42c4acb73eeaed59c009d  tidemark-b\n",
  );
});

test("releaseCommit adds one commit on the base changing only action.yml, and moves no branch", () => {
  const repo = mkdtempSync(path.join(tmpdir(), "cut-"));
  const g = (...args) => execFileSync("git", ["-C", repo, ...args], { encoding: "utf8" }).trim();
  g("init", "-q", "-b", "main");
  g("config", "user.email", "t@example.invalid");
  g("config", "user.name", "t");
  writeFileSync(path.join(repo, "action.yml"), YML);
  writeFileSync(path.join(repo, "README.md"), "x\n");
  g("add", ".");
  g("commit", "-q", "-m", "base");
  const base = g("rev-parse", "HEAD");
  const work = mkdtempSync(path.join(tmpdir(), "cut-work-"));
  const cwd = process.cwd();
  process.chdir(repo);
  try {
    const commit = releaseCommit(base, "0.5.0", `${A}  tidemark-aarch64-unknown-linux-gnu\n`, work);
    assert.equal(g("rev-parse", `${commit}^`), base);
    assert.equal(g("diff", "--name-only", base, commit), "action.yml");
    assert.match(g("show", `${commit}:action.yml`), /TIDEMARK_VERSION: "0.5.0"/);
    assert.equal(g("rev-parse", "HEAD"), base);
    assert.equal(g("status", "--porcelain"), "");
  } finally {
    process.chdir(cwd);
  }
});

const SHA = "c".repeat(40);
// As release-draft.sh writes it: one line per binary release-build attached.
const body = (run, sha = SHA) =>
  `release-build run ${run} from ${sha}\r\n\r\n${A}  tidemark-aarch64-unknown-linux-gnu\r\n${C}  tidemark-x86_64-unknown-linux-gnu`;

test("draftOf is the draft that run wrote for the commit, and refuses a released tag", () => {
  const releases = [
    { id: 1, tag_name: "v0.5.0", draft: true, body: body(41) },
    { id: 2, tag_name: "v0.5.0", draft: true, body: body(42) },
    { id: 3, tag_name: "v0.4.0", draft: false, body: "old" },
  ];
  assert.equal(draftOf(releases, "v0.5.0", "42", SHA).id, 2);
  // A run of another commit, or a run that wrote no draft, is not this release's.
  assert.throws(() => draftOf(releases, "v0.5.0", "42", "d".repeat(40)), /no draft release/);
  assert.throws(() => draftOf(releases, "v0.5.0", "4", SHA), /no draft release/);
  assert.throws(() => draftOf(releases, "v0.4.0", "42", SHA), /already released/);
});

test("draftSha is the SHA-256 the body names for that asset alone", () => {
  assert.equal(draftSha(body(42), "tidemark-aarch64-unknown-linux-gnu"), A);
  assert.equal(draftSha(body(42), "tidemark-x86_64-unknown-linux-gnu"), C);
  assert.equal(draftSha(body(42), "tidemark-aarch64-apple-darwin"), null);
  assert.equal(draftSha(null, "tidemark-x"), null);
});

test("the cut takes from the draft exactly the binaries release-build.yml builds (#125, #3)", () => {
  const yml = readFileSync(new URL("../.github/workflows/release-build.yml", import.meta.url), "utf8");
  const built = [...yml.matchAll(/^\s+- \{ target: (\S+),/gm)].map((m) => m[1]);
  assert.deepEqual(built, TARGETS);
  const attached = /for t in ([^;]+); do\n\s+set -- "\$@" "out\/tidemark-\$t"/.exec(yml)?.[1].trim().split(/\s+/);
  assert.deepEqual(attached, TARGETS, "the draft step attaches the same, in the same order");
  assert.ok(TARGETS.includes("aarch64-apple-darwin"), "the Mac binary is built in CI, not on a person's machine");
});

test("release-build refuses a binary that names a home folder (#7)", () => {
  const yml = readFileSync(new URL("../.github/workflows/release-build.yml", import.meta.url), "utf8");
  assert.match(yml, /--remap-path-prefix=\$cargo_home=\/cargo --remap-path-prefix=\$GITHUB_WORKSPACE=\/tidemark/);
  assert.match(yml, /-ffile-prefix-map=\$cargo_home=/);
  const re = new RegExp(/grep -E '([^']+)'/.exec(yml)[1]);
  assert.ok(re.test("/Users/pk/.cargo/registry/src/x.rs"), "a person's Mac");
  assert.ok(re.test("/home/runner/work/x.rs"), "a runner");
  assert.ok(!re.test("/cargo/registry/src/x.rs") && !re.test("/rustc/abc/library/core/src/x.rs"), "remapped paths pass");
});

test("runsHere is the one target this machine runs, so the cut never runs a cross-built binary", () => {
  assert.equal(runsHere("aarch64-unknown-linux-gnu", "linux", "arm64"), true);
  assert.equal(runsHere("x86_64-unknown-linux-gnu", "linux", "x64"), true);
  assert.equal(runsHere("aarch64-apple-darwin", "darwin", "arm64"), true);
  // An arm64 machine, Linux or Mac, cannot run the x86_64 binary; nor an x64 one the aarch64.
  assert.equal(runsHere("x86_64-unknown-linux-gnu", "linux", "arm64"), false);
  assert.equal(runsHere("x86_64-unknown-linux-gnu", "darwin", "arm64"), false);
  assert.equal(runsHere("aarch64-unknown-linux-gnu", "linux", "x64"), false);
  assert.equal(runsHere("aarch64-unknown-linux-gnu", "darwin", "arm64"), false);
  assert.equal(runsHere("aarch64-unknown-linux-gnu", "win32", "arm64"), false);
});

/** awaitCi over a scripted `gh run list`: each list() call gives the next state; watch() is recorded. */
function ci(...states) {
  const watched = [];
  let i = 0;
  const list = () => states[Math.min(i++, states.length - 1)];
  return { watched, run: () => awaitCi(SHA, { list, watch: (id) => watched.push(id) }) };
}
const going = { databaseId: 7, status: "in_progress", conclusion: "" };
const done = (conclusion) => ({ databaseId: 7, status: "completed", conclusion });

test("awaitCi waits for a running ci.yml run and passes when it passes", () => {
  const c = ci([going], [done("success")]);
  c.run();
  assert.deepEqual(c.watched, [7]);
});

test("awaitCi waits for a running run and refuses when it fails", () => {
  const c = ci([{ ...going, status: "queued" }], [done("failure")]);
  assert.throws(c.run, /not passed on cccccc.*run 7 is failure/);
  assert.deepEqual(c.watched, [7]);
});

test("awaitCi refuses at once, waiting for nothing, when the run failed or there is none", () => {
  const failed = ci([done("failure")]);
  assert.throws(failed.run, /run 7 is failure/);
  const none = ci([]);
  assert.throws(none.run, /no run on cccccc/);
  assert.deepEqual([...failed.watched, ...none.watched], []);
});

test("awaitCi passes on a passed run without waiting, and refuses a run watching did not finish", () => {
  const passed = ci([done("success")]);
  passed.run();
  assert.deepEqual(passed.watched, []);
  const stuck = ci([going]);
  assert.throws(stuck.run, /still in_progress after watching/);
  assert.deepEqual(stuck.watched, [7]);
});
