// .github/scripts/review-tier.mjs: CONTRIBUTING.md's table of tiers read as
// written, and a pull request's paths held to it.
import assert from "node:assert/strict";
import { execFileSync, spawnSync } from "node:child_process";
import { mkdtempSync, readFileSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import { test } from "node:test";

import { classify, globToRegExp, summary, tierOf, tiers } from "../.github/scripts/review-tier.mjs";

const SCRIPT = path.resolve(".github/scripts/review-tier.mjs");
const ROWS = tiers(readFileSync("CONTRIBUTING.md", "utf8"));

test("CONTRIBUTING.md's table is read, both tiers of it", () => {
  assert.ok(ROWS, "no table of tiers and paths in CONTRIBUTING.md");
  const globs = (tier) => ROWS.filter((r) => r.tier === tier).flatMap((r) => r.globs);
  assert.ok(globs("high").includes("action.yml"));
  assert.ok(globs("medium").includes("rust/**"));
});

test("every path in the table is a file this repository has", () => {
  const tracked = execFileSync("git", ["ls-files", "-z"], { encoding: "utf8" }).split("\0").filter(Boolean);
  const dead = ROWS.flatMap((r) => r.globs).filter((g) => !tracked.some((f) => globToRegExp(g).test(f)));
  assert.deepEqual(dead, []);
});

test("the ratchet, the release and the credentials are high", () => {
  for (const file of [
    "action.yml",
    ".github/workflows/ci.yml",
    "scripts/release-cut.mjs",
    "scripts/install.ps1",
    "rust/Cargo.lock",
    "rust/vendor/tree-sitter-go/src/parser.c",
    "rust/src/git/exec.rs",
    "rust/src/mutate/process/tests.rs",
    "src/sweep/github.mjs",
    "rust/src/checks/finding.rs",
    "rust/src/engine/baseline/merge.rs",
    ".tidemark/baseline.json",
    ".claude/hooks/no-releases.mjs",
    "CONTRIBUTING.md",
  ]) {
    assert.equal(tierOf(file, ROWS), "high", file);
  }
});

test("the nearest file beside a high one is not high", () => {
  assert.equal(tierOf("rust/src/engine/baseline_notes.rs", ROWS), "medium");
  assert.equal(tierOf("rust/src/checks/size.rs", ROWS), "medium");
  assert.equal(tierOf("schema/config.schema.json", ROWS), "medium");
  assert.equal(tierOf("rust/src/gitlike/exec.rs", ROWS), "medium");
  assert.equal(tierOf("scripts/bench.mjs", ROWS), "low");
  assert.equal(tierOf("docs/action.yml.md", ROWS), "low");
  assert.equal(tierOf("docs/checks.md", ROWS), "low");
  assert.equal(tierOf("README.md", ROWS), "low");
});

test("a star stops at a slash and two do not", () => {
  assert.ok(globToRegExp("scripts/install.*").test("scripts/install.sh"));
  assert.ok(!globToRegExp("scripts/install.*").test("scripts/install.d/x.sh"));
  assert.ok(globToRegExp("rust/**").test("rust/src/lang/go/tests.rs"));
  assert.ok(!globToRegExp("action.yml").test("actionXyml"));
  assert.ok(!globToRegExp("action.yml").test("docs/action.yml"));
});

test("a pull request is as high as its highest file, and an empty one is low", () => {
  const mixed = classify(["README.md", "docs/cli.md", "rust/src/checks/size.rs", "action.yml"], ROWS);
  assert.equal(mixed.tier, "high");
  assert.deepEqual(mixed.by.high, ["action.yml"]);
  assert.equal(classify(["README.md", "rust/src/checks/size.rs"], ROWS).tier, "medium");
  assert.equal(classify(["README.md"], ROWS).tier, "low");
  assert.equal(classify([], ROWS).tier, "low");
});

test("a document without the table has no tiers, and prose that names a tier is not a row", () => {
  assert.equal(tiers("# Contributing\n\n| Tier | A mistake here |\n|---|---|\n| High | `action.yml` |\n"), null);
  const rows = tiers("| Tier | Paths | Why |\n|---|---|---|\n| High | `a/**` | x |\n\n| High | `b/**` | not this table |\n");
  assert.deepEqual(rows, [{ tier: "high", globs: ["a/**"] }]);
});

test("a path cannot write Markdown into the summary", () => {
  const text = summary(classify(["docs/`</code><img src=x>|.md"], ROWS));
  assert.ok(text.includes("- `docs/??/code??img src=x??.md`"), text);
  assert.ok(!text.includes("<img"));
});

function run(tables, files) {
  const dir = mkdtempSync(path.join(tmpdir(), "review-tier-"));
  const output = path.join(dir, "output");
  const args = [SCRIPT, ...tables.flatMap((t) => ["--table", t]), "--output", output, "--summary", path.join(dir, "summary")];
  const ran = spawnSync(process.execPath, args, { input: files.join("\0"), encoding: "utf8" });
  return { ...ran, dir, output };
}

test("the base's table is the one used, so a pull request cannot lower its own tier", () => {
  const dir = mkdtempSync(path.join(tmpdir(), "review-tier-tables-"));
  const base = path.join(dir, "base.md");
  const head = path.join(dir, "head.md");
  writeFileSync(base, "| Tier | Paths | Why |\n|---|---|---|\n| High | `action.yml` | x |\n");
  writeFileSync(head, "| Tier | Paths | Why |\n|---|---|---|\n| Medium | `action.yml` | x |\n");
  const ran = run([base, head], ["action.yml"]);
  assert.equal(ran.status, 0, ran.stderr);
  assert.equal(readFileSync(ran.output, "utf8"), "tier=high\n");
  // A base with no table (the pull request that adds it) falls back to the head's.
  assert.equal(run([path.join(dir, "absent.md"), head], ["action.yml"]).stdout, "medium\n");
});

test("no table anywhere is an error, not a low tier", () => {
  const ran = run([path.resolve("README.md")], ["action.yml"]);
  assert.equal(ran.status, 2);
  assert.match(ran.stderr, /no table of tiers/);
});
