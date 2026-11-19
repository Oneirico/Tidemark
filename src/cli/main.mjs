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
//
// Options: --root <dir> (default: cwd) · --format text|json|sarif ·
//          --output <file> · --only <id,id> · --accept-new ·
//          --own-domain <a.com,b.com> · --force (init) ·
//          --import <tool.sarif> (repeatable): another tool's findings, ratcheted
//
// Exit: 0 clean · 1 findings above the mark · 2 usage or config error.
import { readFileSync, writeFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { runChecks } from "../engine/run.mjs";
import { CONFIG_DIR, BASELINE_FILE, ConfigError } from "../engine/config.mjs";
import { readBaseline, compare, nextBaseline, writeBaseline, readFloors, compareFloors, nextFloors } from "../engine/baseline.mjs";
import { CHECKS } from "../checks/index.mjs";
import * as formats from "../report/formats.mjs";
import { configSchema } from "../engine/schema.mjs";
import { init } from "./init.mjs";
import { runSweep } from "./sweep.mjs";
import { runMutate } from "./mutate.mjs";

const COMMANDS = new Set(["check", "report", "baseline", "checks", "schema", "init", "help"]);
const VERSION = JSON.parse(readFileSync(new URL("../../package.json", import.meta.url), "utf8")).version;

export class UsageError extends Error {}

export function parseArgs(argv) {
  const a = { command: "check", root: process.cwd(), format: "text", output: null, only: null, acceptNew: false, ownDomains: [], force: false, imports: [] };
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
    if (flag === "--root") a.root = resolve(value(flag));
    else if (flag === "--format") a.format = value(flag);
    else if (flag === "--output") a.output = value(flag);
    else if (flag === "--only") a.only = value(flag).split(",");
    else if (flag === "--accept-new") a.acceptNew = true;
    else if (flag === "--own-domain") a.ownDomains = value(flag).split(",").map((d) => d.trim()).filter(Boolean);
    else if (flag === "--force") a.force = true;
    else if (flag === "--import") a.imports.push(value(flag));
    else if (flag === "--version") a.command = "version";
    else throw new UsageError(`unknown option "${flag}"`);
  }
  if (!["text", "json", "sarif"].includes(a.format)) throw new UsageError(`--format must be text, json or sarif`);
  return a;
}

function listChecks() {
  return CHECKS.map((c) => `${c.id.padEnd(16)} ${c.title}\n${" ".repeat(17)}${c.description}\n${" ".repeat(17)}practice: ${c.practice}`).join("\n\n") + "\n";
}

function emit(args, body) {
  if (args.output) writeFileSync(args.output, body);
  else process.stdout.write(body);
}

const errorText = (e) => `tidemark: ${e instanceof ConfigError ? "" : "error: "}${e.message}\n`;

function runInit(args) {
  try {
    const r = init(args.root, { ownDomains: args.ownDomains, force: args.force });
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

/** Runs the CLI; returns the exit code, or a promise of it for `sweep`. */
export function main(argv) {
  if (argv[0] === "sweep") return runSweep(argv.slice(1));
  if (argv[0] === "mutate") return runMutate(argv.slice(1));
  let args;
  try {
    args = parseArgs(argv);
  } catch (e) {
    process.stderr.write(`tidemark: ${e.message}\n`);
    return 2;
  }
  if (SIMPLE[args.command]) { SIMPLE[args.command](); return 0; }
  if (args.command === "init") return runInit(args);

  const baselinePath = join(args.root, CONFIG_DIR, BASELINE_FILE);
  let run, baseline, floors;
  try {
    run = runChecks(args.root, { only: args.only, imports: args.imports });
    baseline = readBaseline(baselinePath);
    floors = readFloors(baselinePath);
  } catch (e) {
    process.stderr.write(errorText(e));
    return 2;
  }
  const { fresh, shrunk } = compare(run.findings, baseline, run.ran);
  const fell = compareFloors(run.floors, floors, run.ran);
  if (args.command === "baseline") return writeMark(args, baselinePath, { run, mark: baseline, floors, fresh, fell });

  const gating = args.command === "check";
  // A count that fell is not a finding in a file; it is shown, and gates, like one.
  const view = { root: args.root, findings: [...run.findings, ...fell], waived: run.waived, ran: run.ran,
    fresh: [...fresh, ...fell], shrunk, files: run.files.length, gating, version: VERSION };
  emit(args, formats[args.format](view));
  return gating && view.fresh.length ? 1 : 0;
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
