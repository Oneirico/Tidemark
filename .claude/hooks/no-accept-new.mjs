#!/usr/bin/env node
// PreToolUse guard (Claude Code): an agent never raises the mark.
//
// `--accept-new` records new debt in the baseline. It is for a reviewed,
// stated decision, and the one who decides is a person; to an agent facing a
// red check it is the nearest way to green. So this refuses a command that
// hands `--accept-new` to the binary, run directly, through `cargo run` or
// through `npm run`, and an edit of `.tidemark/baseline.json` by hand, which
// is the same thing without the flag. `tidemark baseline` without the flag
// stays open: it only lowers the mark and follows renames.
//
// It leaves alone a command that only mentions the flag (`grep`, a commit
// message, a PR body) and the tests, which pass it inside the crate.
//
// How a command is read, and the limits of that: shell.mjs. One more limit: a
// command that writes the baseline by other means (`sed -i`, a script) is not
// seen. The baseline's diff in review is what catches that.
import { base, commands, guard, isMain } from "./shell.mjs";

const RUNS_THE_BINARY = /^(tidemark(\.exe)?|cargo|npm|npx)$/;
const BASELINE = /(^|\/)\.tidemark\/baseline\.json$/;

/** Why `command` raises the mark, or null. */
export function acceptReason(command) {
  for (const ws of commands(command)) {
    if (ws.some((w) => /^--accept-new(=|$)/.test(w)) && ws.some((w) => RUNS_THE_BINARY.test(base(w)))) return "`--accept-new` records new debt in the baseline";
  }
  return null;
}

/** Why a tool call raises the mark or rewrites it by hand, or null. */
export function reason(tool) {
  if (typeof tool.command === "string") return acceptReason(tool.command);
  const path = String(tool.file_path ?? "").replaceAll("\\", "/");
  return BASELINE.test(path) ? "`.tidemark/baseline.json` is written by `tidemark baseline`, never by hand" : null;
}

if (isMain(import.meta)) {
  await guard(
    reason,
    (why) =>
      `Blocked: ${why}.\n\n` +
      "The baseline is never weakened to land a change. Fix the finding; if it is a false positive, fix the rule. " +
      "If taking on the debt is the right decision, say why and hand the person the command: they run `tidemark baseline --accept-new`.\n",
  );
}
