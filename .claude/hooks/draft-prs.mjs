#!/usr/bin/env node
// PreToolUse guard (Claude Code): a pull request opens as a draft, and a
// person merges it.
//
// An agent runs with the owner's token, and nothing on GitHub's side holds a
// pull request back: `main` has no protection rule to lean on. So this
// refuses `gh pr create` without `--draft`, `gh pr merge`, and the same two
// through `gh api` (a POST to `…/pulls` without `draft=true`, a write to
// `…/pulls/N/merge`). It leaves alone everything that reads, and `gh pr
// ready`: when a draft is ready for review is not a rule.
//
// How a command is read, and the limits of that: shell.mjs.
import { commands, gh, guard, isMain } from "./shell.mjs";

const API_WRITE = /\s(-X|--method)[\s=]*(POST|PATCH|PUT|DELETE)|\s(-f|-F|--field|--raw-field|--input)(\s|=|$)/i;

function reasonIn(ws) {
  const rest = gh(ws);
  if (!rest) return null;
  const [area, verb] = rest;
  if (area === "pr" && verb === "create" && !rest.some((w) => /^(--draft(=true)?|-[a-zA-Z]*d[a-zA-Z]*)$/.test(w))) return "`gh pr create` without `--draft` opens a pull request ready for review";
  if (area === "pr" && verb === "merge") return "`gh pr merge` merges a pull request";
  if (area !== "api") return null;
  const args = ` ${rest.slice(1).join(" ")}`;
  if (!API_WRITE.test(args)) return null;
  if (/\/pulls\/\d+\/merge(\s|$)/.test(args)) return "`gh api` merges a pull request";
  if (/\/pulls(\s|$)/.test(args) && !/\sdraft=true(\s|$)/.test(args)) return "`gh api` opens a pull request without `draft=true`";
  return null;
}

/** Why `command` opens a pull request ready for review or merges one, or null. */
export function prReason(command) {
  for (const ws of commands(command)) {
    const why = reasonIn(ws);
    if (why) return why;
  }
  return null;
}

if (isMain(import.meta)) {
  await guard(
    (tool) => prReason(String(tool.command ?? "")),
    (why) => `Blocked: ${why}.\n\nA pull request opens as a draft (\`gh pr create --draft\`), and a person merges it.\n`,
  );
}
