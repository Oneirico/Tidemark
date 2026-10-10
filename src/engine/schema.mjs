// The schema of `.tidemark/config.json`, assembled from what each check
// declares about its own settings. Printed by `tidemark schema` and checked in
// as `schema/config.schema.json` — a test fails when the two differ.
import { CHECKS } from "../checks/index.mjs";

export const SCHEMA_ID = "https://github.com/Oneirico/tidemark/blob/main/schema/config.schema.json";

const globs = (description) => ({ type: "array", items: { type: "string" }, description });

// Every check accepts `exclude`; each adds its own settings beside it.
function checkSchema(check) {
  const own = check.settings ?? {};
  return {
    anyOf: [
      { const: false, description: `Switch ${check.id} off.` },
      {
        type: "object",
        description: check.title,
        properties: { exclude: globs("Paths this check does not govern."), ...own },
        additionalProperties: false,
      },
    ],
  };
}

export function configSchema() {
  return {
    $schema: "https://json-schema.org/draft/2020-12/schema",
    $id: SCHEMA_ID,
    title: "Tidemark configuration",
    type: "object",
    properties: {
      $schema: { type: "string" },
      ownDomains: globs("The organisation's own domains: a literal one in code is a deploy's address baked in."),
      exclude: globs("Paths never read. Extends the defaults; start with \"!defaults\" to replace them."),
      tests: globs("Paths that are tests. Extends the defaults; start with \"!defaults\" to replace them."),
      tooling: globs("Paths that run on an operator's box, not in the product: findings there drop one severity."),
      sarif: {
        type: "object",
        description: "Per imported tool (its SARIF driver name, lower-cased): severity overrides, paths to drop, and whether --accept-new may record its findings.",
        additionalProperties: {
          type: "object",
          properties: {
            severity: { type: "object", additionalProperties: { enum: ["high", "medium", "low"] } },
            exclude: globs("Paths whose results from this tool are dropped."),
            noAccept: { type: "boolean", description: "Findings need fixing or a waiver; --accept-new does not record them. Default on for secret scanners." },
          },
          additionalProperties: false,
        },
      },
      checks: {
        type: "object",
        properties: Object.fromEntries(CHECKS.map((c) => [c.id, checkSchema(c)])),
        additionalProperties: false,
      },
    },
    additionalProperties: false,
  };
}
