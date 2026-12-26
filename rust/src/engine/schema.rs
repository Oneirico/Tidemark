//! The JSON Schema of `.tidemark/config.json`, assembled from what each check
//! declares about its own settings. Printed by `tidemark schema` and checked in
//! as `schema/config.schema.json`; a test fails when the two differ.
use serde_json::{Map, Value, json};

use crate::checks::documents::Status;
use crate::checks::{self, Check};
use crate::engine::config::report_only_schema;

/// Where the committed schema is published.
/// Tidemark's own repository: where an adopter reads the docs of the version it runs.
pub const REPOSITORY: &str = "https://github.com/Oneirico/tidemark";
pub const SCHEMA_ID: &str = "https://github.com/Oneirico/tidemark/blob/main/schema/config.schema.json";

fn globs(description: &str) -> Value {
    json!({ "type": "array", "items": { "type": "string" }, "description": description })
}

/// `false`, `true`, or `exclude` and the check's own settings: what `load_config` accepts.
fn check_schema(check: &dyn Check) -> Value {
    let mut properties = Map::new();
    properties.insert("exclude".to_owned(), globs("Paths this check does not govern."));
    properties.extend(report_only_schema());
    if let Value::Object(own) = check.settings() {
        properties.extend(own);
    }
    json!({
        "anyOf": [
            { "const": false, "description": format!("Switch {} off.", check.id()) },
            { "const": true, "description": format!("Run {} with its defaults.", check.id()) },
            {
                "type": "object",
                "description": check.title(),
                "properties": properties,
                "additionalProperties": false,
            },
        ],
    })
}

fn sarif() -> Value {
    json!({
        "type": "object",
        "description": "Per imported tool (its SARIF driver name, lower-cased): severity overrides, paths to drop, and whether --accept-new may record its findings.",
        "additionalProperties": {
            "type": "object",
            "properties": {
                "severity": { "type": "object", "additionalProperties": { "enum": ["high", "medium", "low"] } },
                "exclude": globs("Paths whose results from this tool are dropped."),
                "noAccept": {
                    "type": "boolean",
                    "description": "Findings need fixing or a waiver; --accept-new does not record them. Default on for secret scanners.",
                },
            },
            "additionalProperties": false,
        },
    })
}

fn mutate() -> Value {
    let command = json!({
        "type": "object",
        "properties": {
            "tests": globs("Test files this command runs."),
            "run": {
                "type": "array",
                "items": { "type": "string" },
                "description": "The argv, no shell; {file} is the test file relative to cwd, e.g. [\"npx\", \"tsx\", \"--test\", \"{file}\"].",
            },
            "cwd": { "type": "string", "description": "Directory to run in, relative to the repository root. Default: the root." },
            "timeout": { "type": "number", "description": "Seconds before a run counts as killed (a hang is noticed). Default 300." },
        },
        "required": ["tests", "run"],
        "additionalProperties": false,
    });
    json!({
        "type": "object",
        "description": "How `tidemark mutate` runs one test file (#42). Read only by `mutate`; `check` never runs a process.",
        "properties": {
            "commands": {
                "type": "array",
                "description": "Per test path, the command that runs one test file; the first whose `tests` match is used.",
                "items": command,
            },
            "max": { "type": "number", "description": "Mutants per run, at most. Default 100." },
            "link": {
                "type": "array",
                "items": { "type": "string" },
                "description": "Directory names linked into the run's copy rather than copied, beside node_modules, .venv and the like.",
            },
        },
        "additionalProperties": false,
    })
}

fn documents() -> Value {
    let words = json!({ "type": "array", "items": { "type": "string" } });
    let statuses: Map<String, Value> = Status::ALL
        .iter()
        .map(|s| {
            let mut w = words.clone();
            if let Some(o) = w.as_object_mut() {
                let says = format!("Words that mean {}; they replace the default, \"{}\".", s.as_str(), s.as_str());
                o.insert("description".to_owned(), Value::String(says));
            }
            (s.as_str().to_owned(), w)
        })
        .collect();
    let decisions = json!({
        "type": "object",
        "description": "Decision records (ADRs).",
        "properties": {
            "files": globs("The decision records."),
            "number": {
                "type": "string",
                "description": "A regular expression over a record's file name whose one group is its number: two records with one number collide.",
            },
            "statusField": {
                "type": "string",
                "description": "The front-matter key or `**Key:**` line that holds a record's status. Default \"Status\" (matched ignoring case).",
            },
            "statuses": {
                "type": "object",
                "description": "Per class, the words a status starts with. A status takes the class of the longest word it starts with, ignoring case.",
                "properties": statuses,
                "additionalProperties": false,
            },
        },
        "required": ["files"],
        "additionalProperties": false,
    });
    let changes = json!({
        "type": "object",
        "description": "Spec changes kept in a folder each until they are archived.",
        "properties": {
            "dirs": globs("A live change's folder. A folder holding archived changes is not one."),
            "archived": globs("An archived change's folder."),
            "deltas": globs("Inside a change's folder, the files that change a spec."),
        },
        "required": ["dirs"],
        "additionalProperties": false,
    });
    let homes = json!({
        "type": "object",
        "description": "Where Markdown may live (#88): a closed list. `doc-homes` fails Markdown anywhere else, and `tidemark hook write` refuses to create it. Absent, Markdown may live anywhere.",
        "properties": {
            "files": globs("Where a person writes Markdown: folders and files."),
            "generated": globs("Markdown a generator writes, allowed where it lands."),
        },
        "required": ["files"],
        "additionalProperties": false,
    });
    json!({
        "type": "object",
        "description": "Which Markdown files are decision records, specs and changes (#86), and where Markdown may live (#88). Read by the document checks; absent, they have nothing to read.",
        "properties": {
            "decisions": decisions,
            "specs": globs("The specs: the current truth a change is folded into."),
            "changes": changes,
            "homes": homes,
        },
        "additionalProperties": false,
    })
}

fn coverage() -> Value {
    let layer = json!({
        "type": "object",
        "properties": {
            "lcov": {
                "anyOf": [{ "type": "string" }, { "type": "array", "items": { "type": "string" }, "minItems": 1 }],
                "description": "The LCOV file(s) this layer's CI run wrote, relative to the repository root. Each must exist.",
            },
            "tests": {
                "oneOf": [
                    {
                        "type": "object",
                        "properties": { "contexts": {
                            "anyOf": [{ "type": "string" }, { "type": "array", "items": { "type": "string" }, "minItems": 1 }],
                            "description": "coverage.py's JSON report(s), written by `coverage json --show-contexts` from a run with --cov-context=test.",
                        } },
                        "required": ["contexts"],
                        "additionalProperties": false,
                    },
                    {
                        "type": "object",
                        "properties": { "v8": {
                            "type": "string",
                            "minLength": 1,
                            "description": "A directory of V8 coverage files, one per test: {\"test\": \"<file>::<name>\", \"result\": [...]}.",
                        } },
                        "required": ["v8"],
                        "additionalProperties": false,
                    },
                ],
                "description": "Which test ran each line (#106): code only assertion-free tests run is reported as padded. Without it the layer's padding is unmeasured.",
            },
            "endToEnd": {
                "type": "boolean",
                "description": "Drives the product from outside (a browser, a campaign): code only such layers run is reported as covered only end to end. Default false.",
            },
        },
        "required": ["lcov"],
        "additionalProperties": false,
    });
    json!({
        "type": "object",
        "description": "Test layers' LCOV, read with --coverage (#92): code no layer runs, or only end-to-end layers do, is ratcheted; per-module shares go in the JSON report.",
        "properties": {
            "layers": {
                "type": "object",
                "description": "Per layer, in the repository's own words (unit, integration, e2e, campaign): its LCOV.",
                "additionalProperties": layer,
            },
            "files": globs("Source the layers should cover: a file here that no LCOV names is covered by no layer."),
            "exclude": globs("Source no layer is asked to cover."),
        },
        "additionalProperties": false,
    })
}

/// The whole schema. serde_json's map is sorted here, so keys print in
/// alphabetical order; JSON Schema does not depend on it.
fn impact() -> Value {
    let rule = json!({
        "type": "object",
        "properties": {
            "name": { "type": "string", "minLength": 1, "description": "Named in the map beside each test it adds." },
            "when": globs("Changed paths that set the rule off."),
            "tests": globs("Test files in the tree the rule adds to the map."),
            "suites": {
                "type": "array",
                "items": { "type": "string" },
                "description": "Suite names passed through to the consumer, which defines what each runs.",
            },
            "because": { "type": "string", "description": "Why the link holds; for the reader of the file." },
        },
        "required": ["name", "when"],
        "anyOf": [{ "required": ["tests"] }, { "required": ["suites"] }],
        "additionalProperties": false,
    });
    json!({
        "type": "object",
        "description": "`tidemark impact` (#54, ADR-0006): the change map. Read only by `impact`; nothing gates on it.",
        "properties": {
            "tests": globs("Test files by their own names: where the walk from a changed file stops. Extends the defaults (*.test.*, *.spec.*, test_*.py, *_test.py); start with \"!defaults\" to replace them. A helper in a test folder is walked through, not stopped at."),
            "roots": globs("Directories bare imports resolve against, beside those the manifests name (a pyproject.toml's src layout), e.g. \"src\"."),
            "rules": {
                "type": "array",
                "description": "Links that are not imports: a change matching `when` adds `tests` and `suites` to the map, tagged with the rule.",
                "items": rule,
            },
            "tiers": {
                "type": "object",
                "description": "From how many files importing a changed file each tier of the map's `radius` starts (#203); below `low` the tier is `none`. A key left out keeps its default. They must rise: low < medium < high.",
                "properties": {
                    "low": { "type": "integer", "minimum": 1, "default": 1 },
                    "medium": { "type": "integer", "minimum": 1, "default": 5 },
                    "high": { "type": "integer", "minimum": 1, "default": 20 },
                },
                "additionalProperties": false,
            },
        },
        "additionalProperties": false,
    })
}

pub fn config_schema() -> Value {
    let checks: Map<String, Value> = checks::all().iter().map(|c| (c.id().to_owned(), check_schema(*c))).collect();
    json!({
        "$schema": "https://json-schema.org/draft/2020-12/schema",
        "$id": SCHEMA_ID,
        "title": "Tidemark configuration",
        "type": "object",
        "properties": {
            "$schema": { "type": "string" },
            "ownDomains": globs("The organisation's own domains: a literal one in code is a deploy's address baked in."),
            "exclude": globs("Paths never read. Extends the defaults; start with \"!defaults\" to replace them."),
            "tests": globs("Paths that are tests. Extends the defaults; start with \"!defaults\" to replace them."),
            "tooling": globs("Paths that run on an operator's box, not in the product: findings there drop one severity."),
            "enter": globs("Folders the walk enters though their name is skipped by default (`coverage`, `build`, `vendor`, …): a source module of that name. A folder skipped by default beneath one is still skipped unless named too."),
            "checks": { "type": "object", "properties": checks, "additionalProperties": false },
            "sarif": sarif(),
            "mutate": mutate(),
            "coverage": coverage(),
            "documents": documents(),
            "impact": impact(),
            "baseline": {
                "type": "object",
                "description": "How `check` treats the committed mark (.tidemark/baseline.json).",
                "properties": {
                    "strict": {
                        "type": "boolean",
                        "default": false,
                        "description": "Fail `check` while an entry that fell (debt paid, a file deleted) is still recorded at its old value, so the slack a fix left cannot be spent again; `tidemark baseline` lowers it (#87). Same as `check --strict`.",
                    },
                },
                "additionalProperties": false,
            },
            "packages": globs("Monorepos: package folders (`*` matches one folder name) whose own .tidemark/config.json sets checks for the files beneath it, inheriting the rest. A package config holds only `checks`, and only checks that read one file at a time."),
        },
        "additionalProperties": false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_check_has_an_entry_and_nothing_else_does() {
        let schema = config_schema();
        let entries = schema["properties"]["checks"]["properties"].as_object().unwrap();
        let ids: Vec<&str> = checks::all().iter().map(|c| c.id()).collect();
        assert_eq!(
            entries.keys().map(String::as_str).collect::<std::collections::BTreeSet<_>>(),
            ids.into_iter().collect()
        );
        let size = &entries["size"]["anyOf"][2]["properties"];
        assert!(size.get("exclude").is_some() && size.get("maxFileLines").is_some());
    }
}
