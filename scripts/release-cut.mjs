#!/usr/bin/env node
// The release command (#72). A person runs it; an agent never does
// (.claude/hooks/no-releases.mjs).
//
//   node scripts/release-cut.mjs X.Y.Z               # gate, build, commit, tag, release
//   node scripts/release-cut.mjs X.Y.Z --dry-run     # everything up to the tag; writes nothing
//   node scripts/release-cut.mjs X.Y.Z --run <id>    # use that release-build run's binary
//   node scripts/release-cut.mjs X.Y.Z --local-mac   # also build aarch64-apple-darwin here
//
// 1. Gates origin/main, reading only: rust/Cargo.toml says X.Y.Z, the changelog
//    has its section, action.yml names no release yet, no tag vX.Y.Z exists, and
//    ci.yml passed on that commit.
// 2. Builds: dispatches release-build.yml (the self-hosted runners) for that commit, waits, and
//    downloads its binary, refused unless its SHA-256 matches the one the run
//    wrote and it says it is X.Y.Z.
// 3. Makes ONE commit on top of origin/main with git plumbing (no checkout, no
//    branch): action.yml's TIDEMARK_VERSION and TIDEMARK_SHA256 filled, nothing
//    else. main does not change; the tag is the only name the commit has.
// 4. Tags it (annotated), pushes only the tag, and writes the GitHub release:
//    the changelog section as notes, the binaries and SHA256SUMS as assets.
import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { copyFileSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import { createInterface } from "node:readline/promises";
import { pathToFileURL } from "node:url";
import { parseArgs } from "node:util";

const LINUX = "aarch64-unknown-linux-gnu";
const MAC = "aarch64-apple-darwin";
const VERSION_LINE = /^(\s*)TIDEMARK_VERSION: ""$/m;
const SHA_LINE = /^(\s*)TIDEMARK_SHA256: ""$/m;

/** The `version` of rust/Cargo.toml's [package]. */
export function cargoVersion(toml) {
  const pkg = toml.split(/^\[/m).find((s) => s.startsWith("package]")) ?? "";
  return /^version\s*=\s*"([^"]+)"/m.exec(pkg)?.[1] ?? null;
}

/** The changelog's section for `version`, without its heading; null if it has none. */
export function changelogSection(changelog, version) {
  const lines = changelog.split("\n");
  const at = lines.findIndex((l) => l.startsWith(`## [${version}]`));
  if (at < 0) return null;
  const end = lines.findIndex((l, i) => i > at && l.startsWith("## "));
  const body = lines.slice(at + 1, end < 0 ? undefined : end);
  while (body.length && !/\S/.test(body.at(-1))) body.pop();
  while (body.length && !/\S/.test(body[0])) body.shift();
  return body.length ? `${body.join("\n")}\n` : null;
}

/** action.yml naming release `version` and these `sums` ("<sha>  <asset>" lines). */
export function releaseActionYml(yml, version, sums) {
  if (!VERSION_LINE.test(yml) || !SHA_LINE.test(yml)) {
    throw new Error('action.yml has no empty TIDEMARK_VERSION: "" and TIDEMARK_SHA256: "" to fill');
  }
  const lines = sums.trim().split("\n");
  if (!lines.every((l) => /^[0-9a-f]{64} {2}tidemark-[\w.-]+$/.test(l))) throw new Error(`not SHA256SUMS lines:\n${sums}`);
  return yml
    .replace(VERSION_LINE, (_, pad) => `${pad}TIDEMARK_VERSION: "${version}"`)
    .replace(SHA_LINE, (_, pad) => `${pad}TIDEMARK_SHA256: |\n${lines.map((l) => `${pad}  ${l}`).join("\n")}`);
}

/** SHA256SUMS for the files in `dir`, sorted by name. */
export function sha256sums(dir) {
  return readdirSync(dir)
    .filter((f) => f.startsWith("tidemark-"))
    .sort()
    .map((f) => `${createHash("sha256").update(readFileSync(path.join(dir, f))).digest("hex")}  ${f}`)
    .join("\n")
    .concat("\n");
}

function fail(message) {
  throw new Error(message);
}

/** Run a command (no shell); its stdout, trimmed. Throws on a non-zero exit. */
function run(cmd, args, opts = {}) {
  const r = spawnSync(cmd, args, { encoding: "utf8", maxBuffer: 1 << 26, ...opts });
  if (r.status !== 0) fail(`${cmd} ${args.join(" ")} failed:\n${r.stderr ?? ""}${r.error ?? ""}`);
  return (r.stdout ?? "").trim();
}

const git = (...args) => run("git", args);
const gh = (...args) => run("gh", args);
const show = (commit, file) => git("show", `${commit}:${file}`);

/** Step 1: everything that must hold of origin/main before anything is built. */
function gate(version) {
  git("fetch", "--quiet", "origin", "main", "--tags");
  const base = git("rev-parse", "origin/main");
  const cargo = cargoVersion(show(base, "rust/Cargo.toml"));
  if (cargo !== version) fail(`rust/Cargo.toml at ${base.slice(0, 7)} says ${cargo}, not ${version}`);
  const notes = changelogSection(show(base, "CHANGELOG.md"), version);
  if (!notes) fail(`CHANGELOG.md at ${base.slice(0, 7)} has no "## [${version}]" section`);
  releaseActionYml(show(base, "action.yml"), version, `${"0".repeat(64)}  tidemark-check\n`);
  if (git("tag", "--list", `v${version}`)) fail(`tag v${version} exists here`);
  if (git("ls-remote", "--tags", "origin", `refs/tags/v${version}`)) fail(`tag v${version} exists on origin`);
  const ci = JSON.parse(gh("run", "list", "--workflow", "ci.yml", "--commit", base, "--event", "push", "--json", "conclusion"));
  if (!ci.some((r) => r.conclusion === "success")) fail(`ci.yml has not passed on ${base.slice(0, 7)} (a push to main)`);
  console.log(`gate: origin/main ${base.slice(0, 7)} is ${version}, its CI passed`);
  return { base, notes };
}

const buildRuns = (base) =>
  JSON.parse(gh("run", "list", "--workflow", "release-build.yml", "--commit", base, "--json", "databaseId,status,conclusion,createdAt"));

/** Step 2: the release-build run for `base`, dispatched and waited for unless `id` names one. */
async function buildRun(base, id) {
  if (id) return id;
  const started = new Date();
  gh("workflow", "run", "release-build.yml", "--ref", "main");
  for (let i = 0; i < 60; i++) {
    const found = buildRuns(base).find((r) => new Date(r.createdAt) >= new Date(started.getTime() - 60_000));
    if (found) {
      console.log(`build: release-build run ${found.databaseId} for ${base.slice(0, 7)}; waiting`);
      spawnSync("gh", ["run", "watch", String(found.databaseId), "--exit-status", "--interval", "15"], { stdio: "inherit" });
      const done = buildRuns(base).find((r) => r.databaseId === found.databaseId);
      if (done?.conclusion !== "success") fail(`release-build run ${found.databaseId} did not pass`);
      return String(found.databaseId);
    }
    await new Promise((r) => setTimeout(r, 5000));
  }
  return fail(`no release-build run for ${base.slice(0, 7)} appeared: did main move? Re-run the cut`);
}

/** The binary `run` built for `target`, in `assets`, checked against its .sha256. */
function download(runId, target, work, assets) {
  const dir = path.join(work, target);
  gh("run", "download", runId, "--name", `tidemark-${target}`, "--dir", dir);
  const asset = `tidemark-${target}`;
  const want = readFileSync(path.join(dir, `${asset}.sha256`), "utf8").split(/\s+/)[0];
  copyFileSync(path.join(dir, asset), path.join(assets, asset));
  const got = sha256sums(assets).split("\n").find((l) => l.endsWith(`  ${asset}`))?.split(" ")[0];
  if (got !== want) fail(`${asset}: the run says ${want}, the download is ${got}`);
}

/** aarch64-apple-darwin built here, from `base`'s tree (not the working tree). */
function buildMac(base, work, assets) {
  if (process.platform !== "darwin" || process.arch !== "arm64") fail("--local-mac needs an Apple silicon Mac");
  const src = path.join(work, "src");
  mkdirSync(src);
  const archive = spawnSync("git", ["archive", base], { maxBuffer: 1 << 30 });
  if (archive.status !== 0) fail("git archive failed");
  run("tar", ["-x", "-C", src], { input: archive.stdout });
  console.log(`build: ${MAC} here, from ${base.slice(0, 7)}`);
  const target = path.join(work, "target");
  const built = spawnSync("cargo", ["build", "--locked", "--release", "--manifest-path", path.join(src, "rust/Cargo.toml"), "--target-dir", target], {
    // rustup reads rust-toolchain.toml from the working directory, not the manifest's.
    cwd: path.join(src, "rust"),
    stdio: "inherit",
  });
  if (built.status !== 0) fail(`cargo build for ${MAC} failed`);
  copyFileSync(path.join(target, "release", "tidemark"), path.join(assets, `tidemark-${MAC}`));
}

/** Every asset runs and says it is `version`. */
function checkAssets(assets, version) {
  for (const f of readdirSync(assets)) {
    const target = f.replace(/^tidemark-/, "");
    const here = (target === MAC && process.platform === "darwin") || (target === LINUX && process.platform === "linux");
    if (!here) continue;
    const said = run(path.join(assets, f), ["--version"]);
    if (said !== version) fail(`${f} says ${said}, not ${version}`);
  }
}

/** Step 3: the release commit on top of `base`: action.yml, and only it, changed. */
export function releaseCommit(base, version, sums, work) {
  const yml = releaseActionYml(show(base, "action.yml") + "\n", version, sums);
  const file = path.join(work, "action.yml");
  writeFileSync(file, yml);
  const blob = git("hash-object", "-w", file);
  const env = { ...process.env, GIT_INDEX_FILE: path.join(work, "index") };
  run("git", ["read-tree", base], { env });
  run("git", ["update-index", "--cacheinfo", `100644,${blob},action.yml`], { env });
  const tree = run("git", ["write-tree"], { env });
  const commit = git("commit-tree", tree, "-p", base, "-m", `release: v${version}\n\nThe binaries' SHA-256 in action.yml (#72).`);
  const changed = git("diff", "--name-only", base, commit);
  if (changed !== "action.yml") fail(`the release commit changes ${changed || "nothing"}, not only action.yml`);
  return commit;
}

/** Step 4: a person types the version, then the tag and the release are written. */
async function publish(version, commit, notesFile, assets) {
  const rl = createInterface({ input: process.stdin, output: process.stdout });
  const typed = await rl.question(`Tag v${version} at ${commit.slice(0, 7)}, push the tag and publish? Type ${version}: `);
  rl.close();
  if (typed.trim() !== version) fail("not confirmed; nothing was tagged");
  const tag = `v${version}`;
  git("tag", "-a", tag, "-m", `Tidemark ${tag}`, commit);
  git("push", "origin", `refs/tags/${tag}`);
  const files = readdirSync(assets).map((f) => path.join(assets, f));
  gh("release", "create", tag, "--verify-tag", "--title", `Tidemark ${tag}`, "--notes-file", notesFile, ...files);
  console.log(`released ${tag}: ${gh("release", "view", tag, "--json", "url", "-q", ".url")}`);
}

async function main() {
  const { values, positionals } = parseArgs({
    allowPositionals: true,
    options: { "dry-run": { type: "boolean" }, run: { type: "string" }, "local-mac": { type: "boolean" } },
  });
  const version = positionals[0]?.replace(/^v/, "");
  if (!version || !/^\d+\.\d+\.\d+$/.test(version) || positionals.length > 1) fail("usage: release-cut.mjs X.Y.Z [--dry-run] [--run <id>] [--local-mac]");
  const { base, notes } = gate(version);
  const work = mkdtempSync(path.join(tmpdir(), `tidemark-release-${version}-`));
  const assets = path.join(work, "assets");
  mkdirSync(assets);
  download(await buildRun(base, values.run), LINUX, work, assets);
  if (values["local-mac"]) buildMac(base, work, assets);
  checkAssets(assets, version);
  const sums = sha256sums(assets);
  writeFileSync(path.join(assets, "SHA256SUMS"), sums);
  const notesFile = path.join(work, "notes.md");
  writeFileSync(notesFile, notes);
  const commit = releaseCommit(base, version, sums, work);
  console.log(`commit: ${commit} on ${base.slice(0, 7)}\n\n${sums}\nassets and notes: ${work}`);
  if (values["dry-run"]) return console.log("dry run: nothing tagged, pushed or published");
  await publish(version, commit, notesFile, assets);
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  main().catch((e) => {
    console.error(`release-cut: ${e.message}`);
    process.exit(1);
  });
}
