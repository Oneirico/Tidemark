import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { test } from "node:test";

import { releaseReason } from "../.claude/hooks/no-releases.mjs";

const blocked = [
  "git tag -a v0.5.0 -m x abc123",
  "cd rust && git tag v0.5.0",
  "git -C . tag v0.5.0",
  "git push origin v0.5.0",
  "git push origin refs/tags/v0.5.0",
  "git push origin v0.5.0-rc.1",
  "git push --tags",
  "git push --follow-tags origin main",
  "git update-ref refs/tags/v0.5.0 abc",
  "gh release create v0.5.0 --verify-tag",
  "gh -R Oneirico/Tidemark release upload v0.5.0 x",
  "gh release delete v0.5.0",
  "gh api -X POST repos/o/r/git/refs -f ref=refs/tags/v1.0.0",
  "gh api repos/o/r/releases -f tag_name=v1.0.0",
  "node scripts/release-cut.mjs 0.5.0",
  "node 'scripts/release-cut.mjs' 0.5.0",
  "./scripts/release-cut.mjs 0.5.0",
  'bash -c "node scripts/release-cut.mjs 0.5.0"',
];

const allowed = [
  "git tag --list 'v*'",
  "git tag",
  "git tag -l",
  "git push -u origin claude/72-release-build",
  "git push origin HEAD",
  "gh release view v0.5.0",
  "gh release list",
  "gh api repos/o/r/releases",
  "gh api repos/o/r/git/refs/tags/v0.5.0",
  "node scripts/release-cut.mjs 0.5.0 --dry-run",
  "node --test test/release-cut.test.mjs",
  "grep -n release-cut.mjs docs/releasing.md",
  'gh pr create --title x --body "then run gh release create v0.5.0 and git tag v0.5.0"',
  "gh pr create --body-file - <<'EOF'\ngit tag -a v0.5.0\ngh release create v0.5.0\nEOF",
  'git commit -m "docs: git push --tags is a person\'s"',
];

for (const command of blocked) {
  test(`blocks: ${command}`, () => assert.ok(releaseReason(command), command));
}

for (const command of allowed) {
  test(`allows: ${command}`, () => assert.equal(releaseReason(command), null));
}

test("the hook exits 2 with the reason for a release, 0 otherwise", () => {
  const hook = (command) =>
    spawnSync("node", [".claude/hooks/no-releases.mjs"], { input: JSON.stringify({ tool_input: { command } }), encoding: "utf8" });
  const no = hook("gh release create v0.5.0");
  assert.equal(no.status, 2);
  assert.match(no.stderr, /writes a release/);
  assert.equal(hook("git status").status, 0);
  assert.equal(spawnSync("node", [".claude/hooks/no-releases.mjs"], { input: "not json" }).status, 0);
});
