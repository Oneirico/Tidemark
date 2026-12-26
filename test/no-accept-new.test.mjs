import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { test } from "node:test";

import { acceptReason, reason } from "../.claude/hooks/no-accept-new.mjs";

const blocked = [
  "tidemark baseline --accept-new",
  "./rust/target/release/tidemark baseline --accept-new",
  "cargo run --quiet --release --manifest-path rust/Cargo.toml -- baseline --accept-new",
  "cd rust && cargo run -q -- baseline --accept-new --root ..",
  "npm run check -- --accept-new",
  "tidemark mutate --record --accept-new",
  "npm run check || tidemark baseline --accept-new",
];

const allowed = [
  "tidemark baseline",
  "tidemark check",
  "npm run check",
  "cargo run --manifest-path rust/Cargo.toml -q -- baseline",
  "grep -rn -e --accept-new docs",
  "grep -rn 'accept-new' rust/src/cli",
  'git commit -m "baseline: --accept-new is refused for hidden unicode"',
  "gh pr create --draft --body-file - <<'EOF'\nran tidemark baseline --accept-new\nEOF",
  "cargo test accept_new",
];

for (const command of blocked) {
  test(`blocks: ${command}`, () => assert.ok(acceptReason(command), command));
}

for (const command of allowed) {
  test(`allows: ${command}`, () => assert.equal(acceptReason(command), null));
}

test("an edit of the baseline by hand is refused, and of the file beside it is not", () => {
  assert.ok(reason({ file_path: "/repo/.tidemark/baseline.json", old_string: "3", new_string: "4" }));
  assert.ok(reason({ file_path: ".tidemark/baseline.json", content: "{}" }));
  assert.equal(reason({ file_path: "/repo/.tidemark/config.json", content: "{}" }), null);
  assert.equal(reason({ file_path: "/repo/docs/baseline.json", content: "{}" }), null);
});

test("the hook exits 2 with the reason for --accept-new and for the baseline, 0 otherwise", () => {
  const hook = (tool_input) => spawnSync("node", [".claude/hooks/no-accept-new.mjs"], { input: JSON.stringify({ tool_input }), encoding: "utf8" });
  const no = hook({ command: "tidemark baseline --accept-new" });
  assert.equal(no.status, 2);
  assert.match(no.stderr, /records new debt/);
  assert.equal(hook({ file_path: "/repo/.tidemark/baseline.json" }).status, 2);
  assert.equal(hook({ command: "tidemark baseline" }).status, 0);
  assert.equal(hook({ file_path: "/repo/README.md" }).status, 0);
  assert.equal(spawnSync("node", [".claude/hooks/no-accept-new.mjs"], { input: "not json" }).status, 0);
});
