// Read-only git, for judging against a commit (#51), the files an edit
// touched (#52) and how often a file changed since then (#53). Only object
// reads — `rev-parse`, `ls-tree`, `cat-file`, `log` — never the working tree
// or the index: diffing the working tree would run a repository's clean
// filters and its fsmonitor, which are programs the repository names. Which
// files changed is decided here by hashing them the way git does.
//
// Settings that could run something even on an object read are switched off
// per call, and nothing here writes to `.git`.
import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { mkdirSync, writeFileSync, readFileSync, existsSync } from "node:fs";
import { dirname, join } from "node:path";

export class GitError extends Error {}

const SAFE = [
  "-c", "core.fsmonitor=false", "-c", "core.hooksPath=/dev/null", "-c", "log.showSignature=false",
  "-c", "core.pager=cat", "-c", "diff.external=", "-c", "core.quotePath=false", "--no-pager",
];
// A blob this large is not source Tidemark reads (files.mjs skips it too).
const MAX_BYTES = 1024 * 1024;

// `raw`: the output as bytes (blobs), not text.
function git(root, args, { raw = false, input } = {}) {
  const r = spawnSync("git", [...SAFE, ...args], {
    cwd: root, ...(raw ? {} : { encoding: "utf8" }), input, maxBuffer: 1024 * 1024 * 1024,
    env: { ...process.env, GIT_TERMINAL_PROMPT: "0", GIT_OPTIONAL_LOCKS: "0", GIT_PAGER: "cat" },
  });
  if (r.error) throw new GitError(`git: ${r.error.message}`);
  if (r.status !== 0) throw new GitError(String(r.stderr).trim().split("\n")[0] || `git ${args[0]} failed`);
  return r.stdout;
}

/** Where `root` sits inside its repository ("" at the top); throws GitError outside one. */
export function prefixOf(root) {
  try {
    return git(root, ["rev-parse", "--show-prefix"]).trim();
  } catch (e) {
    throw new GitError(`${root} is not inside a git repository (${e.message})`);
  }
}

/** The full commit id `ref` names; throws GitError naming the ref. */
export function resolveCommit(root, ref) {
  try {
    return git(root, ["rev-parse", "--verify", "--quiet", "--end-of-options", `${ref}^{commit}`]).trim();
  } catch {
    throw new GitError(`"${ref}" is not a commit in this repository`);
  }
}

/** Every blob under `root` at `commit`: Map<path relative to root, { oid, mode, size }>. */
export function treeOf(root, commit) {
  const out = new Map();
  const listing = git(root, ["ls-tree", "-r", "-z", "--long", `${commit}:${prefixOf(root)}`]);
  for (const entry of listing.split("\0")) {
    const m = /^(\d+) (\w+) (\w+)\s+(-|\d+)\t([\s\S]+)$/.exec(entry);
    if (!m || m[2] !== "blob") continue;
    out.set(m[5], { mode: m[1], oid: m[3], size: m[4] === "-" ? 0 : Number(m[4]) });
  }
  return out;
}

const objectFormat = (root) => {
  try { return git(root, ["rev-parse", "--show-object-format"]).trim(); } catch { return "sha1"; }
};

/**
 * The files git tracks or would track under root — not what .gitignore
 * excludes, which a build writes (generated clients, bundles) and an old tree
 * never has. Reads the index and walks the tree; never refreshes or writes.
 */
export function workFiles(root) {
  return new Set(git(root, ["ls-files", "-z", "--cached", "--others", "--exclude-standard"]).split("\0").filter(Boolean));
}

/** A predicate: is the file at `rel` (relative to root) different from, or absent in, `commit`? */
export function changedSince(root, commit) {
  const tree = treeOf(root, commit);
  const algo = objectFormat(root) === "sha256" ? "sha256" : "sha1";
  const memo = new Map();
  return (rel) => {
    if (memo.has(rel)) return memo.get(rel);
    const abs = join(root, rel);
    const was = tree.get(rel);
    let changed = !was;
    if (was && existsSync(abs)) {
      const bytes = readFileSync(abs);
      const oid = createHash(algo).update(`blob ${bytes.length}\0`).update(bytes).digest("hex");
      changed = oid !== was.oid;
    }
    memo.set(rel, changed);
    return changed;
  };
}

/**
 * Write `root`'s files as they were at `commit` into `dest` — regular files
 * only (no symlinks, no submodules), none over 1 MB. Returns how many.
 */
export function extractTree(root, commit, dest) {
  const blobs = [...treeOf(root, commit)].filter(([, b]) => (b.mode === "100644" || b.mode === "100755") && b.size <= MAX_BYTES);
  if (!blobs.length) return 0;
  const out = git(root, ["cat-file", "--batch"], { raw: true, input: blobs.map(([, b]) => b.oid).join("\n") + "\n" });
  let at = 0;
  for (const [path] of blobs) {
    const nl = out.indexOf(0x0a, at);
    const size = Number(out.subarray(at, nl).toString().split(" ")[2]);
    const file = join(dest, path);
    mkdirSync(dirname(file), { recursive: true });
    writeFileSync(file, out.subarray(nl + 1, nl + 1 + size));
    at = nl + 1 + size + 1;
  }
  return blobs.length;
}

/** How many commits in `commit..HEAD` touched each file under root: Map<rel, count>. */
export function commitsPerFile(root, commit) {
  const counts = new Map();
  const log = git(root, ["log", "--no-renames", "--relative", "--format=%x01", "--name-only", `${commit}..HEAD`, "--", "."]);
  for (const chunk of log.split("\x01")) {
    for (const path of new Set(chunk.split("\n").map((l) => l.trim()).filter(Boolean))) {
      counts.set(path, (counts.get(path) ?? 0) + 1);
    }
  }
  return counts;
}
