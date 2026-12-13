// .github/scripts/build-release.sh (#7, #45), run with `cargo` stubbed: the
// flags each build is given, and a binary that names a home folder refused.
import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { chmodSync, existsSync, mkdirSync, mkdtempSync, readFileSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import { test } from "node:test";

const SCRIPT = path.resolve(".github/scripts/build-release.sh");

// cargo logs the flags it was given and "builds" the binary in $STUB/binary.
// cygpath -w hands back what it is given, as a Windows path already is.
const STUBS = {
  cargo: `#!/bin/sh
printf 'RUSTFLAGS=%s\\nCFLAGS=%s\\n' "$RUSTFLAGS" "$CFLAGS" > "$STUB/flags"
case "$TARGET" in *-windows-*) e=.exe ;; *) e= ;; esac
mkdir -p "target/$TARGET/release" && cp "$STUB/binary" "target/$TARGET/release/tidemark$e"
`,
  cygpath: '#!/bin/sh\n[ "$1" = -w ] && shift\nprintf \'%s\\n\' "$1"\n',
  strings: '#!/bin/sh\n[ "$1" = -a ] && shift\ntr -c "[:print:]" "\\n" < "$1"\n',
};

function build(target, binary) {
  const dir = mkdtempSync(path.join(tmpdir(), "build-release-"));
  const stub = path.join(dir, "stub");
  mkdirSync(stub);
  mkdirSync(path.join(dir, "rust"));
  for (const [name, text] of Object.entries(STUBS)) {
    writeFileSync(path.join(stub, name), text);
    chmodSync(path.join(stub, name), 0o755);
  }
  writeFileSync(path.join(stub, "binary"), binary);
  const env = {
    PATH: `${stub}:${process.env.PATH}`,
    STUB: stub,
    TARGET: target,
    HOME: "/home/runner",
    CARGO_HOME: target.includes("windows") ? "C:\\Users\\runneradmin\\.cargo" : "/home/runner/.cargo",
    GITHUB_WORKSPACE: target.includes("windows") ? "D:\\a\\t\\t" : "/home/runner/work/t/t",
  };
  const run = spawnSync("sh", [SCRIPT], { env, cwd: dir, encoding: "utf8" });
  const log = path.join(stub, "flags");
  return { ...run, flags: existsSync(log) ? readFileSync(log, "utf8") : "" };
}

test("a Linux or macOS build remaps cargo's and the workspace's paths, in Rust and in the grammars' C", () => {
  const r = build("x86_64-unknown-linux-gnu", "\0tidemark /cargo/registry/src/x.rs /rustc/abc/core.rs\0");
  assert.equal(r.status, 0, r.stdout + r.stderr);
  assert.match(r.flags, /RUSTFLAGS=--remap-path-prefix=\/home\/runner\/\.cargo=\/cargo --remap-path-prefix=\/home\/runner\/work\/t\/t=\/tidemark\n/);
  assert.match(r.flags, /CFLAGS=-ffile-prefix-map=\/home\/runner\/\.cargo=\/cargo -ffile-prefix-map=\/home\/runner\/work\/t\/t=\/tidemark\n/);
  assert.equal(r.stdout.trim(), "rust/target/x86_64-unknown-linux-gnu/release/tidemark");
});

test("a Windows build remaps the same in Windows' spelling, and links the .pdb by name alone", () => {
  const r = build("x86_64-pc-windows-msvc", "\0tidemark /cargo/registry/src/x.rs D:\\a\\_temp\\x\0");
  assert.equal(r.status, 0, r.stdout + r.stderr);
  assert.match(r.flags, /RUSTFLAGS=--remap-path-prefix=C:\\Users\\runneradmin\\\.cargo=\/cargo --remap-path-prefix=D:\\a\\t\\t=\/tidemark -C link-arg=\/PDBALTPATH:%_PDB%\n/);
  assert.match(r.flags, /CFLAGS=\/d1trimfile:C:\\Users\\runneradmin\\\.cargo\\ \/d1trimfile:D:\\a\\t\\t\\\n/);
  assert.equal(r.stdout.trim(), "rust/target/x86_64-pc-windows-msvc/release/tidemark.exe");
});

test("a binary that still names a home folder is refused, on every system", () => {
  for (const [target, home] of [
    ["x86_64-unknown-linux-gnu", "/home/runner/.cargo/registry/src/x.rs"],
    ["aarch64-apple-darwin", "/Users/pk/.cargo/registry/src/x.rs"],
    ["x86_64-pc-windows-msvc", "C:\\Users\\runneradmin\\.cargo\\registry\\src\\x.rs"],
    ["x86_64-pc-windows-msvc", "/home/runner/x/y.rs"],
  ]) {
    const r = build(target, `\0tidemark\0${home}\0`);
    assert.equal(r.status, 1, `${target}: ${home}`);
    assert.match(r.stdout, /::error::tidemark-\S+ names a home folder/);
  }
});
