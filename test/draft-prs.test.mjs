import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { test } from "node:test";

import { prReason } from "../.claude/hooks/draft-prs.mjs";

const blocked = [
  "gh pr create --title x --body y",
  "gh pr create --fill",
  "cd rust && gh pr create -t x -b y",
  "gh -R o/r pr create --title x",
  'gh pr create --title "a --draft of the notes" --body y',
  "gh pr merge 12 --squash",
  "gh pr merge --auto",
  "gh api repos/o/r/pulls -f title=x -f head=b -f base=main",
  "gh api -X PUT repos/o/r/pulls/12/merge",
];

const allowed = [
  "gh pr create --draft --title x --body y",
  "gh pr create -d --fill",
  "gh pr create --title x --body-file - --draft <<'EOF'\nbody\nEOF",
  "gh pr view 12",
  "gh pr list",
  "gh pr ready 12",
  "gh pr checks",
  "gh api repos/o/r/pulls",
  "gh api repos/o/r/pulls/12/merge",
  "gh api repos/o/r/pulls -f title=x -f head=b -f base=main -F draft=true",
  'git commit -m "docs: gh pr create and gh pr merge are a person\'s"',
  "grep -rn 'gh pr merge' docs",
];

for (const command of blocked) {
  test(`blocks: ${command}`, () => assert.ok(prReason(command), command));
}

for (const command of allowed) {
  test(`allows: ${command}`, () => assert.equal(prReason(command), null));
}

test("the hook exits 2 with the reason for a pull request that is not a draft, 0 otherwise", () => {
  const hook = (command) =>
    spawnSync("node", [".claude/hooks/draft-prs.mjs"], { input: JSON.stringify({ tool_input: { command } }), encoding: "utf8" });
  const no = hook("gh pr create --title x");
  assert.equal(no.status, 2);
  assert.match(no.stderr, /without `--draft`/);
  assert.equal(hook("gh pr create --draft --title x").status, 0);
  assert.equal(spawnSync("node", [".claude/hooks/draft-prs.mjs"], { input: "not json" }).status, 0);
});
