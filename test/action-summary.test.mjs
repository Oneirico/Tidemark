// The Action's gate step (#35), run with the binary stubbed: the Markdown it
// appends to the job's step summary, and that the summary never changes the
// gate's exit code or the SARIF it writes.
import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { chmodSync, existsSync, mkdirSync, mkdtempSync, readFileSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import { test } from "node:test";

/** The `run:` script of the step named `name`, as action.yml holds it. */
function stepScript(name) {
  const lines = readFileSync("action.yml", "utf8").split("\n");
  const at = lines.indexOf(`    - name: ${name}`);
  assert.ok(at >= 0, `no step named ${name}`);
  const run = lines.findIndex((l, i) => i > at && l === "      run: |");
  const body = [];
  for (const l of lines.slice(run + 1)) {
    if (l.trim() !== "" && !l.startsWith("        ")) break;
    body.push(l.slice(8));
  }
  return body.join("\n");
}

// Logs each call; writes Markdown where asked; the gate exits as GATE says.
const BINARY = `#!/bin/sh
echo "$*" >> "$STUB/log"
out=; fmt=
while [ $# -gt 0 ]; do
  case "$1" in --output) out=$2; shift ;; --format) fmt=$2; shift ;; esac
  shift
done
case "$fmt" in
  markdown) [ "$MD_FAILS" = 1 ] && exit 2; printf '### Tidemark: FAIL — 1 new finding\\n' > "$out" ;;
  sarif) echo '{}' > "$out" ;;
esac
exit "$GATE"
`;

function gate({ summary = "true", sarif = "false", gateExit = "1", mdFails = "0", stepSummary = true } = {}) {
  const dir = mkdtempSync(path.join(tmpdir(), "summary-"));
  const stub = path.join(dir, "stub");
  mkdirSync(stub);
  mkdirSync(path.join(dir, "runner"));
  const bin = path.join(stub, "tidemark");
  writeFileSync(bin, BINARY);
  chmodSync(bin, 0o755);
  writeFileSync(path.join(stub, "log"), "");
  const file = path.join(dir, "step-summary.md");
  writeFileSync(file, "earlier step\n");
  const env = {
    PATH: process.env.PATH,
    STUB: stub,
    GATE: gateExit,
    MD_FAILS: mdFails,
    RUNNER_TEMP: path.join(dir, "runner"),
    TIDEMARK: bin,
    TIDEMARK_ROOT: dir,
    TIDEMARK_COMMAND: "check",
    TIDEMARK_IMPORT: "",
    TIDEMARK_SARIF: sarif,
    TIDEMARK_SUMMARY: summary,
    ...(stepSummary ? { GITHUB_STEP_SUMMARY: file } : {}),
  };
  const run = spawnSync("bash", ["-c", stepScript("Tidemark")], { cwd: dir, env, encoding: "utf8" });
  const calls = readFileSync(path.join(stub, "log"), "utf8").split("\n").filter(Boolean);
  return { ...run, calls, summary: readFileSync(file, "utf8"), sarif: existsSync(path.join(dir, "tidemark.sarif")) };
}

test("by default the Markdown is appended to the step summary and the gate's exit code stands", () => {
  const r = gate();
  assert.equal(r.status, 1, r.stdout + r.stderr);
  assert.equal(r.summary, "earlier step\n### Tidemark: FAIL — 1 new finding\n");
  assert.equal(r.calls.length, 2);
  assert.match(r.calls[0], /^check --root .* --format markdown --output .*tidemark-summary\.md$/);
  assert.match(r.calls[1], /^check --root \S+$/);
});

test("a passing gate passes with the summary written", () => {
  const r = gate({ gateExit: "0" });
  assert.equal(r.status, 0, r.stdout + r.stderr);
  assert.match(r.summary, /### Tidemark/);
});

test("summary: false writes nothing and runs only the gate", () => {
  const r = gate({ summary: "false" });
  assert.equal(r.status, 1);
  assert.equal(r.summary, "earlier step\n");
  assert.deepEqual(r.calls.map((c) => c.split(" ")[0]), ["check"]);
});

test("a summary that fails warns, and the gate still decides", () => {
  const r = gate({ mdFails: "1", gateExit: "0" });
  assert.equal(r.status, 0);
  assert.equal(r.summary, "earlier step\n");
  assert.match(r.stdout, /::warning::tidemark wrote no step summary/);
});

test("outside Actions, with no step summary file, nothing extra runs", () => {
  const r = gate({ stepSummary: false });
  assert.equal(r.status, 1);
  assert.equal(r.calls.length, 1);
});

test("the SARIF path is unchanged beside the summary", () => {
  const r = gate({ sarif: "true" });
  assert.equal(r.status, 1);
  assert.ok(r.sarif, "tidemark.sarif was not written");
  assert.match(r.calls[0], /^report --root .* --format sarif --output tidemark\.sarif$/);
  assert.match(r.summary, /### Tidemark/);
});

test("action.yml offers summary, on by default", () => {
  const yml = readFileSync("action.yml", "utf8");
  assert.match(yml, /\n {2}summary:\n {4}description: .*\n {4}default: "true"\n/);
  assert.match(yml, /\n {8}TIDEMARK_SUMMARY: \$\{\{ inputs\.summary \}\}\n/);
});
