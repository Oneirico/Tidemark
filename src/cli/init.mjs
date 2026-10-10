// `tidemark init` (#8): the first run in a repository. Writes a starter
// config naming every check — so switching one off is an edit, not a lookup —
// records the first baseline, and SUGGESTS the organisation's own domains
// without writing them: a guess written silently is configuration nobody chose.
import { existsSync, mkdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { CONFIG_DIR, CONFIG_FILE, BASELINE_FILE } from "../engine/config.mjs";
import { runChecks } from "../engine/run.mjs";
import { nextBaseline, writeBaseline, nextFloors } from "../engine/baseline.mjs";
import { SCHEMA_ID } from "../engine/schema.mjs";
import { CHECKS } from "../checks/index.mjs";
import { suggestOwnDomains } from "../checks/config-in-code/rules.mjs";

export function starterConfig(ownDomains) {
  return {
    $schema: SCHEMA_ID,
    ownDomains,
    checks: Object.fromEntries(CHECKS.map((c) => [c.id, {}])),
  };
}

/** Returns { code, out, err }; writes nothing when it refuses. */
export function init(root, { ownDomains = [], force = false } = {}) {
  const configPath = join(root, CONFIG_DIR, CONFIG_FILE);
  if (existsSync(configPath) && !force) {
    return { code: 2, err: `tidemark: ${CONFIG_DIR}/${CONFIG_FILE} exists — edit it, or run init --force to start over\n` };
  }
  mkdirSync(join(root, CONFIG_DIR), { recursive: true });
  writeFileSync(configPath, JSON.stringify(starterConfig(ownDomains), null, 2) + "\n");
  const run = runChecks(root);
  const baseline = nextBaseline(run.findings, null, { ran: run.ran });
  const floors = nextFloors(run.floors, null);
  writeBaseline(join(root, CONFIG_DIR, BASELINE_FILE), Object.keys(floors).length ? { ...baseline, floors } : baseline);

  const lines = [`tidemark: wrote ${CONFIG_DIR}/${CONFIG_FILE} and ${CONFIG_DIR}/${BASELINE_FILE} (${run.files.length} files read)`];
  for (const id of run.ran.filter((c) => c !== "waivers")) {
    lines.push(`  ${id.padEnd(16)} ${run.findings.filter((f) => f.check === id).length} findings recorded`);
  }
  const suggested = suggestOwnDomains(run.files.filter((f) => !f.isTest).flatMap((f) => f.code))
    .filter((d) => !ownDomains.includes(d));
  if (suggested.length) {
    lines.push("", `  These look like your own domains (several subdomains each): ${suggested.join(", ")}`,
      `  If they are, add them to "ownDomains" and run \`tidemark init --force --own-domain ${[...ownDomains, ...suggested].join(",")}\`.`);
  }
  lines.push("", "  Next: review the baseline as a list, commit .tidemark/ in its own PR, then add the Action to CI (docs/adopting.md).");
  return { code: 0, out: lines.join("\n") + "\n" };
}
