// The Action's install step (#122), run with `curl` and `uname` stubbed: what
// it asks for, with which token, and what it refuses.
import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { spawnSync } from "node:child_process";
import { chmodSync, existsSync, mkdirSync, mkdtempSync, readFileSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import { test } from "node:test";

const SCRIPT = path.resolve(".github/scripts/install-tidemark.sh");
const ASSET = "tidemark-aarch64-unknown-linux-gnu";
const BINARY = "#!/bin/sh\necho 0.5.1\n";
const sha = (text) => createHash("sha256").update(text).digest("hex");

// As the API returns it: compact, the uploader's url beside each asset's own.
const release = (names) =>
  JSON.stringify({
    url: "https://api.github.com/repos/o/t/releases/1",
    assets_url: "https://api.github.com/repos/o/t/releases/1/assets",
    name: "v0.5.1",
    body: 'notes naming "name": "tidemark-aarch64-unknown-linux-gnu"',
    assets: names.map((name, i) => ({
      url: `https://api.github.com/repos/o/t/releases/assets/${700 + i}`,
      id: 700 + i,
      name,
      uploader: { login: "bot", url: "https://api.github.com/users/bot", name: null },
      browser_download_url: `https://github.com/o/t/releases/download/v0.5.1/${name}`,
    })),
  });

// Logs each call (its arguments, and what it read on stdin, apart), then
// answers by URL: the release JSON, or the asset's bytes.
const CURL = `#!/bin/sh
args="$*"; out=; url=; cfg=
while [ $# -gt 0 ]; do
  case "$1" in -o) out=$2; shift ;; -K) cfg=$(cat); shift ;; http*) url=$1 ;; esac
  shift
done
printf 'ARGS %s\\nSTDIN %s\\n' "$args" "$cfg" >> "$STUB/log"
case "$url" in
  */releases/tags/*) [ -f "$STUB/release.json" ] || exit 22; cp "$STUB/release.json" "$out" ;;
  */releases/assets/* | */releases/download/*) cp "$STUB/asset" "$out" ;;
  *) exit 22 ;;
esac
`;

function install({
  token,
  sums,
  releaseJson = release(["SHA256SUMS", "tidemark-aarch64-apple-darwin", ASSET]),
  asset = BINARY,
  uname = ["Linux", "aarch64"],
  exe = "",
  version = "0.5.1",
}) {
  const dir = mkdtempSync(path.join(tmpdir(), "install-"));
  const stub = path.join(dir, "stub");
  mkdirSync(stub);
  mkdirSync(path.join(dir, "runner"));
  writeFileSync(path.join(stub, "curl"), CURL);
  writeFileSync(path.join(stub, "uname"), `#!/bin/sh\n[ "$1" = -s ] && echo ${uname[0]} || echo ${uname[1]}\n`);
  for (const f of ["curl", "uname"]) chmodSync(path.join(stub, f), 0o755);
  if (releaseJson !== null) writeFileSync(path.join(stub, "release.json"), releaseJson);
  writeFileSync(path.join(stub, "asset"), asset);
  writeFileSync(path.join(stub, "log"), "");
  const env = {
    PATH: `${stub}:${process.env.PATH}`,
    STUB: stub,
    RUNNER_TEMP: path.join(dir, "runner"),
    GITHUB_OUTPUT: path.join(dir, "output"),
    TIDEMARK_VERSION: version,
    TIDEMARK_SHA256: sums ?? `${sha(BINARY)}  ${ASSET}\n`,
    REPOSITORY: "o/t",
    GITHUB_API_URL: "https://api.github.com",
    TOKEN: token,
  };
  const run = spawnSync("sh", [SCRIPT], { env, encoding: "utf8" });
  const log = readFileSync(path.join(stub, "log"), "utf8");
  const bin = path.join(dir, "runner", "tidemark-bin", `tidemark${exe}`);
  return { ...run, log, bin, output: existsSync(env.GITHUB_OUTPUT) ? readFileSync(env.GITHUB_OUTPUT, "utf8") : "" };
}

test("with a token the binary comes through the API, the token on stdin and never in the arguments", () => {
  const r = install({ token: "ghs_secret" });
  assert.equal(r.status, 0, r.stdout + r.stderr);
  const calls = r.log.split("\n").filter((l) => l.startsWith("ARGS "));
  assert.equal(calls.length, 2);
  assert.match(calls[0], /https:\/\/api\.github\.com\/repos\/o\/t\/releases\/tags\/v0\.5\.1$/);
  assert.match(calls[1], /Accept: application\/octet-stream .*\/repos\/o\/t\/releases\/assets\/702$/);
  assert.ok(!calls.some((c) => c.includes("ghs_secret")), "the token was an argument");
  assert.equal(r.log.split("\n").filter((l) => l === 'STDIN header = "Authorization: Bearer ghs_secret"').length, 2);
  assert.equal(r.output, `path=${r.bin}\n`);
  assert.equal(readFileSync(r.bin, "utf8"), BINARY);
});

test("without a token it is the public download URL, and no header", () => {
  const r = install({ token: "" });
  assert.equal(r.status, 0, r.stdout + r.stderr);
  assert.match(r.log, /^ARGS .* https:\/\/github\.com\/o\/t\/releases\/download\/v0\.5\.1\/tidemark-aarch64-unknown-linux-gnu\nSTDIN \n$/);
});

test("a candidate's tag runs the candidate's binary, which says the version it is a candidate of", () => {
  const r = install({ token: "", version: "0.5.1-rc.3" });
  assert.equal(r.status, 0, r.stdout + r.stderr);
  assert.match(r.log, /\/releases\/download\/v0\.5\.1-rc\.3\//);
  const other = install({ token: "", version: "0.5.2-rc.1" });
  assert.equal(other.status, 2);
  assert.match(other.stdout, /says it is 0\.5\.1, the action names 0\.5\.2-rc\.1/);
});

test("an asset whose SHA-256 is not the one action.yml names is refused and removed, token or not", () => {
  for (const token of ["ghs_secret", ""]) {
    const r = install({ token, asset: "#!/bin/sh\necho 0.5.1 # replaced\n" });
    assert.equal(r.status, 2);
    assert.match(r.stdout, /checksum mismatch .* refusing to run it/);
    assert.ok(!existsSync(r.bin), "a refused binary was left on disk");
  }
});

test("a Windows runner (Git Bash's sh) gets the .exe, checked the same way, and keeps its name (#45)", () => {
  const win = "tidemark-x86_64-pc-windows-msvc.exe";
  const r = install({
    token: "",
    uname: ["MINGW64_NT-10.0-26100", "x86_64"],
    exe: ".exe",
    sums: `${sha(BINARY)}  ${win}\n`,
  });
  assert.equal(r.status, 0, r.stdout + r.stderr);
  assert.match(r.log, new RegExp(`/releases/download/v0\\.5\\.1/${win.replaceAll(".", "\\.")}\\n`));
  assert.equal(r.output, `path=${r.bin}\n`);
  const linuxOnly = install({ token: "", uname: ["MINGW64_NT-10.0-26100", "x86_64"], exe: ".exe" });
  assert.equal(linuxOnly.status, 2);
  assert.match(linuxOnly.stdout, /names no released binary for x86_64-pc-windows-msvc/);
});

test("a release without the runner's asset, or one the token cannot read, says so", () => {
  const missing = install({ token: "ghs_secret", releaseJson: release(["SHA256SUMS", "tidemark-aarch64-apple-darwin"]) });
  assert.equal(missing.status, 2);
  assert.match(missing.stdout, /has no tidemark-aarch64-unknown-linux-gnu/);
  const unread = install({ token: "ghs_secret", releaseJson: null });
  assert.equal(unread.status, 2);
  assert.match(unread.stdout, /needs Contents read on that repository/);
});

test("action.yml gives the step the token input, the job's token by default, and names no release", () => {
  const yml = readFileSync("action.yml", "utf8");
  assert.match(yml, /\n {2}token:\n {4}description: .*\n {4}default: \$\{\{ github\.token \}\}\n/);
  assert.match(yml, /\n {8}TOKEN: \$\{\{ inputs\.token \}\}\n/);
  assert.match(yml, /TIDEMARK_VERSION: ""\n {8}TIDEMARK_SHA256: ""\n/);
});
