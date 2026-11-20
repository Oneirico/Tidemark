// tidemark <command> [options]
//
//   check      Gate: fail (exit 1) on any finding above the mark — new since
//              the baseline, or a measured one that grew. The default command.
//   report     The same run, never failing: every finding, new ones tagged.
//   baseline   Lower the mark to what is left. Shrink-only; `--accept-new`
//              raises it, which the baseline's diff shows a reviewer.
//              With no baseline yet, records everything (adoption).
//   checks     List the checks.
//   schema     Print the JSON Schema of .tidemark/config.json.
//   init       Write a starter .tidemark/config.json and the first baseline.
//              `--own-domain a.com,b.com` names the organisation's domains;
//              `--force` overwrites an existing config.
//   sweep      Read every repository a GitHub App can see, read-only, one
//              JSON report each: `sweep --org <org> [--out dir] [--repos a,b]`.
//              Its own header (src/cli/sweep.mjs) names the credentials.
//   mutate     Plant a bug under each test that pins source text, run that
//              test file alone, ratchet the survivors (#42). Runs the
//              repository's own test commands: src/cli/mutate.mjs.
//   hook       `hook edit` / `hook stop`: Claude Code's hooks (#54) — the
//              changed files after an edit, the full check before stopping;
//              exit 2 hands the findings to the agent. `init --agent-hooks`
//              writes them into .claude/settings.json: src/cli/hook.mjs.
//
// Options: --root <dir> (default: cwd) · --format text|json|sarif ·
//          --output <file> · --only <id,id> · --accept-new ·
//          --own-domain <a.com,b.com> · --force (init) · --agent-hooks (init) ·
//          --import <tool.sarif> (repeatable): another tool's findings, ratcheted ·
//          --base <commit> (check, report): judge against the mark as it stood
//            at that commit — its tree's findings, by today's config — not the
//            baseline file; with it, `report` and JSON also list hotspots ·
//          --changed (check, report): only the files that differ from HEAD (or
//            from --base); short text, for an agent's edit hook
//
// Exit: 0 clean · 1 findings above the mark · 2 usage or config error.
import { readFileSync, writeFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { runChecks } from "../engine/run.mjs";
import { CONFIG_DIR, BASELINE_FILE, ConfigError, loadConfig } from "../engine/config.mjs";
import { readBaseline, compare, nextBaseline, writeBaseline, readFloors, compareFloors, nextFloors } from "../engine/baseline.mjs";
import { CHECKS } from "../checks/index.mjs";
import * as formats from "../report/formats.mjs";
import { configSchema } from "../engine/schema.mjs";
import { init } from "./init.mjs";
import { runSweep } from "./sweep.mjs";
import { runMutate } from "./mutate.mjs";
import { markAt, scopeOf, inFiles, hotspots } from "./base.mjs";
import { runHook, writeAgentHooks, runnerFor } from "./hook.mjs";
import { GitError } from "../git/git.mjs";

const COMMANDS = new Set(["check", "report", "baseline", "checks", "schema", "init", "help"]);
const VERSION = JSON.parse(readFileSync(new URL("../../package.json", import.meta.url), "utf8")).version;

export class UsageError extends Error {}

// Each option: what it sets on the arguments; `value()` takes the next word.
const list = (v) => v.split(",").map((d) => d.trim()).filter(Boolean);
const FLAGS = {
  "--root": (a, value) => { a.root = resolve(value()); },
  "--format": (a, value) => { a.format = value(); },
  "--output": (a, value) => { a.output = value(); },
  "--only": (a, value) => { a.only = value().split(","); },
  "--accept-new": (a) => { a.acceptNew = true; },
  "--own-domain": (a, value) => { a.ownDomains = list(value()); },
  "--force": (a) => { a.force = true; },
  "--import": (a, value) => { a.imports.push(value()); },
  "--base": (a, value) => { a.base = value(); },
  "--changed": (a) => { a.changed = true; },
  "--agent-hooks": (a) => { a.agentHooks = true; },
  "--version": (a) => { a.command = "version"; },
};

export function parseArgs(argv) {
  const a = { command: "check", root: process.cwd(), format: "text", output: null, only: null, acceptNew: false, ownDomains: [], force: false, imports: [], base: null, changed: false, agentHooks: false };
  const rest = [...argv];
  if (rest[0] && !rest[0].startsWith("-")) a.command = rest.shift();
  if (!COMMANDS.has(a.command)) throw new UsageError(`unknown command "${a.command}"`);
  const value = (flag) => {
    const v = rest.shift();
    if (v === undefined || v.startsWith("--")) throw new UsageError(`${flag} needs a value`);
    return v;
  };
  while (rest.length) {
    const flag = rest.shift();
    const set = FLAGS[flag];
    if (!set) throw new UsageError(`unknown option "${flag}"`);
    set(a, () => value(flag));
  }
  if (!["text", "json", "sarif"].includes(a.format)) throw new UsageError(`--format must be text, json or sarif`);
  // A commit or an edit is a way to judge, never a way to write the mark.
  if ((a.base || a.changed) && a.command === "baseline") throw new UsageError("baseline takes neither --base nor --changed: it writes the mark from the whole tree");
  return a;
}

function listChecks() {
  return CHECKS.map((c) => `${c.id.padEnd(16)} ${c.title}\n${" ".repeat(17)}${c.description}\n${" ".repeat(17)}practice: ${c.practice}`).join("\n\n") + "\n";
}

function emit(args, body) {
  if (args.output !== null) writeFileSync(args.output, body);
  else process.stdout.write(body);
}

// A config or git problem is the user's to fix and says so itself; anything else is Tidemark's.
const errorText = (e) => `tidemark: ${e instanceof ConfigError || e instanceof GitError ? "" : "error: "}${e.message}\n`;

function runInit(args) {
  try {
    const r = args.agentHooks ? writeAgentHooks(args.root, runnerFor(args.root, VERSION), { force: args.force })
      : init(args.root, { ownDomains: args.ownDomains, force: args.force });
    if (r.out) process.stdout.write(r.out);
    if (r.err) process.stderr.write(r.err);
    return r.code;
  } catch (e) {
    process.stderr.write(errorText(e));
    return 2;
  }
}

// The commands that print something fixed, or set a repository up: no run, no mark.
const SIMPLE = {
  help: () => process.stdout.write(readFileSync(new URL(import.meta.url), "utf8").split("\nimport")[0].replace(/^\/\/ ?/gm, "") + "\n"),
  version: () => process.stdout.write(`${VERSION}\n`),
  checks: () => process.stdout.write(listChecks()),
  schema: () => process.stdout.write(JSON.stringify(configSchema(), null, 2) + "\n"),
};

/**
 * Runs the CLI; returns the exit code, or a promise of it for `sweep`.
 * `output`: where the report goes instead of stdout (a file descriptor) — the
 * agent hooks write it to stderr, which is what Claude Code hands the agent.
 */
export function main(argv, { output = null } = {}) {
  if (argv[0] === "sweep") return runSweep(argv.slice(1));
  if (argv[0] === "mutate") return runMutate(argv.slice(1));
  if (argv[0] === "hook") return runHook(argv.slice(1), main);
  let args;
  try {
    args = parseArgs(argv);
  } catch (e) {
    process.stderr.write(`tidemark: ${e.message}\n`);
    return 2;
  }
  if (output !== null) args.output = output;
  if (SIMPLE[args.command]) { SIMPLE[args.command](); return 0; }
  if (args.command === "init") return runInit(args);

  const baselinePath = join(args.root, CONFIG_DIR, BASELINE_FILE);
  let j;
  try {
    j = judge(args, baselinePath);
  } catch (e) {
    process.stderr.write(errorText(e));
    return 2;
  }
  const { run, mark, floors } = j;
  const { fresh, shrunk } = compare(run.findings, mark, run.ran);
  const fell = compareFloors(run.floors, floors, run.ran);
  if (args.command === "baseline") return writeMark(args, baselinePath, { run, mark, floors, fresh, fell });

  const gating = args.command === "check";
  // A count that fell is not a finding in a file; it is shown, and gates, like one.
  const view = { root: args.root, findings: [...run.findings, ...fell], waived: run.waived, ran: run.ran,
    fresh: [...fresh, ...fell], shrunk, files: run.files.length, gating, version: VERSION,
    mark: j.describe, changed: j.changed, hotspots: j.hotspots, health: run.health };
  emit(args, formats[args.format](view));
  return gating && view.fresh.length ? 1 : 0;
}

/**
 * The run, and what it is judged against: the baseline file, or (`--base`)
 * the mark at a commit. With `--changed`, only the files that differ from
 * that commit, and only their entries of the mark.
 */
function judge(args, baselinePath) {
  const scope = scopeOf(args.root, args);
  const run = runChecks(args.root, { only: args.only, imports: args.imports, changed: scope.changed, within: scope.within });
  let mark, floors, describe;
  if (args.base) {
    ({ mark, floors } = markAt(args.root, scope.commit, { only: args.only, config: loadConfig(args.root), changed: scope.changed }));
    describe = { kind: "commit", commit: scope.commit, ref: args.base };
  } else {
    mark = readBaseline(baselinePath);
    floors = readFloors(baselinePath);
    describe = { kind: "baseline", path: `${CONFIG_DIR}/${BASELINE_FILE}` };
  }
  return {
    run, describe, mark: inFiles(mark, scope.changed, 2), floors: inFiles(floors, scope.changed, 1),
    changed: scope.changed ? { against: scope.commit, files: run.files.filter((f) => scope.changed(f.rel)).length, skipped: run.skipped } : null,
    hotspots: args.base ? hotspots(args.root, scope.commit, run) : null,
  };
}

function writeMark(args, baselinePath, { run, mark: baseline, floors, fresh, fell }) {
  const next = nextBaseline(run.findings, baseline, { acceptNew: args.acceptNew, ran: run.ran });
  const nextFloor = nextFloors(run.floors, floors, { acceptNew: args.acceptNew, ran: run.ran });
  writeBaseline(baselinePath, Object.keys(nextFloor).length ? { ...next, floors: nextFloor } : next);
  if (fell.length && !args.acceptNew) {
    process.stdout.write(`tidemark: ${fell.length} count(s) fell below their floor and were NOT lowered (use --accept-new)\n`);
  }
  const before = baseline ? baseline.size : 0;
  process.stdout.write(`tidemark: baseline ${baseline ? `${before} -> ` : "created with "}${Object.keys(next.entries).length} entries` +
    `${baseline && fresh.length && !args.acceptNew ? `; ${fresh.length} new finding(s) NOT recorded (use --accept-new)` : ""}\n`);
  return 0;
}
