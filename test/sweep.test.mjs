// The fleet sweep (#28): read-only or not at all, one JSON per repository,
// each scanned by the Tidemark binary (ADR-0003 §2.3). GitHub is faked at the
// fetch seam and the binary by a script that does what each test's clone asks;
// nothing here reaches the network or needs a Rust build.
import { test, after } from "node:test";
import assert from "node:assert/strict";
import { generateKeyPairSync, createVerify } from "node:crypto";
import { spawnSync } from "node:child_process";
import { mkdirSync, writeFileSync, readFileSync, readdirSync, mkdtempSync, rmSync, chmodSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { sweep, SweepRefused } from "../src/sweep/sweep.mjs";
import { appJwt } from "../src/sweep/github.mjs";
import { excess } from "../src/sweep/permissions.mjs";
import { shallowClone } from "../src/sweep/clone.mjs";
import { childEnv, locate } from "../src/sweep/binary.mjs";

const { privateKey, publicKey } = generateKeyPairSync("rsa", { modulusLength: 2048,
  privateKeyEncoding: { type: "pkcs8", format: "pem" }, publicKeyEncoding: { type: "spki", format: "pem" } });
const TOKEN = "ghs_not-a-real-token-0000";
const READ = { contents: "read", metadata: "read" };
const MAIN = fileURLToPath(new URL("../src/sweep/main.mjs", import.meta.url));
const SWEEP_DIR = fileURLToPath(new URL("../src/sweep/", import.meta.url));

const made = [];
after(() => { for (const d of made) rmSync(d, { recursive: true, force: true }); });
const tmp = (prefix = "tidemark-test-") => { const d = mkdtempSync(join(tmpdir(), prefix)); made.push(d); return d; };

// The fake binary: `--version` prints one, `report` does what the clone's
// fake.json says — exit with a code, sleep, print a report, or echo its env.
const BIN_DIR = tmp("tidemark-bin-");
const FAKE = join(BIN_DIR, "fake.mjs");
writeFileSync(FAKE, `import { readFileSync } from "node:fs";
const [cmd, ...rest] = process.argv.slice(2);
if (cmd === "--version") { console.log("9.9.9-fake"); process.exit(0); }
const root = rest[rest.indexOf("--root") + 1];
const how = JSON.parse(readFileSync(root + "/fake.json", "utf8"));
if (how.sleep) await new Promise((r) => setTimeout(r, how.sleep));
if (how.stderr) process.stderr.write(how.stderr);
if (how.stdout !== undefined) process.stdout.write(how.stdout);
else process.stdout.write(JSON.stringify({ tool: "tidemark", root, files: 2, totals: { high: 1, medium: 0, low: 0, new: how.exit ?? 0 },
  findings: [], ...(how.report ?? {}), ...(how.echoEnv ? { env: process.env } : {}) }));
process.exit(how.exit ?? 0);
`);
const script = (name, body) => {
  const p = join(BIN_DIR, name);
  writeFileSync(p, `#!/bin/sh\n${body}\n`);
  chmodSync(p, 0o755);
  return p;
};
const BIN = script("tidemark", `exec "${process.execPath}" "${FAKE}" "$@"`);
const BROKEN = script("broken", "echo 'cannot start' >&2\nexit 3");
const TIDEMARK = { path: BIN, version: "9.9.9-fake" };

const ghRepo = (name, extra = {}) => ({ name, full_name: `acme/${name}`, default_branch: "main", clone_url: `https://git.invalid/acme/${name}.git`, archived: false, ...extra });

function fakeGitHub({ installation = READ, minted = READ, repos = [] } = {}) {
  const calls = [];
  const reply = (status, body) => ({ ok: status < 300, status, json: async () => body, text: async () => JSON.stringify(body) });
  const fetchImpl = async (url, init) => {
    const path = url.replace("https://api.invalid", "");
    calls.push({ method: init.method, path, auth: init.headers.authorization, body: init.body && JSON.parse(init.body) });
    if (path === "/orgs/acme/installation") return reply(200, { id: 7, permissions: installation });
    if (path === "/app/installations/7/access_tokens") return reply(201, { token: TOKEN, permissions: minted });
    if (path.startsWith("/installation/repositories")) return reply(200, { total_count: repos.length, repositories: repos });
    if (path === "/installation/token") return reply(204, null);
    return reply(404, { message: "Not Found" });
  };
  return { calls, fetchImpl };
}

const TREES = {
  adopted: { ".tidemark/config.json": {}, "fake.json": { exit: 1 } },
  plain: { "fake.json": {} },
  waiving: { "fake.json": { report: { waived: 4, rules: {
    "size/lines": { findings: 9, waived: 1, waiverRate: 0.1 },
    "complexity/parameters": { findings: 1, waived: 3, waiverRate: 0.75 },
    "secrets/token": { findings: 2, waived: 0, waiverRate: 0 } } } } },
  broken: { "fake.json": { exit: 2, stderr: "tidemark: .tidemark/config.json: unknown field \"chekcs\"", stdout: "" } },
  slow: { "fake.json": { sleep: 120_000 } },
  garbled: { "fake.json": { stdout: "not json" } },
  env: { "fake.json": { echoEnv: true } },
};
function fakeClone(cloned) {
  return (url, dir, token) => {
    const name = url.split("/").pop().replace(/\.git$/, "");
    cloned.push({ name, token });
    if (!TREES[name]) throw new Error(`git clone ${url} failed: not found`);
    for (const [p, c] of Object.entries(TREES[name])) {
      mkdirSync(join(dir, p, ".."), { recursive: true });
      writeFileSync(join(dir, p), typeof c === "string" ? c : JSON.stringify(c));
    }
    return "0123abcd";
  };
}
const opts = (gh, cloned, out, extra = {}) => ({ org: "acme", out, appId: 42, privateKey, apiUrl: "https://api.invalid/",
  tidemark: TIDEMARK, fetchImpl: gh.fetchImpl, clone: fakeClone(cloned), ...extra });
const read = (out, f) => JSON.parse(readFileSync(join(out, f), "utf8"));

test("one JSON per repository, the binary's report in each, an index naming its version; archived ones are skipped (#28)", async () => {
  const gh = fakeGitHub({ repos: [ghRepo("adopted"), ghRepo("plain"), ghRepo("old", { archived: true })] });
  const out = join(tmp(), "out");
  const cloned = [];
  const index = await sweep(opts(gh, cloned, out));
  assert.deepEqual(readdirSync(out).sort(), ["adopted.json", "index.json", "plain.json"]);
  assert.deepEqual(cloned.map((c) => c.name), ["adopted", "plain"]);
  const adopted = read(out, "adopted.json");
  assert.equal(adopted.adopted, true);
  assert.equal(adopted.sha, "0123abcd");
  assert.equal(adopted.exit, 1, "exit 1 is a report: findings above the clone's own mark");
  assert.equal(adopted.report.root, "acme/adopted", "the temporary clone path is not reported");
  assert.equal(adopted.report.files, 2);
  const plain = read(out, "plain.json");
  assert.equal(plain.adopted, false);
  assert.equal(plain.exit, 0);
  assert.deepEqual(index.repositories.map((r) => r.skipped ?? r.repo), ["acme/adopted", "acme/plain", "archived"]);
  assert.deepEqual(index.repositories[0].totals, { high: 1, medium: 0, low: 0, new: 1 });
  assert.equal(index.version, "9.9.9-fake");
  assert.deepEqual(read(out, "index.json"), index);
  assert.deepEqual(index.permissions, READ);
});

test("each repository's waivers are rolled up: how many, and the rules waived past 10 % (#97)", async () => {
  const gh = fakeGitHub({ repos: [ghRepo("waiving"), ghRepo("plain")] });
  const index = await sweep(opts(gh, [], join(tmp(), "out")));
  const [waiving, plain] = index.repositories;
  assert.equal(waiving.waived, 4);
  // 0.1 is the limit itself, not past it: the nearest false positive.
  assert.deepEqual(waiving.overWaived, ["complexity/parameters"]);
  assert.equal(plain.waived, 0, "a report without waivers rolls up as none");
  assert.deepEqual(plain.overWaived, []);
});

test("the token is cut down to read-only, used for clones, revoked, and written nowhere (#28)", async () => {
  const gh = fakeGitHub({ repos: [ghRepo("plain")] });
  const out = join(tmp(), "out");
  const cloned = [];
  await sweep(opts(gh, cloned, out));
  const mint = gh.calls.find((c) => c.method === "POST");
  assert.deepEqual(mint.body, { permissions: READ });
  assert.equal(cloned[0].token, TOKEN);
  assert.deepEqual(gh.calls.at(-1), { method: "DELETE", path: "/installation/token", auth: `token ${TOKEN}`, body: undefined });
  for (const f of readdirSync(out)) assert.ok(!readFileSync(join(out, f), "utf8").includes(TOKEN), `${f} carries the token`);
});

test("the App's key never reaches the binary; an allowed variable such as PATH does (#61)", async () => {
  const planted = { TIDEMARK_APP_PRIVATE_KEY: privateKey, TIDEMARK_APP_ID: "42", GITHUB_TOKEN: TOKEN, AWS_SECRET_ACCESS_KEY: "s3cret" };
  const saved = Object.fromEntries(Object.keys(planted).map((k) => [k, process.env[k]]));
  Object.assign(process.env, planted);
  try {
    const out = join(tmp(), "out");
    await sweep(opts(fakeGitHub({ repos: [ghRepo("env")] }), [], out));
    const seen = read(out, "env.json").report.env;
    for (const k of Object.keys(planted)) assert.equal(seen[k], undefined, `${k} reached the scan`);
    const all = JSON.stringify(seen);
    assert.ok(!all.includes(TOKEN) && !all.includes("PRIVATE KEY"), "no credential under any name");
    assert.equal(seen.PATH, process.env.PATH);
  } finally {
    for (const [k, v] of Object.entries(saved)) if (v === undefined) delete process.env[k]; else process.env[k] = v;
  }
  assert.deepEqual(childEnv({ PATH: "/bin", HOME: "/home/x", TIDEMARK_APP_PRIVATE_KEY: "k", LANG: "C" }), { PATH: "/bin", LANG: "C" });
});

test("an installation granted anything beyond read refuses before a token or a clone (#28)", async () => {
  for (const installation of [{ ...READ, contents: "write" }, { ...READ, issues: "read" }, { ...READ, actions: "read" }]) {
    const gh = fakeGitHub({ installation, repos: [ghRepo("plain")] });
    const cloned = [];
    await assert.rejects(sweep(opts(gh, cloned, join(tmp(), "out"))), SweepRefused);
    assert.ok(!gh.calls.some((c) => c.method === "POST"), "no token minted");
    assert.equal(cloned.length, 0);
  }
});

test("a minted token wider than asked refuses, and is still revoked (#28)", async () => {
  const gh = fakeGitHub({ minted: { ...READ, pull_requests: "write" }, repos: [ghRepo("plain")] });
  const cloned = [];
  await assert.rejects(sweep(opts(gh, cloned, join(tmp(), "out"))), /pull_requests: write/);
  assert.equal(cloned.length, 0);
  assert.equal(gh.calls.at(-1).method, "DELETE");
});

test("a clone that fails, a binary exit 2, a timeout or no JSON is that repository's entry; the rest are swept (#28, #61)", async () => {
  const names = ["missing", "broken", "slow", "garbled", "plain"];
  const gh = fakeGitHub({ repos: [...names, "adopted"].map((n) => ghRepo(n)) });
  const out = join(tmp(), "out");
  const started = Date.now();
  const index = await sweep(opts(gh, [], out, { only: [...names.slice(0, 4), "acme/plain"], timeoutMs: 5000 }));
  assert.ok(Date.now() - started < 60_000, "the slow scan was killed at its timeout");
  assert.deepEqual(index.repositories.map((r) => [r.repo, Boolean(r.error)]),
    [["acme/missing", true], ["acme/broken", true], ["acme/slow", true], ["acme/garbled", true], ["acme/plain", false]]);
  const [missing, broken, slow, garbled] = index.repositories;
  assert.match(missing.error, /not found/);
  assert.match(broken.error, /unknown field "chekcs"/, "the binary's stderr is recorded");
  assert.equal(read(out, "broken.json").error, broken.error);
  assert.match(slow.error, /timed out after 5s/);
  assert.match(garbled.error, /without a JSON report/);
});

test("the binary is --tidemark, else TIDEMARK_BIN, else tidemark on PATH", () => {
  assert.equal(locate(BROKEN, { TIDEMARK_BIN: BIN, PATH: "" }), BROKEN);
  assert.equal(locate(undefined, { TIDEMARK_BIN: BIN, PATH: "" }), BIN);
  assert.equal(locate(undefined, { PATH: `/nonexistent:${BIN_DIR}` }), BIN);
  assert.throws(() => locate(undefined, { PATH: "/nonexistent" }), /no Tidemark binary/);
  assert.throws(() => locate(FAKE, {}), /cannot be run/, "a file that is not executable is not a binary");
});

const CREDS = { TIDEMARK_APP_ID: "42", TIDEMARK_APP_PRIVATE_KEY: "not-a-key", GITHUB_API_URL: "https://api.invalid" };
const runMain = (args, env) => spawnSync(process.execPath, [MAIN, ...args], { env: { PATH: process.env.PATH, ...env }, encoding: "utf8" });

test("no working binary refuses to start, exit 2, before GitHub is asked anything (#61)", () => {
  const missing = runMain(["--org", "acme", "--tidemark", join(BIN_DIR, "absent")], CREDS);
  assert.equal(missing.status, 2);
  assert.match(missing.stderr, /does not exist or cannot be run/);
  const none = spawnSync(process.execPath, [MAIN, "--org", "acme"], { env: { ...CREDS, PATH: "/nonexistent" }, encoding: "utf8" });
  assert.equal(none.status, 2);
  assert.match(none.stderr, /no Tidemark binary/);
  const broken = runMain(["--org", "acme"], { ...CREDS, TIDEMARK_BIN: BROKEN });
  assert.equal(broken.status, 2);
  assert.match(broken.stderr, /--version failed: cannot start/);
  assert.doesNotMatch(broken.stderr, /sweep failed/, "it stopped before any network call");
});

test("sweep without --org or its credentials is a usage error, exit 2 (#28)", () => {
  for (const entry of [[MAIN]]) {
    const env = { PATH: process.env.PATH };
    assert.equal(spawnSync(process.execPath, entry, { env }).status, 2);
    assert.equal(spawnSync(process.execPath, [...entry, "--org", "acme", "--timeout", "0"], { env }).status, 2);
    const r = spawnSync(process.execPath, [...entry, "--org", "acme"], { env, encoding: "utf8" });
    assert.equal(r.status, 2);
    assert.match(r.stderr, /TIDEMARK_APP_ID, TIDEMARK_APP_PRIVATE_KEY, GITHUB_API_URL/);
  }
});

// ADR-0003 step 5 deletes the rest of the JavaScript; the sweep must survive it.
test("src/sweep imports only node: built-ins and its own files; a relative import within it passes", () => {
  const imports = (src) => [...src.matchAll(/^\s*(?:import|export)[^"'`]*?from\s*["']([^"']+)["']/gm)].map((m) => m[1]);
  const foreign = (spec) => !spec.startsWith("node:") && !/^\.\/[\w.-]+\.mjs$/.test(spec);
  assert.deepEqual(imports(`import { x } from "../engine/run.mjs";\nimport y from "left-pad";`).filter(foreign), ["../engine/run.mjs", "left-pad"]);
  assert.deepEqual(imports(`import { a } from "./github.mjs";\nimport { b } from "node:fs";`).filter(foreign), []);
  for (const f of readdirSync(SWEEP_DIR).filter((n) => n.endsWith(".mjs"))) {
    assert.deepEqual(imports(readFileSync(join(SWEEP_DIR, f), "utf8")).filter(foreign), [], `${f} reaches outside src/sweep`);
  }
});

test("the App JWT is RS256, signed by the App's key, issued by its id, inside GitHub's ten minutes", () => {
  const now = Date.UTC(2026, 9, 11, 12);
  const [h, p, sig] = appJwt(42, privateKey, now).split(".");
  assert.ok(createVerify("RSA-SHA256").update(`${h}.${p}`).verify(publicKey, sig, "base64url"));
  assert.deepEqual(JSON.parse(Buffer.from(h, "base64url")), { alg: "RS256", typ: "JWT" });
  const claims = JSON.parse(Buffer.from(p, "base64url"));
  assert.equal(claims.iss, "42");
  assert.ok(claims.iat < now / 1000 && claims.exp - claims.iat <= 600);
});

test("excess names every permission beyond read-only contents and metadata", () => {
  assert.deepEqual(excess(READ), []);
  assert.deepEqual(excess({ metadata: "read" }), []);
  assert.deepEqual(excess({ contents: "write", secrets: "read", metadata: "read" }), ["contents: write", "secrets: read"]);
});

test("the clone is shallow: one commit of the default branch", () => {
  const src = tmp("tidemark-src-");
  const git = (...a) => spawnSync("git", ["-C", src, "-c", "user.name=t", "-c", "user.email=t@t", ...a], { encoding: "utf8" });
  git("init", "-q", "-b", "main");
  for (const n of [1, 2]) { writeFileSync(join(src, "a.txt"), `${n}\n`); git("add", "."); git("commit", "-qm", `c${n}`); }
  const dest = join(tmp(), "clone");
  const sha = shallowClone(`file://${src}`, dest, TOKEN);
  assert.equal(sha, git("rev-parse", "HEAD").stdout.trim());
  assert.equal(spawnSync("git", ["-C", dest, "rev-list", "--count", "HEAD"], { encoding: "utf8" }).stdout.trim(), "1");
});
