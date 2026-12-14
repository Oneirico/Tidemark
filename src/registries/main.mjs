// node src/registries/main.mjs --report <tidemark.json> --output <out.sarif>
//   [--root <dir>] [--min-age-days N] [--ignore <glob>]…
// The Action runs this between `tidemark report --format json` and the gate
// (docs/action.md). It always writes the SARIF, empty when nothing is asked,
// so the gate's `--import` has a file to read.
import { readFileSync, writeFileSync } from "node:fs";
import { parseArgs } from "node:util";
import { ask, getter, sarif } from "./registries.mjs";
import { privateSources } from "./private.mjs";

const { values } = parseArgs({
  options: {
    report: { type: "string" },
    output: { type: "string" },
    root: { type: "string", default: "." },
    "min-age-days": { type: "string", default: "30" },
    ignore: { type: "string", multiple: true, default: [] },
  },
});
const minAgeDays = Number(values["min-age-days"]);
if (!values.report || !values.output || !Number.isInteger(minAgeDays) || minAgeDays < 0) {
  console.error("usage: main.mjs --report <tidemark.json> --output <out.sarif> [--root <dir>] [--min-age-days N] [--ignore <glob>]…");
  process.exit(2);
}
const report = JSON.parse(readFileSync(values.report, "utf8"));
const deps = report.newDependencies ?? [];
const ignore = values.ignore.flatMap((v) => v.split("\n")).map((s) => s.trim()).filter(Boolean);
const skip = privateSources(values.root, ignore);
const { results, warnings } = await ask(deps, { get: getter(), minAgeDays, skip });
for (const w of warnings) console.log(`::warning::${w}`);
writeFileSync(values.output, JSON.stringify(sarif(results), null, 2) + "\n");
console.log(`asked about ${deps.length} new dependenc${deps.length === 1 ? "y" : "ies"}: ${results.length} finding(s)`);
