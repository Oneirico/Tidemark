#!/usr/bin/env node
// How closely a pull request is read: the highest tier of any path it touches.
//
// The tiers and their paths are CONTRIBUTING.md's table, read here and written
// nowhere else. The changed paths come NUL-separated on stdin:
//
//   git diff --name-only --no-renames -z <base> <head> \
//     | node review-tier.mjs --table <base's CONTRIBUTING.md> --table CONTRIBUTING.md \
//         --output "$GITHUB_OUTPUT" --summary "$GITHUB_STEP_SUMMARY"
//
// The first --table that holds the table is used. The base's comes first, so a
// pull request is read by the list it started from, not by the one it proposes.
//
// LIMITS. A label for the reader, not a boundary: the workflow and this script
// are the pull request's own, and what makes a change high is not always its
// path (CONTRIBUTING.md says which). It never fails a build.
import { appendFileSync, readFileSync } from "node:fs";
import { pathToFileURL } from "node:url";

const RANKED = ["high", "medium"];
const LISTED = 20;

const cells = (line) => line.split("|").slice(1, -1).map((c) => c.trim());

/** The table's globs per tier, in the table's order, or null when `markdown` has no such table. */
export function tiers(markdown) {
  const rows = [];
  let inTable = false;
  for (const line of markdown.split("\n")) {
    if (!line.startsWith("|")) inTable = false;
    else if (/^\|\s*Tier\s*\|\s*Paths\s*\|/.test(line)) inTable = true;
    else if (inTable) {
      const [tier, paths] = cells(line);
      const globs = [...(paths ?? "").matchAll(/`([^`]+)`/g)].map((m) => m[1]);
      if (RANKED.includes(tier.toLowerCase()) && globs.length) rows.push({ tier: tier.toLowerCase(), globs });
    }
  }
  return rows.length ? rows : null;
}

/** `*` stops at a `/`, `**` does not; every other character is itself. */
export function globToRegExp(glob) {
  const body = glob
    .split(/(\*\*|\*)/)
    .map((part) => (part === "**" ? ".*" : part === "*" ? "[^/]*" : part.replace(/[.+?^${}()|[\]\\]/g, "\\$&")))
    .join("");
  return new RegExp(`^${body}$`);
}

/** The first row that matches, as CONTRIBUTING.md says; low when none does. */
export function tierOf(file, rows) {
  const row = rows.find((r) => r.globs.some((g) => globToRegExp(g).test(file)));
  return row ? row.tier : "low";
}

export function classify(files, rows) {
  const by = { high: [], medium: [], low: [] };
  for (const file of files) by[tierOf(file, rows)].push(file);
  return { tier: RANKED.find((t) => by[t].length) ?? "low", by };
}

// A path is text a stranger chose: it is shown as code, and cannot close the span or open a tag.
const shown = (file) => `\`${file.replace(/[`<>|\r\n]/g, "?")}\``;

export function summary({ tier, by }) {
  const out = [`## Review tier: ${tier}`, ""];
  for (const t of [...RANKED, "low"]) {
    if (!by[t].length) continue;
    out.push(`**${t}** (${by[t].length})`, "");
    for (const file of by[t].slice(0, LISTED)) out.push(`- ${shown(file)}`);
    if (by[t].length > LISTED) out.push(`- and ${by[t].length - LISTED} more`);
    out.push("");
  }
  out.push("What each tier asks of the reader, and what paths do not show: `CONTRIBUTING.md`, *How closely a change is read*.");
  return `${out.join("\n")}\n`;
}

function options(argv) {
  const opts = { table: [] };
  for (let i = 0; i < argv.length; i += 2) {
    const name = argv[i].replace(/^--/, "");
    if (name === "table") opts.table.push(argv[i + 1]);
    else opts[name] = argv[i + 1];
  }
  return opts;
}

const read = (file) => {
  try {
    return readFileSync(file, "utf8");
  } catch (error) {
    // The base may have no CONTRIBUTING.md; any other failure is one.
    if (error.code === "ENOENT") return "";
    throw error;
  }
};

function main(argv) {
  const opts = options(argv);
  const rows = opts.table.map((file) => tiers(read(file))).find(Boolean);
  if (!rows) {
    console.error("review-tier: no table of tiers and paths in " + (opts.table.join(", ") || "any --table"));
    return 2;
  }
  const files = readFileSync(0, "utf8").split("\0").filter(Boolean);
  const result = classify(files, rows);
  if (opts.output) appendFileSync(opts.output, `tier=${result.tier}\n`);
  if (opts.summary) appendFileSync(opts.summary, summary(result));
  console.log(result.tier);
  return 0;
}

if (import.meta.url === pathToFileURL(process.argv[1] ?? "").href) process.exitCode = main(process.argv.slice(2));
