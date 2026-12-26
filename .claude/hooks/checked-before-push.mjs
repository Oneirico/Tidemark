#!/usr/bin/env node
// PreToolUse guard (Claude Code): what an agent pushes has passed
// `npm run precommit:check`, and is not `main`.
//
// The mechanism is a stamp. The last step of `npm run precommit:check` runs
// this file with `--stamp`, which is reached only when every step before it
// passed, and writes the id of the tree that was checked into the git
// directory (nothing in the working tree, nothing to commit). The tree is the
// working directory as `git add -A` would record it, so the check may run
// before the commit, as its name says: commit all of it and HEAD's tree is the
// stamped one. `git push` is then refused unless HEAD's tree is the stamped
// tree. Any change after the check, committed or left out of the commit,
// makes the trees differ, and the check has to pass again.
//
// It also refuses a push to `main`: work is on a branch, and a person merges.
//
// It leaves alone a push that sends no commits (`--delete`, `--dry-run`).
// Pushing a tag is no-releases.mjs's.
//
// WHAT IT DOES NOT COVER. It compares HEAD, so `git push origin other-branch`
// is judged by the branch checked out, not the one sent. The stamp says the
// check passed on this machine with its toolchain, not that CI will. It is a
// file in the git directory, and an agent that writes it by hand has lied, not
// been stopped. A person's own push is not a tool call and is never seen. And
// how a command is read has limits of its own: shell.mjs.
import { spawnSync } from "node:child_process";
import { copyFileSync, existsSync, readFileSync, rmSync, writeFileSync } from "node:fs";

import { commands, git, guard, isMain } from "./shell.mjs";

const SENDS_NOTHING = /^(--delete|-d|--dry-run|-n|--help|-h)$/;
const MAIN = /^(\+?([^:]*:)?(refs\/heads\/)?main)$/;

/** What `command` pushes: null when nothing, else whether a word of it names `main` and whether it sends the branch checked out. */
export function pushed(command) {
  for (const ws of commands(command)) {
    const rest = git(ws);
    if (rest?.[0] !== "push" || rest.some((w) => SENDS_NOTHING.test(w))) continue;
    const refs = rest.slice(1).filter((w) => !w.startsWith("-")).slice(1);
    return { main: refs.some((w) => MAIN.test(w)), head: refs.length === 0 || refs.includes("HEAD") };
  }
  return null;
}

function run(cwd, args, env = {}) {
  const r = spawnSync("git", args, { cwd, encoding: "utf8", env: { ...process.env, ...env } });
  return r.status === 0 ? r.stdout.trim() : null;
}

const inGitDir = (cwd, name) => run(cwd, ["rev-parse", "--path-format=absolute", "--git-path", name]);

/** The id of the tree the working directory would commit with `git add -A`, through an index of its own. */
function workingTree(cwd) {
  const [index, scratch] = [inGitDir(cwd, "index"), inGitDir(cwd, "tidemark-checked.index")];
  if (!index || !scratch) return null;
  try {
    if (existsSync(index)) copyFileSync(index, scratch);
    const env = { GIT_INDEX_FILE: scratch };
    return run(cwd, ["add", "-A"], env) === null ? null : run(cwd, ["write-tree"], env);
  } finally {
    rmSync(scratch, { force: true });
  }
}

/** Records that the check passed on the working directory as it is. False when this is not a git checkout. */
export function stamp(cwd) {
  const [file, tree] = [inGitDir(cwd, "tidemark-checked"), workingTree(cwd)];
  if (!file || !tree) return false;
  writeFileSync(file, `${tree}\n`);
  return true;
}

/** Why `command`, run in `cwd`, must not push, or null. */
export function pushReason(command, cwd) {
  const push = pushed(command);
  if (!push) return null;
  if (push.main || (push.head && run(cwd, ["symbolic-ref", "--short", "-q", "HEAD"]) === "main")) return "`git push` sends to `main`; work is on a branch, and a person merges";
  const head = run(cwd, ["rev-parse", "HEAD^{tree}"]);
  const file = inGitDir(cwd, "tidemark-checked");
  if (!head || !file) return null; // not a repository, or no commit: nothing to judge
  const checked = existsSync(file) ? readFileSync(file, "utf8").trim() : "";
  return checked === head ? null : "`npm run precommit:check` has not passed on what HEAD holds";
}

if (isMain(import.meta)) {
  if (process.argv.includes("--stamp")) {
    process.stdout.write(stamp(process.cwd()) ? "precommit:check passed; recorded for this tree. Commit all of it and it can be pushed.\n" : "precommit:check passed; not a git checkout, so nothing was recorded.\n");
    process.exit(0);
  }
  await guard(
    (tool, cwd) => pushReason(String(tool.command ?? ""), cwd),
    (why) =>
      `Blocked: ${why}.\n\n` +
      "Run `npm run precommit:check` (formatting, lints, the licence list, the tests, Tidemark gating itself). " +
      "When it passes it records the tree it checked; commit everything it saw, change nothing after, and push.\n",
  );
}
