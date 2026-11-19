// The code-health loop inside an agent (#54): `tidemark hook edit|stop` and
// `init --agent-hooks`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { repo } from "./helpers.mjs";

const BIN = fileURLToPath(new URL("../bin/tidemark.mjs", import.meta.url));
const ENV = { ...process.env, GIT_AUTHOR_NAME: "t", GIT_AUTHOR_EMAIL: "t@example.test", GIT_COMMITTER_NAME: "t",
  GIT_COMMITTER_EMAIL: "t@example.test", GIT_CONFIG_GLOBAL: "/dev/null", GIT_CONFIG_NOSYSTEM: "1" };
const git = (root, ...args) => spawnSync("git", args, { cwd: root, env: ENV, encoding: "utf8" });
const tidemark = (root, args, { input = "", env = {} } = {}) => spawnSync(process.execPath, [BIN, ...args], {
  cwd: root, encoding: "utf8", input, env: { ...ENV, CLAUDE_PROJECT_DIR: root, TIDEMARK_BASE: "", ...env },
});
const settingsOf = (root) => JSON.parse(readFileSync(join(root, ".claude/settings.json"), "utf8"));

function project() {
  const root = repo({ ".tidemark/config.json": { checks: { size: { maxFunctionLines: 4 } } }, "src/a.ts": "export const a = 1;\n" });
  git(root, "init", "-q", "-b", "main");
  tidemark(root, ["baseline", "--root", root]);
  git(root, "add", "-A");
  git(root, "commit", "-q", "-m", "start");
  return root;
}
const LONG = "export function grow(a) {\n" + "  a++;\n".repeat(6) + "  return a;\n}\n";

test("init --agent-hooks writes a PostToolUse hook on edits and a Stop hook, keeps others, and is idempotent (#54)", () => {
  const root = repo({ ".claude/settings.json": { permissions: { allow: ["Bash(npm test)"] },
    hooks: { PostToolUse: [{ matcher: "Bash", hooks: [{ type: "command", command: "echo hi" }] }] } } });
  const r = tidemark(root, ["init", "--agent-hooks", "--root", root]);
  assert.equal(r.status, 0, r.stderr);
  const s = settingsOf(root);
  assert.deepEqual(s.permissions, { allow: ["Bash(npm test)"] });
  assert.equal(s.hooks.PostToolUse[0].hooks[0].command, "echo hi");
  const edit = s.hooks.PostToolUse[1];
  assert.match(edit.matcher, /^Edit\|MultiEdit\|Write/);
  assert.deepEqual(edit.hooks.map((h) => h.type), ["command"]);
  assert.match(edit.hooks[0].command, /^npx --yes github:Oneirico\/tidemark#v\d+\.\d+\.\d+ hook edit$/);
  assert.match(s.hooks.Stop[0].hooks[0].command, / hook stop$/);
  const before = readFileSync(join(root, ".claude/settings.json"), "utf8");
  assert.equal(tidemark(root, ["init", "--agent-hooks", "--root", root]).status, 0);
  assert.equal(readFileSync(join(root, ".claude/settings.json"), "utf8"), before);
});

test("init --agent-hooks uses the repository's own install, and will not replace a different Tidemark hook without --force (#54)", () => {
  const root = repo({ "package.json": { devDependencies: { tidemark: "github:Oneirico/tidemark#v0.5.0" } } });
  tidemark(root, ["init", "--agent-hooks", "--root", root]);
  assert.equal(settingsOf(root).hooks.PostToolUse[0].hooks[0].command, "npx --no-install tidemark hook edit");
  writeFileSync(join(root, "package.json"), "{}");
  const refused = tidemark(root, ["init", "--agent-hooks", "--root", root]);
  assert.equal(refused.status, 2);
  assert.match(refused.stderr, /already runs "npx --no-install tidemark hook edit"/);
  assert.equal(tidemark(root, ["init", "--agent-hooks", "--force", "--root", root]).status, 0);
  assert.match(settingsOf(root).hooks.PostToolUse[0].hooks[0].command, /github:Oneirico/);
});

test("hook edit: exit 2 with the changed file's findings on stderr, for the agent; 0 once fixed (#54)", () => {
  const root = project();
  writeFileSync(join(root, "src/b.ts"), LONG);
  const r = tidemark(root, ["hook", "edit"], { input: JSON.stringify({ hook_event_name: "PostToolUse", tool_name: "Write" }) });
  assert.equal(r.status, 2);
  assert.match(r.stderr, /tidemark: 1 to fix in 1 changed file[\s\S]*src\/b\.ts:1 {2}grow\(\) is 9 code lines/);
  assert.equal(r.stdout, "");
  writeFileSync(join(root, "src/b.ts"), "export const grow = (a) => a + 6;\n");
  assert.equal(tidemark(root, ["hook", "edit"]).status, 0);
});

test("hook stop: the full check blocks the stop once; a second stop is let through for the person (#54)", () => {
  const root = project();
  writeFileSync(join(root, "src/b.ts"), LONG);
  const first = tidemark(root, ["hook", "stop"], { input: JSON.stringify({ stop_hook_active: false }) });
  assert.equal(first.status, 2);
  assert.match(first.stderr, /grow\(\) is 9 code lines/);
  const again = tidemark(root, ["hook", "stop"], { input: JSON.stringify({ stop_hook_active: true }) });
  assert.equal(again.status, 0);
  assert.match(again.stderr, /left for the person to decide/);
});

test("hook stop also judges against TIDEMARK_BASE, the feature's start (#54)", () => {
  const root = project();
  const start = git(root, "rev-parse", "HEAD").stdout.trim();
  writeFileSync(join(root, "src/b.ts"), LONG);
  tidemark(root, ["baseline", "--accept-new", "--root", root]);
  git(root, "add", "-A");
  git(root, "commit", "-q", "-m", "story 1, its debt accepted");
  assert.equal(tidemark(root, ["hook", "stop"]).status, 0);
  const r = tidemark(root, ["hook", "stop"], { env: { TIDEMARK_BASE: start } });
  assert.equal(r.status, 2);
  assert.match(r.stderr, /judged against the mark at/);
});

test("hook: a Tidemark that cannot run is the person's problem (exit 1), not a loop for the agent (#54)", () => {
  const root = repo({ "src/a.ts": "export const a = 1;\n" });
  const r = tidemark(root, ["hook", "edit"]);
  assert.equal(r.status, 1);
  assert.match(r.stderr, /not inside a git repository/);
  assert.equal(tidemark(root, ["hook", "nope"]).status, 1);
});
