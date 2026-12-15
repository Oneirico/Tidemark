#!/usr/bin/env node
// PreToolUse guard (Claude Code), #72: an agent never releases.
//
// Adopters pin a tag, and the Action runs the binary that tag's action.yml
// names, so a tag is a release to every repository that pins it. A person cuts
// it with scripts/release-cut.mjs. An agent runs with the owner's token and
// nothing on GitHub's side stops a write, so this refuses: creating a tag
// (`git tag`, `git update-ref refs/tags/…`), pushing one, writing a release
// (`gh release create|edit|upload|delete`, `gh api` writes to refs, tags or
// releases), and running the cut. It leaves alone what only reads (`git tag
// --list`, `gh release view`, `gh api` GETs) and `release-cut.mjs --dry-run`,
// which tags, pushes and publishes nothing.
//
// It reads the command with quoted strings and heredoc bodies removed, so a PR
// body that describes `gh release create` is not refused, and `cd x && git tag`
// is.
//
// LIMITS. This stops mistakes; it is not a security boundary. A shell has more
// ways to run a command than a pattern can follow (a variable holding the
// name, a script written first and run second). The boundary is the rule and
// the person who runs the release.
//
// Contract: exit 0 allows; exit 2 blocks, and stderr is shown to the agent.
import { pathToFileURL } from "node:url";

const HEREDOC = /<<-?\s*(['"]?)([A-Za-z_][A-Za-z0-9_]*)\1[\s\S]*?^\s*\2\s*$/gm;
const TAG_READS = /^(-l|--list|-n\d*|--contains|--no-contains|--points-at|--merged|--no-merged|--sort|--format|-v|--verify|--column|--no-column)(=|$)/;
const PUSHES_A_TAG = /(^|\s)(--tags|--follow-tags|--mirror|tag)(\s|$)|refs\/tags\/|(^|[\s:+])v?\d+\.\d+\.\d+(-rc\.\d+)?(\s|:|$)/;
const GIT_VALUE_OPTIONS = /^(-C|-c|--git-dir|--work-tree|--namespace)$/;
const RUNNERS = /^(node|bash|sh|zsh|env|exec|eval|sudo|time|nohup|command|xargs|timeout|nice|npx|npm)$/;
const API_WRITE = /\s(-X|--method)[\s=]*(POST|PATCH|PUT|DELETE)|\s(-f|-F|--field|--raw-field|--input)(\s|=|$)/i;

/** Simple commands, split on the shell's separators. */
const segments = (text) => text.split(/&&|\|\||[;|&\n]/).map((s) => s.trim()).filter(Boolean);
const words = (seg) => seg.split(/\s+/).filter((w) => w && !/^[A-Za-z_][A-Za-z0-9_]*=/.test(w));
const base = (w) => w.replace(/^.*\//, "");

function gitReason(ws) {
  const at = ws.findIndex((w) => base(w) === "git");
  if (at < 0) return null;
  let i = at + 1;
  while (ws[i]?.startsWith("-")) i += GIT_VALUE_OPTIONS.test(ws[i]) ? 2 : 1;
  const [verb, rest] = [ws[i], ws.slice(i + 1)];
  if (verb === "tag" && rest.length && !rest.some((w) => TAG_READS.test(w))) return "`git tag` creates or moves a tag";
  if (verb === "push" && PUSHES_A_TAG.test(rest.join(" "))) return "`git push` sends a tag";
  if (verb === "update-ref" && rest.some((w) => w.startsWith("refs/tags/") || w === "--stdin")) return "`git update-ref` writes a tag";
  return null;
}

function ghReason(ws) {
  const at = ws.findIndex((w) => base(w) === "gh");
  if (at < 0) return null;
  const rest = ws.slice(at + 1).filter((w, i, all) => !/^(-R|--repo)$/.test(w) && !/^(-R|--repo)$/.test(all[i - 1] ?? ""));
  const [area, verb = ""] = rest;
  if (area === "release" && !["list", "view", "download", "--help", ""].includes(verb)) return `\`gh release ${verb}\` writes a release`;
  const args = ` ${rest.slice(1).join(" ")}`;
  if (area === "api" && /git\/(refs|tags)|\/releases/.test(args) && API_WRITE.test(args)) return "`gh api` writes a ref, tag or release";
  return null;
}

/** The cut, run directly or through a runner, with its quotes gone; `--dry-run` is let through. */
function cutReason(seg) {
  const ws = words(seg.replace(/['"\\]/g, ""));
  const runsIt = base(ws[0] ?? "") === "release-cut.mjs" || (RUNNERS.test(base(ws[0] ?? "")) && ws.some((w) => base(w) === "release-cut.mjs"));
  return runsIt && !ws.includes("--dry-run") ? "`release-cut.mjs` tags, pushes the tag and writes the release" : null;
}

/** Why `command` releases, or null. */
export function releaseReason(command) {
  const noHeredocs = command.replace(HEREDOC, " ");
  for (const seg of segments(noHeredocs)) {
    const why = cutReason(seg);
    if (why) return why;
  }
  const commandsOnly = noHeredocs.replace(/'[^']*'/g, " ").replace(/"[^"]*"/g, " ");
  for (const seg of segments(commandsOnly)) {
    const why = gitReason(words(seg)) ?? ghReason(words(seg));
    if (why) return why;
  }
  return null;
}

async function main() {
  let raw = "";
  for await (const chunk of process.stdin) raw += chunk;
  let command = "";
  try {
    command = String(JSON.parse(raw || "{}")?.tool_input?.command ?? "");
  } catch {
    process.exit(0); // malformed input: fail open rather than block real work
  }
  const reason = command && releaseReason(command);
  if (!reason) process.exit(0);
  process.stderr.write(
    `Blocked: ${reason} (#72).\n\n` +
      "A tag is a release to every repository that pins it, and only a person releases. " +
      "Run `node scripts/release-cut.mjs X.Y.Z --dry-run` if it helps, and hand the person the command without `--dry-run`.\n",
  );
  process.exit(2);
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) await main();
