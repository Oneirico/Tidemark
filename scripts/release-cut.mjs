#!/usr/bin/env node
// The release command (#72). A person runs it; an agent never does
// (.claude/hooks/no-releases.mjs).
//
//   node scripts/release-cut.mjs X.Y.Z               # gate, build, commit, tag, release
//   node scripts/release-cut.mjs X.Y.Z --dry-run     # everything up to the tag; writes nothing
//   node scripts/release-cut.mjs X.Y.Z --run <id>    # use the draft that release-build run wrote
//   node scripts/release-cut.mjs X.Y.Z --local-mac   # also build aarch64-apple-darwin here
//
// 1. Gates origin/main, reading only: rust/Cargo.toml says X.Y.Z, the changelog
//    has its section, action.yml names no release yet, no tag vX.Y.Z exists, and
//    ci.yml passed on that commit (waited for while it runs).
// 2. Builds: dispatches release-build.yml (the self-hosted runners) for that commit, waits, and
//    downloads the Linux binaries it attached to the draft release of vX.Y.Z,
//    each refused unless its SHA-256 matches the one the run wrote; one that
//    can run here must say it is X.Y.Z.
// 3. Makes ONE commit on top of origin/main with git plumbing (no checkout, no
//    branch): action.yml's TIDEMARK_VERSION and TIDEMARK_SHA256 filled, nothing
//    else. main does not change; the tag is the only name the commit has.
// 4. Tags it (annotated), pushes only the tag, then publishes the draft: the
//    changelog section as notes, the other binaries and SHA256SUMS added.
import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { copyFileSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import { createInterface } from "node:readline/promises";
import { pathToFileURL } from "node:url";
import { parseArgs } from "node:util";

// What release-build.yml attaches to the draft (#125), in its order.
export const LINUX = ["aarch64-unknown-linux-gnu", "x86_64-unknown-linux-gnu"];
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
  awaitCi(base, {
    list: () => JSON.parse(gh("run", "list", "--workflow", "ci.yml", "--commit", base, "--event", "push", "--json", "databaseId,status,conclusion")),
    // The exit status is not trusted: the run's conclusion is read again after.
    watch: (id) => spawnSync("gh", ["run", "watch", String(id), "--interval", "15"], { stdio: "inherit" }),
  });
  console.log(`gate: origin/main ${base.slice(0, 7)} is ${version}, its CI passed`);
  return { base, notes };
}

/**
 * ci.yml's push runs on `base` (`list`, newest first, as `gh run list` gives them) must have passed. A run
 * still going is waited for (`watch`) and then judged; the merge commit's CI is usually still running when
 * the cut starts. A failed run, or none, refuses at once.
 */
export function awaitCi(base, { list, watch }) {
  const at = base.slice(0, 7);
  let watched = null;
  for (;;) {
    const runs = list();
    if (runs.some((r) => r.conclusion === "success")) return;
    const going = runs.find((r) => r.status !== "completed");
    if (!going) {
      if (!runs.length) fail(`ci.yml has no run on ${at} (a push to main)`);
      fail(`ci.yml has not passed on ${at}: run ${runs[0].databaseId} is ${runs[0].conclusion}`);
    }
    // A run that watch returned from yet is not completed: gh failed, not the run. Refuse rather than spin.
    if (going.databaseId === watched) fail(`ci.yml run ${watched} on ${at} is still ${going.status} after watching it`);
    console.log(`gate: ci.yml run ${going.databaseId} on ${at} is ${going.status}; waiting for it`);
    watched = going.databaseId;
    watch(watched);
  }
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

/** The draft release of `tag` that release-build run `runId` wrote for `base`, as its body says. */
export function draftOf(releases, tag, runId, base) {
  const mine = releases.filter((r) => r.tag_name === tag);
  if (mine.some((r) => !r.draft)) fail(`${tag} is already released`);
  const draft = mine.find((r) => (r.body ?? "").replace(/\r\n/g, "\n").startsWith(`release-build run ${runId} from ${base}\n`));
  return draft ?? fail(`no draft release of ${tag} from release-build run ${runId} on ${base.slice(0, 7)}`);
}

/** The SHA-256 a draft's body names for `asset`; null if it names none. */
export function draftSha(body, asset) {
  const lines = (body ?? "").split(/\r?\n/).map((l) => /^([0-9a-f]{64}) {2}(\S+)$/.exec(l));
  return lines.find((m) => m?.[2] === asset)?.[1] ?? null;
}

/** The Linux binaries from the draft run `runId` attached, each checked against the SHA-256 it wrote; the draft's id. */
function fromDraft(repo, version, base, runId, assets) {
  const releases = JSON.parse(gh("api", "--paginate", "--slurp", `repos/${repo}/releases?per_page=100`)).flat();
  const draft = draftOf(releases, `v${version}`, runId, base);
  for (const asset of LINUX.map((t) => `tidemark-${t}`)) {
    const meta = draft.assets.find((a) => a.name === asset) ?? fail(`the draft has no ${asset}`);
    const bytes = spawnSync("gh", ["api", "-H", "Accept: application/octet-stream", `repos/${repo}/releases/assets/${meta.id}`], { maxBuffer: 1 << 28 });
    if (bytes.status !== 0) fail(`downloading ${asset} failed:\n${bytes.stderr}`);
    writeFileSync(path.join(assets, asset), bytes.stdout, { mode: 0o755 });
    const want = draftSha(draft.body, asset);
    const got = sha256sums(assets).split("\n").find((l) => l.endsWith(`  ${asset}`))?.split(" ")[0];
    if (!want || got !== want) fail(`${asset}: the draft says ${want}, the download is ${got}`);
    console.log(`build: ${asset} from draft release ${draft.id}, ${got}`);
  }
  return draft.id;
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

/** Whether the binary for `target` runs on this `platform` and `arch` (node's names). */
export function runsHere(target, platform, arch) {
  const os = { darwin: "apple-darwin", linux: "unknown-linux-gnu" }[platform];
  const cpu = { arm64: "aarch64", x64: "x86_64" }[arch];
  return Boolean(os && cpu) && target === `${cpu}-${os}`;
}

/** Every asset that can run here runs and says it is `version`. */
function checkAssets(assets, version) {
  for (const f of readdirSync(assets)) {
    if (!runsHere(f.replace(/^tidemark-/, ""), process.platform, process.arch)) continue;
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

/** Step 4: a person types the version; then the tag, and the draft is published as the release. */
async function publish({ repo, version, commit, notesFile, assets, draftId }) {
  const rl = createInterface({ input: process.stdin, output: process.stdout });
  const typed = await rl.question(`Tag v${version} at ${commit.slice(0, 7)}, push the tag and publish? Type ${version}: `);
  rl.close();
  if (typed.trim() !== version) fail("not confirmed; nothing was tagged");
  const tag = `v${version}`;
  git("tag", "-a", tag, "-m", `Tidemark ${tag}`, commit);
  git("push", "origin", `refs/tags/${tag}`);
  // The tag exists before the draft is published, so GitHub makes none of its own.
  const pushed = git("ls-remote", "origin", `refs/tags/${tag}^{}`).split(/\s+/)[0];
  if (pushed !== commit) fail(`origin's ${tag} is ${pushed}, not ${commit}; the draft is left unpublished`);
  // The draft holds the Linux binaries already; the rest are added.
  for (const f of readdirSync(assets).filter((f) => !LINUX.some((t) => f === `tidemark-${t}`))) {
    const url = `https://uploads.github.com/repos/${repo}/releases/${draftId}/assets?name=${f}`;
    gh("api", "-X", "POST", "-H", "Content-Type: application/octet-stream", url, "--input", path.join(assets, f));
  }
  gh("api", "-X", "PATCH", `repos/${repo}/releases/${draftId}`, "-f", `tag_name=${tag}`, "-f", `name=Tidemark ${tag}`,
    "-F", `body=@${notesFile}`, "-F", "draft=false", "-f", "make_latest=true");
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
  const repo = gh("repo", "view", "--json", "nameWithOwner", "-q", ".nameWithOwner");
  const draftId = fromDraft(repo, version, base, await buildRun(base, values.run), assets);
  if (values["local-mac"]) buildMac(base, work, assets);
  checkAssets(assets, version);
  const sums = sha256sums(assets);
  writeFileSync(path.join(assets, "SHA256SUMS"), sums);
  const notesFile = path.join(work, "notes.md");
  writeFileSync(notesFile, notes);
  const commit = releaseCommit(base, version, sums, work);
  console.log(`commit: ${commit} on ${base.slice(0, 7)}\n\n${sums}\nassets and notes: ${work}`);
  if (values["dry-run"]) return console.log("dry run: nothing tagged, pushed or published");
  await publish({ repo, version, commit, notesFile, assets, draftId });
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  main().catch((e) => {
    console.error(`release-cut: ${e.message}`);
    process.exit(1);
  });
}
