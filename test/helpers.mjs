// Build a throwaway repository on disk from { "path": "content" } and run
// Tidemark over it. Tests never point at a real repository.
import { mkdtempSync, mkdirSync, writeFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, dirname } from "node:path";
import { after } from "node:test";
import { runChecks } from "../src/engine/run.mjs";

const made = [];
after(() => { for (const d of made) rmSync(d, { recursive: true, force: true }); });

export function repo(files) {
  const root = mkdtempSync(join(tmpdir(), "tidemark-"));
  made.push(root);
  for (const [path, content] of Object.entries(files)) {
    const abs = join(root, path);
    mkdirSync(dirname(abs), { recursive: true });
    writeFileSync(abs, typeof content === "string" ? content : JSON.stringify(content, null, 2));
  }
  return root;
}

/** Findings of one check over a repo built from `files`. */
export function findings(files, check) {
  return runChecks(repo(files), { only: [check] }).findings;
}

export const rules = (fs) => fs.map((f) => `${f.rule}@${f.line}`);
