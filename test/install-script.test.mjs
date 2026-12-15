// scripts/install.sh (#45), run with `curl` and `uname` stubbed: the checksum
// comes from action.yml at the tag, and anything else is refused.
import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { spawnSync } from "node:child_process";
import { chmodSync, existsSync, mkdirSync, mkdtempSync, readFileSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import { test } from "node:test";

const SCRIPT = path.resolve("scripts/install.sh");
const binary = (version) => `#!/bin/sh\necho ${version}\n`;
const sha = (text) => createHash("sha256").update(text).digest("hex");
const actionYml = (lines) => `runs:\n  steps:\n    - env:\n        TIDEMARK_VERSION: "0.9.0"\n        TIDEMARK_SHA256: |\n${lines.map((l) => `          ${l}`).join("\n")}\n`;

// Logs each URL, then answers by it: action.yml at the tag, or the asset.
const CURL = `#!/bin/sh
out=; url=
while [ $# -gt 0 ]; do
  case "$1" in -o) out=$2; shift ;; https://*) url=$1 ;; esac
  shift
done
echo "$url" >> "$STUB/log"
case "$url" in
  https://raw.githubusercontent.com/Oneirico/Tidemark/v*/action.yml) cp "$STUB/action.yml" "$out" ;;
  https://github.com/Oneirico/Tidemark/releases/download/v*/*) [ -f "$STUB/asset" ] || exit 22; cp "$STUB/asset" "$out" ;;
  *) exit 22 ;;
esac
`;

function install({ args = ["--version", "0.9.0"], asset = binary("0.9.0"), sums, uname = ["Linux", "x86_64"] } = {}) {
  const dir = mkdtempSync(path.join(tmpdir(), "install-script-"));
  const stub = path.join(dir, "stub");
  mkdirSync(stub);
  writeFileSync(path.join(stub, "curl"), CURL);
  writeFileSync(path.join(stub, "uname"), `#!/bin/sh\n[ "$1" = -s ] && echo ${uname[0]} || echo ${uname[1]}\n`);
  for (const f of ["curl", "uname"]) chmodSync(path.join(stub, f), 0o755);
  writeFileSync(path.join(stub, "action.yml"), actionYml(sums ?? [`${sha(binary("0.9.0"))}  tidemark-x86_64-unknown-linux-gnu`]));
  if (asset !== null) writeFileSync(path.join(stub, "asset"), asset);
  writeFileSync(path.join(stub, "log"), "");
  const into = path.join(dir, "bin");
  const env = { PATH: `${stub}:${process.env.PATH}`, STUB: stub, HOME: dir };
  // Run from a folder of its own: the script needs nothing of this repository.
  const run = spawnSync("sh", [SCRIPT, ...args, "--dir", into], { env, cwd: dir, encoding: "utf8" });
  return { ...run, into, urls: readFileSync(path.join(stub, "log"), "utf8").trim().split("\n").filter(Boolean) };
}

test("the binary is installed when its SHA-256 is the one action.yml records at the tag", () => {
  const r = install();
  assert.equal(r.status, 0, r.stderr);
  assert.deepEqual(r.urls, [
    "https://raw.githubusercontent.com/Oneirico/Tidemark/v0.9.0/action.yml",
    "https://github.com/Oneirico/Tidemark/releases/download/v0.9.0/tidemark-x86_64-unknown-linux-gnu",
  ]);
  assert.equal(readFileSync(path.join(r.into, "tidemark"), "utf8"), binary("0.9.0"));
  assert.match(r.stdout, /tidemark 0\.9\.0 installed at /);
});

test("a replaced asset is refused and nothing is installed", () => {
  const r = install({ asset: "#!/bin/sh\necho 0.9.0 # replaced\n" });
  assert.equal(r.status, 2);
  assert.match(r.stderr, /checksum mismatch .* refusing it/);
  assert.ok(!existsSync(path.join(r.into, "tidemark")));
});

test("a binary that is not the version asked for is refused, though its checksum matched", () => {
  const r = install({ asset: binary("0.8.0"), sums: [`${sha(binary("0.8.0"))}  tidemark-x86_64-unknown-linux-gnu`] });
  assert.equal(r.status, 2);
  assert.match(r.stderr, /says it is 0\.8\.0, not 0\.9\.0/);
  assert.ok(!existsSync(path.join(r.into, "tidemark")));
});

test("a release that records no binary for this machine says so, and downloads nothing", () => {
  const r = install({ uname: ["Darwin", "x86_64"] });
  assert.equal(r.status, 2);
  assert.match(r.stderr, /no released binary for Darwin x86_64/);
  const win = install({ uname: ["MINGW64_NT-10.0", "x86_64"] });
  assert.equal(win.status, 2);
  assert.match(win.stderr, /records no tidemark-x86_64-pc-windows-msvc\.exe/);
  assert.equal(win.urls.length, 1, "the asset was fetched with no checksum to hold it to");
});

test("Git Bash on Windows gets the .exe, under its own name", () => {
  const exe = "tidemark-x86_64-pc-windows-msvc.exe";
  const r = install({ uname: ["MINGW64_NT-10.0", "x86_64"], sums: [`${sha(binary("0.9.0"))}  ${exe}`] });
  assert.equal(r.status, 0, r.stderr);
  assert.ok(r.urls[1].endsWith(`/v0.9.0/${exe}`));
  assert.ok(existsSync(path.join(r.into, "tidemark.exe")));
});

test("a candidate is installed from its own tag, and its binary says the version it is a candidate of", () => {
  const r = install({ args: ["--version", "0.9.0-rc.2"] });
  assert.equal(r.status, 0, r.stderr);
  assert.ok(r.urls.every((u) => u.includes("/v0.9.0-rc.2/")), r.urls.join(" "));
  const other = install({ args: ["--version", "0.9.1-rc.1"] });
  assert.equal(other.status, 2);
  assert.match(other.stderr, /says it is 0\.9\.0, not 0\.9\.1-rc\.1/);
});

test("a version must be named, and only as X.Y.Z or X.Y.Z-rc.K; a target is a target", () => {
  for (const args of [[], ["--version", "latest"], ["--version", "0.9"], ["--version", "0.9.0-beta.1"], ["--version", "0.9.0", "--target", "../../x"]]) {
    const r = install({ args });
    assert.equal(r.status, 2, args.join(" "));
    assert.equal(r.urls.length, 0, args.join(" "));
  }
  assert.equal(install({ args: ["--version", "v0.9.0"] }).status, 0, "a leading v is the tag's, and allowed");
});
