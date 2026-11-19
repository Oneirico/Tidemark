// The code-health loop inside an agent (#54): Claude Code runs a hook after
// each edit and before it stops, and reads stderr when a hook exits 2.
//
//   tidemark hook edit   after Edit/Write: `check --changed` — the files the
//                        agent touched, the per-file checks, a short answer;
//   tidemark hook stop   before the agent says it is done: the full `check`,
//                        and `check --base $TIDEMARK_BASE` when that is set
//                        (the feature's start commit).
//
// Exit 2 (Claude Code: "show stderr to the agent") when something is above
// the mark; 1 (shown to the person, not the agent) when Tidemark itself could
// not run — a broken config should not trap the agent in a loop. A stop that
// was already sent back once (`stop_hook_active`) is let through, with the
// findings left for the person, so an agent that cannot fix one does not spin.
//
// `tidemark init --agent-hooks` writes these into `.claude/settings.json`.
import { readFileSync, writeFileSync, existsSync, mkdirSync } from "node:fs";
import { join } from "node:path";

const KINDS = new Set(["edit", "stop"]);

/** Claude Code's hook input on stdin: `{ stop_hook_active, cwd, … }`, or {} when none. */
function hookInput() {
  if (process.stdin.isTTY) return {};
  try { return JSON.parse(readFileSync(0, "utf8") || "{}"); } catch { return {}; }
}

// Tidemark's exit codes, as Claude Code reads a hook's.
const TO_HOOK = { 0: 0, 1: 2, 2: 1 };

/** Runs `tidemark hook <edit|stop>` with `main` (passed in: the CLI's own entry). */
export function runHook(argv, main) {
  const kind = argv[0];
  if (!KINDS.has(kind)) {
    process.stderr.write("tidemark hook: say edit or stop\n");
    return 1;
  }
  const input = hookInput();
  const root = process.env.CLAUDE_PROJECT_DIR || input.cwd || process.cwd();
  const runs = kind === "edit" ? [["check", "--changed"]]
    : [["check"], ...(process.env.TIDEMARK_BASE ? [["check", "--base", process.env.TIDEMARK_BASE]] : [])];
  let worst = 0;
  for (const args of runs) {
    const code = main([...args, "--root", root], { output: process.stderr.fd });
    worst = Math.max(worst, TO_HOOK[code] ?? 1);
  }
  if (worst === 2 && kind === "stop" && input.stop_hook_active) {
    process.stderr.write("tidemark: still above the mark after one more try — left for the person to decide\n");
    return 0;
  }
  return worst;
}

const EDIT_MATCHER = "Edit|MultiEdit|Write|NotebookEdit";
const IS_OURS = /\btidemark\b.*\bhook\s+(edit|stop)\b/;

/** The `.claude/settings.json` hook entries that run `runner hook …`. */
export function agentHooks(runner) {
  return {
    PostToolUse: { matcher: EDIT_MATCHER, hooks: [{ type: "command", command: `${runner} hook edit`, timeout: 60 }] },
    Stop: { hooks: [{ type: "command", command: `${runner} hook stop`, timeout: 300 }] },
  };
}

/** Where a hook entry runs Tidemark: the `edit`/`stop` command it holds, if any. */
const oursIn = (entry) => (entry.hooks ?? []).find((h) => IS_OURS.test(h.command ?? ""));

/**
 * Merge Tidemark's hooks into `.claude/settings.json`, keeping every other
 * hook and setting. Returns { code, out?, err? }; a different Tidemark hook
 * already there is replaced only with `force`.
 */
export function writeAgentHooks(root, runner, { force = false } = {}) {
  const dir = join(root, ".claude");
  const path = join(dir, "settings.json");
  let settings = {};
  if (existsSync(path)) {
    try { settings = JSON.parse(readFileSync(path, "utf8")); } catch (e) {
      return { code: 2, err: `tidemark: .claude/settings.json: ${e.message}\n` };
    }
  }
  settings.hooks ??= {};
  let changed = false;
  for (const [event, entry] of Object.entries(agentHooks(runner))) {
    const list = (settings.hooks[event] ??= []);
    const at = list.findIndex(oursIn);
    if (at < 0) { list.push(entry); changed = true; continue; }
    if (oursIn(list[at]).command === entry.hooks[0].command) continue;
    if (!force) return { code: 2, err: `tidemark: .claude/settings.json already runs "${oursIn(list[at]).command}" on ${event} — edit it, or run init --agent-hooks --force\n` };
    list[at] = entry;
    changed = true;
  }
  if (!changed) return { code: 0, out: "tidemark: .claude/settings.json already has Tidemark's hooks\n" };
  mkdirSync(dir, { recursive: true });
  writeFileSync(path, JSON.stringify(settings, null, 2) + "\n");
  return { code: 0, out: `tidemark: wrote Tidemark's hooks into .claude/settings.json (${runner} hook edit, hook stop)\n` };
}

/** How the hooks call Tidemark: the repository's own install when it has one, else the pinned release. */
export function runnerFor(root, version) {
  const pinned = `npx --yes github:Oneirico/tidemark#v${version}`;
  const pkg = join(root, "package.json");
  if (!existsSync(pkg)) return pinned;
  try {
    const p = JSON.parse(readFileSync(pkg, "utf8"));
    return p.devDependencies?.tidemark || p.dependencies?.tidemark ? "npx --no-install tidemark" : pinned;
  } catch {
    return pinned; // a package.json Tidemark cannot read is not Tidemark's to judge
  }
}
