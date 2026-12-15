#!/usr/bin/env node
// The release command (#72, #128, ADR-0008): a candidate is built and tried,
// and the release ships that candidate's binaries.
//
//   node scripts/release-cut.mjs X.Y.Z-rc.K             # build, tag and pre-release a candidate
//   node scripts/release-cut.mjs X.Y.Z-rc.K --run <id>  # use the build that release-build run made, of its commit
//   node scripts/release-cut.mjs X.Y.Z                  # release the newest candidate; builds nothing
//   … --dry-run                                         # everything up to the tag; tags and publishes nothing
//
// A release is a person's: it asks for the version to be typed, and
// .claude/hooks/no-releases.mjs stops an agent.
//
// 1. Gates a commit of main, reading only: rust/Cargo.toml says X.Y.Z, the
//    changelog has its section and nothing under Unreleased, action.yml names no
//    release yet, and ci.yml passed on it (waited for while it runs).
// 2. A candidate takes the binaries from release-build.yml (GitHub-hosted
//    runners, one per platform), each refused unless its SHA-256 is the one the
//    run wrote. A release takes them from its newest candidate, each refused
//    unless its SHA-256 is the one committed at the candidate's tag. One that can
//    run here must say it is X.Y.Z. Nothing is built on the person's machine (#3, #7).
// 3. Makes ONE commit on top of the gated commit with git plumbing (no checkout,
//    no branch): action.yml's TIDEMARK_VERSION and TIDEMARK_SHA256 filled, nothing
//    else. main does not change; the tag is the only name the commit has.
// 4. Tags it (annotated), pushes only the tag, then publishes: the changelog
//    section as notes, the binaries and SHA256SUMS. A candidate is a pre-release.
import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { mkdirSync, mkdtempSync, readFileSync, readdirSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import { createInterface } from "node:readline/promises";
import { pathToFileURL } from "node:url";
import { parseArgs } from "node:util";

import { awaitBuild, candidateRefusal, committedSums, parseName, tagsOf } from "./release-candidate.mjs";

// What release-build.yml attaches to the draft (#125, #3), in its order.
export const TARGETS = ["aarch64-unknown-linux-gnu", "x86_64-unknown-linux-gnu", "aarch64-apple-darwin", "x86_64-pc-windows-msvc"];
/** The release asset of `target`: Windows runs only a file named .exe (#45). */
export const assetOf = (target) => `tidemark-${target}${target.includes("-windows-") ? ".exe" : ""}`;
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

/** Step 1: everything that must hold of `base`, a commit of main, before `version` is cut from it; its notes. */
function gate(version, base) {
  const at = base.slice(0, 7);
  if (spawnSync("git", ["merge-base", "--is-ancestor", base, "origin/main"]).status !== 0) fail(`${at} is not on main`);
  const cargo = cargoVersion(show(base, "rust/Cargo.toml"));
  if (cargo !== version) fail(`rust/Cargo.toml at ${at} says ${cargo}, not ${version}`);
  const changelog = show(base, "CHANGELOG.md");
  const notes = changelogSection(changelog, version);
  if (!notes) fail(`CHANGELOG.md at ${at} has no "## [${version}]" section`);
  if (changelogSection(changelog, "Unreleased")) fail(`CHANGELOG.md at ${at} has entries under Unreleased that ${version} would ship: move them to its section`);
  releaseActionYml(show(base, "action.yml"), version, `${"0".repeat(64)}  tidemark-check\n`);
  awaitCi(base, {
    list: () => JSON.parse(gh("run", "list", "--workflow", "ci.yml", "--commit", base, "--event", "push", "--json", "databaseId,status,conclusion")),
    // The exit status is not trusted: the run's conclusion is read again after.
    watch: (id) => spawnSync("gh", ["run", "watch", String(id), "--interval", "15"], { stdio: "inherit" }),
  });
  console.log(`gate: ${at} on main is ${version}, its CI passed`);
  return notes;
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

const pause = (ms) => new Promise((r) => setTimeout(r, ms));

/** The commit of main that release-build run `id` built. */
function builtCommit(repo, id) {
  if (!/^\d+$/.test(id)) fail(`--run takes a run's number, not ${id}`);
  const run = JSON.parse(gh("api", `repos/${repo}/actions/runs/${id}`));
  if (run.path !== ".github/workflows/release-build.yml" || run.head_branch !== "main") fail(`run ${id} is ${run.path} on ${run.head_branch}, not release-build on main`);
  return run.head_sha;
}

/** Step 2 of a candidate: a release-build run of `base`, main's tip, dispatched. */
async function dispatchBuild(base) {
  const started = new Date();
  gh("workflow", "run", "release-build.yml", "--ref", "main");
  for (let i = 0; i < 60; i++) {
    const runs = JSON.parse(gh("run", "list", "--workflow", "release-build.yml", "--commit", base, "--json", "databaseId,createdAt"));
    const found = runs.find((r) => new Date(r.createdAt) >= new Date(started.getTime() - 60_000));
    if (found) return String(found.databaseId);
    await pause(5000);
  }
  return fail(`no release-build run for ${base.slice(0, 7)} appeared: did main move? Re-run the cut`);
}

/** Waits for run `id`; a job that got no runner is asked for again. */
async function built(id) {
  console.log(`build: waiting for release-build run ${id}. If this stops, pass --run ${id} to take it up again`);
  await awaitBuild(id, {
    view: () => JSON.parse(gh("run", "view", id, "--json", "status,conclusion,attempt,jobs")),
    watch: () => spawnSync("gh", ["run", "watch", id, "--interval", "15"], { stdio: "inherit" }),
    rerun: (names) => {
      console.log(`build: no runner came for ${names.join(", ")}; asking again`);
      gh("run", "rerun", id, "--failed");
    },
    pause: () => pause(5000),
  });
  return id;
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

/** Download every binary of `release` into `dir`, each refused unless its SHA-256 is the one `shaOf` gives for it. */
function download(repo, release, dir, shaOf) {
  for (const asset of TARGETS.map(assetOf)) {
    const meta = release.assets.find((a) => a.name === asset) ?? fail(`release ${release.id} has no ${asset}`);
    const bytes = spawnSync("gh", ["api", "-H", "Accept: application/octet-stream", `repos/${repo}/releases/assets/${meta.id}`], { maxBuffer: 1 << 28 });
    if (bytes.status !== 0) fail(`downloading ${asset} failed:\n${bytes.stderr}`);
    writeFileSync(path.join(dir, asset), bytes.stdout, { mode: 0o755 });
    const want = shaOf(asset);
    const got = createHash("sha256").update(bytes.stdout).digest("hex");
    if (!want || got !== want) fail(`${asset}: its SHA-256 should be ${want}, the download is ${got}`);
    console.log(`binary: ${asset} from release ${release.id}, ${got}`);
  }
}

/** Whether the binary for `target` runs on this `platform` and `arch` (node's names). */
export function runsHere(target, platform, arch) {
  const os = { darwin: "apple-darwin", linux: "unknown-linux-gnu", win32: "pc-windows-msvc" }[platform];
  const cpu = { arm64: "aarch64", x64: "x86_64" }[arch];
  return Boolean(os && cpu) && target === `${cpu}-${os}`;
}

/** Every asset that can run here runs and says it is `version`. */
function checkAssets(assets, version) {
  for (const f of readdirSync(assets)) {
    if (!runsHere(f.replace(/^tidemark-/, "").replace(/\.exe$/, ""), process.platform, process.arch)) continue;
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

/** A release is a person's: they type its version. */
async function confirm(version, commit) {
  const rl = createInterface({ input: process.stdin, output: process.stdout });
  const typed = await rl.question(`Tag v${version} at ${commit.slice(0, 7)}, push the tag and publish? Type ${version}: `);
  rl.close();
  if (typed.trim() !== version) fail("not confirmed; nothing was tagged");
}

/** Step 4: the tag, then the draft `draftId` (a new one without it) gets what it lacks of `assets` and is published. */
function publish({ repo, name, commit, notesFile, assets, draftId, prerelease }) {
  const tag = `v${name}`;
  git("tag", "-a", tag, "-m", `Tidemark ${tag}`, commit);
  git("push", "origin", `refs/tags/${tag}`);
  // The tag exists before the draft is published, so GitHub makes none of its own.
  const pushed = git("ls-remote", "origin", `refs/tags/${tag}^{}`).split(/\s+/)[0];
  if (pushed !== commit) fail(`origin's ${tag} is ${pushed}, not ${commit}; the draft is left unpublished`);
  const draft = draftId ?? JSON.parse(gh("api", "-X", "POST", `repos/${repo}/releases`, "-f", `tag_name=${tag}`, "-F", "draft=true")).id;
  const held = JSON.parse(gh("api", `repos/${repo}/releases/${draft}`)).assets.map((a) => a.name);
  for (const f of readdirSync(assets).filter((f) => !held.includes(f))) {
    const url = `https://uploads.github.com/repos/${repo}/releases/${draft}/assets?name=${f}`;
    gh("api", "-X", "POST", "-H", "Content-Type: application/octet-stream", url, "--input", path.join(assets, f));
  }
  gh("api", "-X", "PATCH", `repos/${repo}/releases/${draft}`, "-f", `tag_name=${tag}`, "-f", `name=Tidemark ${tag}`,
    "-F", `body=@${notesFile}`, "-F", "draft=false", "-F", `prerelease=${prerelease}`, "-f", `make_latest=${!prerelease}`);
  console.log(`${prerelease ? "candidate" : "released"} ${tag}: ${gh("release", "view", tag, "--json", "url", "-q", ".url")}`);
}

/** Steps 1 and 2 of candidate `cut`: main's tip built, or the commit run `id` built. */
async function candidate(cut, tags, repo, id, assets) {
  const refusal = candidateRefusal(cut, tags);
  if (refusal) fail(refusal);
  const base = id ? builtCommit(repo, id) : git("rev-parse", "origin/main");
  const notes = gate(cut.version, base);
  const runId = await built(id ?? (await dispatchBuild(base)));
  const releases = JSON.parse(gh("api", "--paginate", "--slurp", `repos/${repo}/releases?per_page=100`)).flat();
  // release-build names its draft for the version; publishing renames it to the candidate's tag.
  const draft = draftOf(releases, `v${cut.version}`, runId, base);
  download(repo, draft, assets, (asset) => draftSha(draft.body, asset));
  return { base, draftId: draft.id, notes: `Release candidate ${cut.rc} of ${cut.version}, to be tried before it is released.\n\n${notes}` };
}

/** Steps 1 and 2 of release `version`: its newest candidate, as it was published. */
function fromCandidate(version, tags, repo, assets) {
  if (tags.released) fail(`v${version} is already released`);
  const newest = tags.candidates.at(-1) ?? fail(`${version} has no candidate: cut ${version}-rc.1 and try it first`);
  const tag = `v${version}-rc.${newest.rc}`;
  const base = git("rev-parse", `${newest.commit}^`);
  const changed = git("diff", "--name-only", base, newest.commit);
  if (changed !== "action.yml") fail(`${tag} changes ${changed || "nothing"}, not only action.yml`);
  const notes = gate(version, base);
  const release = JSON.parse(gh("api", `repos/${repo}/releases/tags/${tag}`));
  if (!release.prerelease) fail(`${tag} is not a published pre-release`);
  const sums = committedSums(show(newest.commit, "action.yml"));
  download(repo, release, assets, (asset) => sums.find((l) => l.endsWith(`  ${asset}`))?.split(" ")[0]);
  const later = git("rev-list", "--count", "--first-parent", `${base}..origin/main`);
  console.log(`candidate: ${version} ships ${tag}, ${release.html_url}`);
  if (later !== "0") console.log(`candidate: ${later} later merge(s) on main are NOT in it`);
  return { base, notes };
}

async function main() {
  const { values, positionals } = parseArgs({
    allowPositionals: true,
    options: { "dry-run": { type: "boolean" }, run: { type: "string" } },
  });
  const cut = positionals.length === 1 ? parseName(positionals[0]) : null;
  if (!cut || (values.run && !cut.rc)) fail("usage: release-cut.mjs X.Y.Z-rc.K [--dry-run] [--run <id>] | X.Y.Z [--dry-run]");
  const { name, version, rc } = cut;
  git("fetch", "--quiet", "origin", "main", "--tags");
  const tags = tagsOf(git("ls-remote", "--tags", "origin", `refs/tags/v${version}*`), version);
  const work = mkdtempSync(path.join(tmpdir(), `tidemark-release-${name}-`));
  const assets = path.join(work, "assets");
  mkdirSync(assets);
  const repo = gh("repo", "view", "--json", "nameWithOwner", "-q", ".nameWithOwner");
  const { base, notes, draftId } = rc ? await candidate(cut, tags, repo, values.run, assets) : fromCandidate(version, tags, repo, assets);
  checkAssets(assets, version);
  const sums = sha256sums(assets);
  writeFileSync(path.join(assets, "SHA256SUMS"), sums);
  const notesFile = path.join(work, "notes.md");
  writeFileSync(notesFile, notes);
  const commit = releaseCommit(base, name, sums, work);
  console.log(`commit: ${commit} on ${base.slice(0, 7)}\n\n${sums}\nassets and notes: ${work}`);
  if (values["dry-run"]) return console.log("dry run: nothing tagged, pushed or published");
  if (!rc) await confirm(version, commit);
  publish({ repo, name, commit, notesFile, assets, draftId, prerelease: Boolean(rc) });
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  main().catch((e) => {
    console.error(`release-cut: ${e.message}`);
    process.exit(1);
  });
}
