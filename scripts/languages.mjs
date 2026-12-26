#!/usr/bin/env node
// Writes `tidemark languages` into docs/checks.md, between its markers (#89):
// which languages each check reads, worked out from what each check needs and
// what each pack offers. A test fails when the committed table is stale.
//
//   npm run docs:languages
//
// Node built-ins only; nothing reaches the network.
import { execFileSync } from "node:child_process";
import { readFileSync, writeFileSync } from "node:fs";
import path from "node:path";

const REPO = path.resolve(path.dirname(new URL(import.meta.url).pathname), "..");
const DOC = path.join(REPO, "docs/checks.md");
const START = "<!-- tidemark languages: start -->\n";
const END = "<!-- tidemark languages: end -->";

const table = execFileSync(
  "cargo",
  ["run", "--quiet", "--", "languages"],
  // In rust/, where rustup finds the pinned toolchain: it reads the directory cargo starts in, not the manifest's.
  { cwd: path.join(REPO, "rust"), encoding: "utf8" },
);
const doc = readFileSync(DOC, "utf8");
const from = doc.indexOf(START);
const to = doc.indexOf(END);
if (from < 0 || to < from) throw new Error(`docs/checks.md has no section between ${START.trim()} and ${END}`);
writeFileSync(DOC, doc.slice(0, from + START.length) + table + doc.slice(to));
