// The fleet sweep (#28): read-only or not at all, one JSON per repository.
// GitHub is faked at the fetch seam; nothing here reaches the network.
import { test } from "node:test";
import assert from "node:assert/strict";
import { generateKeyPairSync, createVerify } from "node:crypto";
import { spawnSync } from "node:child_process";
import { mkdirSync, writeFileSync, readFileSync, readdirSync, mkdtempSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { sweep, SweepRefused } from "../src/sweep/sweep.mjs";
import { appJwt } from "../src/sweep/github.mjs";
import { excess } from "../src/sweep/permissions.mjs";
import { shallowClone } from "../src/sweep/clone.mjs";
import { repo } from "./helpers.mjs";

const { privateKey, publicKey } = generateKeyPairSync("rsa", { modulusLength: 2048,
  privateKeyEncoding: { type: "pkcs8", format: "pem" }, publicKeyEncoding: { type: "spki", format: "pem" } });
const TOKEN = "ghs_not-a-real-token-0000";
const READ = { contents: "read", metadata: "read" };
const BIN = fileURLToPath(new URL("../bin/tidemark.mjs", import.meta.url));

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
  adopted: { ".tidemark/config.json": { checks: { stubs: false } }, "src/a.ts": "// @ts-ignore\nconst a = 1;\n" },
  plain: { "app.py": "try:\n    x()\nexcept Exception:\n    pass\n" },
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
  version: "test", fetchImpl: gh.fetchImpl, clone: fakeClone(cloned), ...extra });

test("one JSON per repository and an index; a repository's own config is honoured; archived ones are skipped (#28)", async () => {
  const gh = fakeGitHub({ repos: [ghRepo("adopted"), ghRepo("plain"), ghRepo("old", { archived: true })] });
  const out = join(repo({}), "out");
  const cloned = [];
  const index = await sweep(opts(gh, cloned, out));
  assert.deepEqual(readdirSync(out).sort(), ["adopted.json", "index.json", "plain.json"]);
  assert.deepEqual(cloned.map((c) => c.name), ["adopted", "plain"]);
  const adopted = JSON.parse(readFileSync(join(out, "adopted.json"), "utf8"));
  assert.equal(adopted.adopted, true);
  assert.equal(adopted.sha, "0123abcd");
  assert.equal(adopted.report.root, "acme/adopted", "the temporary clone path is not reported");
  assert.ok(!adopted.report.findings.some((f) => f.check === "stubs"), "its config switched stubs off");
  assert.ok(adopted.report.findings.some((f) => f.rule === "ts-ignore"));
  const plain = JSON.parse(readFileSync(join(out, "plain.json"), "utf8"));
  assert.equal(plain.adopted, false);
  assert.ok(plain.report.findings.some((f) => f.check === "error-handling"));
  assert.deepEqual(index.repositories.map((r) => r.skipped ?? r.repo), ["acme/adopted", "acme/plain", "archived"]);
  assert.deepEqual(index.permissions, READ);
});

test("the token is cut down to read-only, used for clones, revoked, and written nowhere (#28)", async () => {
  const gh = fakeGitHub({ repos: [ghRepo("plain")] });
  const out = join(repo({}), "out");
  const cloned = [];
  await sweep(opts(gh, cloned, out));
  const mint = gh.calls.find((c) => c.method === "POST");
  assert.deepEqual(mint.body, { permissions: READ });
  assert.equal(cloned[0].token, TOKEN);
  assert.deepEqual(gh.calls.at(-1), { method: "DELETE", path: "/installation/token", auth: `token ${TOKEN}`, body: undefined });
  for (const f of readdirSync(out)) assert.ok(!readFileSync(join(out, f), "utf8").includes(TOKEN), `${f} carries the token`);
});

test("an installation granted anything beyond read refuses before a token or a clone (#28)", async () => {
  for (const installation of [{ ...READ, contents: "write" }, { ...READ, issues: "read" }, { ...READ, actions: "read" }]) {
    const gh = fakeGitHub({ installation, repos: [ghRepo("plain")] });
    const cloned = [];
    await assert.rejects(sweep(opts(gh, cloned, join(repo({}), "out"))), SweepRefused);
    assert.ok(!gh.calls.some((c) => c.method === "POST"), "no token minted");
    assert.equal(cloned.length, 0);
  }
});

test("a minted token wider than asked refuses, and is still revoked (#28)", async () => {
  const gh = fakeGitHub({ minted: { ...READ, pull_requests: "write" }, repos: [ghRepo("plain")] });
  const cloned = [];
  await assert.rejects(sweep(opts(gh, cloned, join(repo({}), "out"))), /pull_requests: write/);
  assert.equal(cloned.length, 0);
  assert.equal(gh.calls.at(-1).method, "DELETE");
});

test("one repository failing is its entry; the rest are swept; --repos narrows (#28)", async () => {
  const gh = fakeGitHub({ repos: [ghRepo("missing"), ghRepo("plain"), ghRepo("adopted")] });
  const out = join(repo({}), "out");
  const index = await sweep(opts(gh, [], out, { only: ["missing", "acme/plain"] }));
  assert.deepEqual(index.repositories.map((r) => [r.repo, Boolean(r.error)]), [["acme/missing", true], ["acme/plain", false]]);
  assert.match(index.repositories[0].error, /not found/);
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
  const src = mkdtempSync(join(tmpdir(), "tidemark-src-"));
  const git = (...a) => spawnSync("git", ["-C", src, "-c", "user.name=t", "-c", "user.email=t@t", ...a], { encoding: "utf8" });
  git("init", "-q", "-b", "main");
  for (const n of [1, 2]) { writeFileSync(join(src, "a.txt"), `${n}\n`); git("add", "."); git("commit", "-qm", `c${n}`); }
  const dest = join(repo({}), "clone");
  const sha = shallowClone(`file://${src}`, dest, TOKEN);
  assert.equal(sha, git("rev-parse", "HEAD").stdout.trim());
  assert.equal(spawnSync("git", ["-C", dest, "rev-list", "--count", "HEAD"], { encoding: "utf8" }).stdout.trim(), "1");
});

test("sweep without --org or its credentials is a usage error, exit 2 (#28)", () => {
  const env = { PATH: process.env.PATH };
  assert.equal(spawnSync(process.execPath, [BIN, "sweep"], { env }).status, 2);
  const r = spawnSync(process.execPath, [BIN, "sweep", "--org", "acme"], { env, encoding: "utf8" });
  assert.equal(r.status, 2);
  assert.match(r.stderr, /TIDEMARK_APP_ID, TIDEMARK_APP_PRIVATE_KEY, GITHUB_API_URL/);
});
