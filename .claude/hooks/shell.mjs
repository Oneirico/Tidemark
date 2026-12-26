// What the PreToolUse guards beside this file share: reading a Bash command
// as its simple commands, and the contract with Claude Code.
//
// A command is read as no-releases.mjs reads one: heredoc bodies and quoted
// strings removed, then split on the shell's separators, so a commit message
// or a PR body that describes a command is not taken for running it, and
// `cd x && git push` is.
//
// LIMITS, the same for every guard here. This stops mistakes; it is not a
// security boundary. A shell has more ways to run a command than a pattern can
// follow (a variable holding the name, a script written first and run second).
//
// Contract: exit 0 allows; exit 2 blocks, and stderr is shown to the agent.
import { pathToFileURL } from "node:url";

const HEREDOC = /<<-?\s*(['"]?)([A-Za-z_][A-Za-z0-9_]*)\1[\s\S]*?^\s*\2\s*$/gm;

export const base = (word) => word.replace(/^.*\//, "");

/** Each simple command's words, with quoted strings, heredoc bodies and the `NAME=value` words before it gone. */
export function commands(command) {
  const bare = command.replace(HEREDOC, " ").replace(/'[^']*'/g, " ").replace(/"[^"]*"/g, " ");
  return bare
    .split(/&&|\|\||[;|&\n]/)
    .map((seg) => seg.split(/\s+/).filter(Boolean))
    .map((ws) => ws.filter((w, i) => !ws.slice(0, i + 1).every((v) => /^[A-Za-z_][A-Za-z0-9_]*=/.test(v))))
    .filter((ws) => ws.length);
}

/** The words after `name` and its options (`skip` says how many words an option takes), or null when `name` is not run. */
export function after(ws, name, skip = () => 1) {
  const at = ws.findIndex((w) => base(w) === name);
  if (at < 0) return null;
  let i = at + 1;
  while (ws[i]?.startsWith("-")) i += skip(ws[i]);
  return ws.slice(i);
}

const GIT_VALUE_OPTIONS = /^(-C|-c|--git-dir|--work-tree|--namespace)$/;
export const git = (ws) => after(ws, "git", (w) => (GIT_VALUE_OPTIONS.test(w) ? 2 : 1));
export const gh = (ws) => after(ws, "gh", (w) => (/^(-R|--repo)$/.test(w) ? 2 : 1))?.filter((w, i, all) => !/^(-R|--repo)$/.test(w) && !/^(-R|--repo)$/.test(all[i - 1] ?? ""));

/** Is this module the program being run, not an import? */
export const isMain = (meta) => Boolean(process.argv[1]) && meta.url === pathToFileURL(process.argv[1]).href;

/** Reads the hook's input, asks `reason(toolInput, cwd)`, and blocks with `explain(reason)` when it answers. */
export async function guard(reason, explain) {
  let raw = "";
  for await (const chunk of process.stdin) raw += chunk;
  let input = {};
  try {
    input = JSON.parse(raw || "{}") ?? {};
  } catch {
    process.exit(0); // malformed input: fail open rather than block real work
  }
  const why = reason(input.tool_input ?? {}, typeof input.cwd === "string" ? input.cwd : process.cwd());
  if (!why) process.exit(0);
  process.stderr.write(explain(why));
  process.exit(2);
}
