// The Action's registry step (#86), against answers recorded from the live
// registries (test/fixtures/registries/answers.json). A URL with no recorded
// answer fails the test: nothing here reaches the network.
import { test, after } from "node:test";
import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { ask, getter, goEscape, sarif } from "../src/registries/registries.mjs";
import { goPrivate, privateSources } from "../src/registries/private.mjs";

const FIXTURES = fileURLToPath(new URL("./fixtures/registries/", import.meta.url));
const ANSWERS = JSON.parse(readFileSync(join(FIXTURES, "answers.json"), "utf8"));
const MAIN = fileURLToPath(new URL("../src/registries/main.mjs", import.meta.url));
const NOW = Date.parse("2026-12-13T00:00:00Z");

const made = [];
after(() => { for (const d of made) rmSync(d, { recursive: true, force: true }); });

/** A fetch that replays the recordings, and records what was asked. */
function replay(overrides = {}) {
  const asked = [];
  const fetchImpl = async (url, init) => {
    asked.push({ url, headers: init.headers });
    const a = overrides[url] ?? ANSWERS[url];
    if (!a) throw new Error(`no recorded answer for ${url}: the test would reach the network`);
    const body = typeof a.body === "string" ? a.body : JSON.stringify(a.body);
    return new Response(body, { status: a.status });
  };
  return { get: getter(fetchImpl), asked };
}

const dep = (ecosystem, name, manifest = "m") => ({ ecosystem, name, manifest });

test("packages that exist and are years old pass in every ecosystem", async () => {
  const { get, asked } = replay();
  const deps = [dep("npm", "left-pad"), dep("npm", "@types/node"), dep("PyPI", "requests"),
    dep("crates.io", "serde"), dep("Go", "github.com/spf13/cobra"), dep("Go", "github.com/BurntSushi/toml")];
  const { results, warnings } = await ask(deps, { get, now: NOW });
  assert.deepEqual(results, []);
  assert.deepEqual(warnings, []);
  assert.ok(asked.some((a) => a.url === "https://proxy.golang.org/github.com/!burnt!sushi/toml/@v/v0.1.0.info"));
  assert.ok(asked.every((a) => Object.keys(a.headers).sort().join() === "accept,user-agent"), "a name in a URL, and no credential");
});

test("a name no registry has is missing, in every ecosystem", async () => {
  const { get } = replay();
  const deps = [dep("npm", "tidemark-no-such-pkg-zz9", "package.json"), dep("PyPI", "tidemark-no-such-pkg-zz9", "requirements.txt"),
    dep("crates.io", "tidemark-no-such-pkg-zz9", "Cargo.toml"), dep("Go", "github.com/tidemark-no-such/zz9", "go.mod")];
  const { results } = await ask(deps, { get, now: NOW });
  assert.deepEqual(results.map((r) => `${r.rule} ${r.dep.manifest}`),
    ["missing package.json", "missing requirements.txt", "missing Cargo.toml", "missing go.mod"]);
});

test("a first release younger than the threshold is young; one a day past it is not", async () => {
  const created = Date.parse(ANSWERS["https://registry.npmjs.org/left-pad"].body.time.created);
  const { get } = replay();
  const young = await ask([dep("npm", "left-pad")], { get, now: created + 3 * 86_400_000 });
  assert.deepEqual(young.results.map((r) => r.rule), ["young"]);
  assert.match(young.results[0].message, /3 day\(s\) ago \(2014-03-14\)/);
  const old = await ask([dep("npm", "left-pad")], { get, now: created + 31 * 86_400_000, minAgeDays: 30 });
  assert.deepEqual(old.results, []);
});

test("a registry that does not answer warns and finds nothing; an unpublished npm package is missing", async () => {
  const { get } = replay({
    "https://crates.io/api/v1/crates/serde": { status: 503, body: "busy" },
    "https://registry.npmjs.org/gone": { status: 200, body: { name: "gone", versions: {}, time: { unpublished: {} } } },
  });
  const { results, warnings } = await ask([dep("crates.io", "serde"), dep("npm", "gone"), dep("Julia", "Flux")], { get, now: NOW });
  assert.deepEqual(results.map((r) => `${r.rule} ${r.dep.name}`), ["missing gone"]);
  assert.equal(warnings.length, 1);
  assert.match(warnings[0], /crates\.io did not answer for serde: .*HTTP 503/);
});

test("the SARIF is keyed by ecosystem and name, and is what the binary's import test reads", async () => {
  const { get } = replay();
  const { results } = await ask([dep("npm", "tidemark-no-such-pkg-zz9", "web/package.json")], { get, now: NOW });
  const created = Date.parse(ANSWERS["https://registry.npmjs.org/left-pad"].body.time.created);
  const young = await ask([dep("npm", "left-pad", "web/package.json")], { get, now: created + 86_400_000 });
  const got = sarif([...results, ...young.results]);
  const want = JSON.parse(readFileSync(join(FIXTURES, "findings.sarif.json"), "utf8"));
  assert.deepEqual(got, want);
});

test("what comes from a private source is not asked about", () => {
  const root = mkdtempSync(join(tmpdir(), "tidemark-registries-"));
  made.push(root);
  const write = (rel, text) => { mkdirSync(join(root, rel, ".."), { recursive: true }); writeFileSync(join(root, rel), text); };
  write(".npmrc", "@acme:registry=https://npm.pkg.github.com\n");
  write("svc/.npmrc", "registry=https://npm.internal.example\n");
  write("requirements.txt", "--extra-index-url https://pypi.internal.example/simple\nflask\n");
  write("Cargo.toml", "[dependencies]\nours = { version = \"1\", registry = \"internal\" }\nserde = \"1\"\n[dependencies.theirs]\nversion = \"1\"\nregistry = \"internal\"\n");
  write("web/package.json", JSON.stringify({ dependencies: { kit: "workspace:*", fork: "github:me/fork", alias: "npm:other@1", real: "^1.2.0" } }));
  write("py/requirements.txt", "Local_Lib @ file:///src/lib\nflask==3\n");
  write("rust/Cargo.toml", "[dependencies]\nmine_core = { path = \"../core\" }\nfrom-git = { git = \"https://example.com/x\" }\nserde_json = \"1\"\n");
  write("go.mod", "module example.com/app\nrequire example.com/local v0.0.0\nreplace example.com/local => ../local\n");
  const skip = privateSources(root, ["internal-*"], { GOPRIVATE: "github.com/acme/*,*.corp.example" });
  const skipped = (ecosystem, name, manifest) => skip(dep(ecosystem, name, manifest));
  assert.ok(skipped("npm", "@acme/ui", "package.json"));
  assert.ok(!skipped("npm", "@types/node", "package.json"));
  assert.ok(skipped("npm", "left-pad", "svc/package.json"));
  assert.ok(skipped("PyPI", "flask", "requirements.txt"));
  assert.ok(skipped("crates.io", "ours", "Cargo.toml") && skipped("crates.io", "theirs", "Cargo.toml"));
  assert.ok(!skipped("crates.io", "serde", "Cargo.toml"));
  assert.ok(["kit", "fork", "alias"].every((n) => skipped("npm", n, "web/package.json")) && !skipped("npm", "real", "web/package.json"));
  assert.ok(skipped("PyPI", "local-lib", "py/requirements.txt") && !skipped("PyPI", "flask", "py/requirements.txt"));
  assert.ok(skipped("crates.io", "mine-core", "rust/Cargo.toml") && skipped("crates.io", "from-git", "rust/Cargo.toml"));
  assert.ok(!skipped("crates.io", "serde-json", "rust/Cargo.toml"));
  assert.ok(skipped("Go", "github.com/acme/tools", "go.mod") && skipped("Go", "git.corp.example/x", "go.mod"));
  assert.ok(skipped("Go", "example.com/local", "go.mod"));
  assert.ok(!skipped("Go", "github.com/spf13/cobra", "go.mod"));
  assert.ok(skipped("npm", "internal-kit", "package.json"));
  assert.ok(goPrivate(["github.com/acme"], "github.com/acme/x/y") && !goPrivate(["github.com/acme"], "github.com/acmex"));
  assert.equal(goEscape("github.com/BurntSushi/toml"), "github.com/!burnt!sushi/toml");
});

test("main writes an empty SARIF when nothing is new, without asking anyone", () => {
  const dir = mkdtempSync(join(tmpdir(), "tidemark-registries-main-"));
  made.push(dir);
  writeFileSync(join(dir, "report.json"), JSON.stringify({ newDependencies: [] }));
  const out = join(dir, "out.sarif");
  const r = spawnSync(process.execPath, [MAIN, "--report", join(dir, "report.json"), "--output", out], { encoding: "utf8" });
  assert.equal(r.status, 0, r.stderr);
  assert.deepEqual(JSON.parse(readFileSync(out, "utf8")).runs[0].results, []);
  const bad = spawnSync(process.execPath, [MAIN, "--report", "x", "--output", out, "--min-age-days=-1"], { encoding: "utf8" });
  assert.equal(bad.status, 2);
});
