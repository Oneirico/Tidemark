#!/usr/bin/env node
// How long a full run takes (#38), over a fixed tree: this repository as it
// was at a tag, unpacked from git objects, so every machine and every branch
// times the same files. A slow check should be found here, not by an adopter.
//
//   npm run bench                                   # release build, v0.8.0's tree, 5 runs
//   node scripts/bench.mjs --runs 10 --ref v0.7.0
//   node scripts/bench.mjs --binary path/to/tidemark --json
//   node scripts/bench.mjs --per-check              # one timed run per check as well
//
// The binary runs `report` (every check, nothing judged against a baseline)
// on one warm-up run, then on --runs timed ones; the median is the number to
// compare. Node built-ins only; nothing reaches the network.
import { spawnSync } from "node:child_process";
import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import { pathToFileURL } from "node:url";
import { parseArgs } from "node:util";

const REPO = path.resolve(path.dirname(new URL(import.meta.url).pathname), "..");
export const DEFAULT_REF = "v0.8.0";

/** The median of `ms`, and its spread, each rounded to a tenth. */
export function summary(ms) {
  if (ms.length === 0) throw new Error("no runs to summarise");
  const sorted = [...ms].sort((a, b) => a - b);
  const mid = sorted.length >> 1;
  const median = sorted.length % 2 ? sorted[mid] : (sorted[mid - 1] + sorted[mid]) / 2;
  const tenth = (n) => Math.round(n * 10) / 10;
  return { runs: sorted.length, median: tenth(median), min: tenth(sorted[0]), max: tenth(sorted.at(-1)) };
}

/** The check ids `tidemark checks` lists: each entry's first word, unindented. */
export function checkIds(listing) {
  return listing
    .split("\n")
    .filter((l) => /^\S/.test(l))
    .map((l) => l.split(/\s+/)[0]);
}

function run(cmd, args, opts = {}) {
  const r = spawnSync(cmd, args, { maxBuffer: 1 << 30, ...opts });
  if (r.error) throw r.error;
  return r;
}

/** `ref`'s tree, unpacked into a new temporary folder. */
function unpack(ref) {
  const dir = mkdtempSync(path.join(tmpdir(), "tidemark-bench-"));
  const tar = run("git", ["-C", REPO, "archive", "--format=tar", ref]);
  if (tar.status !== 0) throw new Error(`git archive ${ref}: ${tar.stderr}`);
  const x = run("tar", ["-x", "-C", dir], { input: tar.stdout });
  if (x.status !== 0) throw new Error(`tar: ${x.stderr}`);
  return dir;
}

function build() {
  // In rust/, where rustup finds the pinned toolchain: it reads the directory cargo starts in, not the manifest's.
  const r = run("cargo", ["build", "--quiet", "--release"], { cwd: path.join(REPO, "rust"), stdio: "inherit" });
  if (r.status !== 0) throw new Error("cargo build failed");
  return path.join(REPO, "rust/target/release/tidemark");
}

/** Milliseconds for each of `runs` runs of `report` over `root`, after one warm-up. */
function time(binary, root, runs, extra = []) {
  const once = () => {
    const start = process.hrtime.bigint();
    const r = run(binary, ["report", "--root", root, "--format", "json", ...extra]);
    // `report` judges nothing: anything but 0 is the binary refusing the tree.
    if (r.status !== 0) throw new Error(`tidemark report exited ${r.status}: ${r.stderr}`);
    return Number(process.hrtime.bigint() - start) / 1e6;
  };
  once();
  return Array.from({ length: runs }, once);
}

function main() {
  const { values } = parseArgs({
    options: {
      ref: { type: "string", default: DEFAULT_REF },
      runs: { type: "string", default: "5" },
      binary: { type: "string" },
      json: { type: "boolean", default: false },
      "per-check": { type: "boolean", default: false },
    },
  });
  const runs = Number.parseInt(values.runs, 10);
  if (!(runs > 0)) throw new Error("--runs must be a positive whole number");
  const binary = values.binary ? path.resolve(values.binary) : build();
  const root = unpack(values.ref);
  try {
    const result = { ref: values.ref, total: summary(time(binary, root, runs)) };
    if (values["per-check"]) {
      const ids = checkIds(run(binary, ["checks"]).stdout.toString());
      result.checks = Object.fromEntries(ids.map((id) => [id, summary(time(binary, root, 1, ["--only", id]))]));
    }
    if (values.json) {
      process.stdout.write(`${JSON.stringify(result, null, 2)}\n`);
      return;
    }
    const t = result.total;
    console.log(`tidemark report over ${values.ref}: median ${t.median} ms (min ${t.min}, max ${t.max}, ${t.runs} runs)`);
    const slow = Object.entries(result.checks ?? {}).sort((a, b) => b[1].median - a[1].median);
    for (const [id, s] of slow) console.log(`  ${String(s.median).padStart(9)} ms  ${id}`);
  } finally {
    rmSync(root, { recursive: true, force: true });
  }
}

if (import.meta.url === pathToFileURL(process.argv[1] ?? "").href) {
  try {
    main();
  } catch (e) {
    console.error(`bench: ${e.message}`);
    process.exit(1);
  }
}
