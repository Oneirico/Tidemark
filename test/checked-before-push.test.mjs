import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, test } from "node:test";
import { fileURLToPath } from "node:url";

import { pushed, pushReason, stamp } from "../.claude/hooks/checked-before-push.mjs";

const HOOK = fileURLToPath(new URL("../.claude/hooks/checked-before-push.mjs", import.meta.url));

const pushes = [
  "git push",
  "git push -u origin claude/12-thing",
  "cd rust && git push origin HEAD",
  "git -C . push --force-with-lease origin claude/12-thing",
  "npm test && git push",
  "GIT_SSH_COMMAND=ssh git push",
];

const sendsNothing = [
  "git status",
  "git push --dry-run origin claude/12-thing",
  "git push origin --delete claude/12-thing",
  "git log origin/main..HEAD",
  'git commit -m "docs: run the check before git push"',
  "grep -rn 'git push' docs",
];

for (const command of pushes) {
  test(`a push: ${command}`, () => assert.ok(pushed(command), command));
}

for (const command of sendsNothing) {
  test(`not a push: ${command}`, () => assert.equal(pushed(command), null));
}

test("a push that names main is told from one that names a branch", () => {
  for (const command of ["git push origin main", "git push origin HEAD:main", "git push origin +x:refs/heads/main"]) assert.equal(pushed(command)?.main, true, command);
  for (const command of ["git push origin claude/main-menu", "git push origin maintenance", "git push -u origin x"]) assert.equal(pushed(command)?.main, false, command);
});

// A repository of its own: the stamp is per checkout, and this one's must not be touched.
const repo = mkdtempSync(join(tmpdir(), "tidemark-push-"));
after(() => rmSync(repo, { recursive: true, force: true }));
const env = { ...process.env, GIT_CONFIG_GLOBAL: "/dev/null", GIT_CONFIG_SYSTEM: "/dev/null", GIT_AUTHOR_NAME: "t", GIT_AUTHOR_EMAIL: "t@example.invalid", GIT_COMMITTER_NAME: "t", GIT_COMMITTER_EMAIL: "t@example.invalid" };
const git = (...args) => {
  const r = spawnSync("git", args, { cwd: repo, env, encoding: "utf8" });
  assert.equal(r.status, 0, `git ${args.join(" ")}: ${r.stderr}`);
  return r.stdout.trim();
};
const write = (name, text) => writeFileSync(join(repo, name), text);
git("init", "-q", "-b", "work");
write("a.txt", "one\n");
git("add", "-A");
git("commit", "-q", "-m", "one");

test("a push is refused until the check has passed on what HEAD holds, and again after any change", () => {
  assert.match(pushReason("git push -u origin work", repo), /has not passed/);

  assert.ok(stamp(repo));
  assert.equal(pushReason("git push -u origin work", repo), null);
  assert.equal(git("status", "--porcelain"), "", "the stamp is not in the working tree");

  write("a.txt", "two\n");
  git("commit", "-q", "-am", "two");
  assert.match(pushReason("git push", repo), /has not passed/);
});

test("the check may pass before the commit: committing all it saw can be pushed, committing part cannot", () => {
  write("a.txt", "three\n");
  write("b.txt", "new, untracked\n");
  assert.ok(stamp(repo));
  assert.match(pushReason("git push", repo), /has not passed/, "nothing is committed yet");

  git("add", "a.txt");
  git("commit", "-q", "-m", "part");
  assert.match(pushReason("git push", repo), /has not passed/, "b.txt was checked and is not in the commit");

  git("add", "-A");
  git("commit", "-q", "-m", "the rest");
  assert.equal(pushReason("git push", repo), null);
  assert.equal(pushReason("git push --dry-run", repo), null);
});

test("a push to main is refused even when the check has passed, by name or from main itself", () => {
  assert.ok(stamp(repo));
  assert.equal(pushReason("git push origin work", repo), null);
  assert.match(pushReason("git push origin HEAD:main", repo), /sends to `main`/);
  git("checkout", "-q", "-b", "main");
  assert.match(pushReason("git push", repo), /sends to `main`/);
  assert.match(pushReason("git push origin HEAD", repo), /sends to `main`/);
  assert.equal(pushReason("git push origin HEAD:work", repo), null);
  git("checkout", "-q", "work");
});

test("the hook exits 2 with the reason for an unchecked push, 0 once --stamp has run, and 0 for what it cannot read", () => {
  const hook = (command) => spawnSync("node", [HOOK], { input: JSON.stringify({ tool_input: { command }, cwd: repo }), encoding: "utf8" });
  write("a.txt", "four\n");
  git("commit", "-q", "-am", "four");
  const no = hook("git push -u origin work");
  assert.equal(no.status, 2);
  assert.match(no.stderr, /npm run precommit:check/);
  assert.equal(spawnSync("node", [HOOK, "--stamp"], { cwd: repo, env }).status, 0);
  assert.equal(hook("git push -u origin work").status, 0);
  assert.equal(hook("git status").status, 0);
  assert.equal(spawnSync("node", [HOOK], { input: "not json" }).status, 0);
});
