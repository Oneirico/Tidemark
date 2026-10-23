// The copy mutants are planted in (#42). The first adopter's hand audit ran
// mutators in parallel in one checkout; each saw the others' edits, and the
// results could not be trusted. So: one throwaway copy per run, one mutant at
// a time, and the original checkout is never opened for writing.
//
// Dependency directories are linked, not copied — a test needs its
// node_modules, not a second gigabyte of it. `.git` is left out: a mutant run
// has no business with history. A planted file is restored from the bytes
// read before it was touched, and read back; any difference stops the run.
import { mkdtempSync, readdirSync, copyFileSync, symlinkSync, readlinkSync, mkdirSync, readFileSync, writeFileSync, rmSync, lstatSync } from "node:fs";
import { join } from "node:path";
import { tmpdir } from "node:os";

export const LINKED = new Set(["node_modules", ".venv", "venv", ".tox", ".julia"]);
const LEFT_OUT = new Set([".git"]);

export class RestoreFailed extends Error {}

function copyTree(from, to, linked) {
  mkdirSync(to, { recursive: true });
  for (const e of readdirSync(from, { withFileTypes: true })) {
    const src = join(from, e.name), dst = join(to, e.name);
    if (LEFT_OUT.has(e.name)) continue;
    if (e.isSymbolicLink()) symlinkSync(readlinkSync(src), dst);
    else if (e.isDirectory()) {
      if (linked.has(e.name)) symlinkSync(src, dst, "dir");
      else copyTree(src, dst, linked);
    } else if (e.isFile()) copyFileSync(src, dst);
  }
}

/** A throwaway copy of `root`: { dir, plant(rel, text), restore(rel), dispose() }. */
export function isolate(root, { link = [] } = {}) {
  const dir = mkdtempSync(join(tmpdir(), "tidemark-mutate-"));
  copyTree(root, dir, new Set([...LINKED, ...link]));
  const originals = new Map();
  return {
    dir,
    plant(rel, text) {
      const abs = join(dir, rel);
      if (lstatSync(abs).isSymbolicLink()) throw new RestoreFailed(`${rel} is a link into the original checkout; it will not be written`);
      if (!originals.has(rel)) originals.set(rel, readFileSync(abs));
      writeFileSync(abs, text);
    },
    restore(rel) {
      const abs = join(dir, rel);
      writeFileSync(abs, originals.get(rel));
      if (!readFileSync(abs).equals(originals.get(rel))) throw new RestoreFailed(`${rel} did not restore byte for byte; the run stops`);
    },
    dispose() { rmSync(dir, { recursive: true, force: true }); },
  };
}
