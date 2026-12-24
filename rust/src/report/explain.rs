//! One check explained, as text (#156).
use serde_json::{Map, Value};

use crate::engine::explain::{Accept, Explained, Settings};
use crate::engine::schema::REPOSITORY;

/// `version` pins the link to the docs of the Tidemark that answers.
pub fn explained_text(e: &Explained, version: &str) -> String {
    let mut out = format!("{} — {}\n{}\n", e.id, e.title, e.description);
    if let Some(reads) = &e.reads {
        out.push_str(&format!("\nReads: {reads}.\n"));
    }
    if let Some(settings) = &e.settings {
        out.push_str(&settings_text(settings, e.native));
    }
    out.push('\n');
    if e.waivable {
        out.push_str(&format!(
            "Fix the code first; a deliberate exception takes a comment on the finding's line, or alone on the line above:\n  \
             tidemark: allow {id} <reason>\n  \
             tidemark: allow {id} until <YYYY-MM-DD> <reason>\n\
             The reason is required. A finding shown with no line number has nowhere to put one.\n",
            id = e.id
        ));
    }
    out.push_str(accept_text(e.accept));
    out.push_str(&format!("\nMore: {REPOSITORY}/blob/v{version}/docs/{}\n", e.page));
    out
}

fn accept_text(accept: Accept) -> &'static str {
    match accept {
        Accept::Yes => "`tidemark baseline --accept-new` records a new one as debt, in a diff a reviewer reads.\n",
        Accept::ByMutate => {
            "`tidemark mutate --record --accept-new` records a new one as debt, in a diff a reviewer reads.\n"
        }
        Accept::NotHigh => {
            "Once there is a baseline, `tidemark baseline --accept-new` does not record a new high one: fix it, or waive it.\n"
        }
        Accept::Never => {
            "Once there is a baseline, `tidemark baseline --accept-new` does not record a new one unless `noAccept` is false: fix it, or waive it.\n"
        }
    }
}

fn settings_text(settings: &Settings, native: bool) -> String {
    let at = &settings.at;
    let mut out = if settings.own.is_empty() {
        format!("\nSettings: none of its own (`{at}` in .tidemark/config.json).\n")
    } else {
        format!("\nSettings, under `{at}` in .tidemark/config.json:\n")
    };
    describe(&settings.own, &[], 1, &mut out);
    if native {
        out.push_str(
            "  As every check: `exclude`, `mode` and `until`; `false` in place of the settings switches it off.\n",
        );
    }
    out
}

/// Each setting on a line, and beneath it those of the objects it holds.
fn describe(properties: &Map<String, Value>, required: &[Value], depth: usize, out: &mut String) {
    let pad = "  ".repeat(depth);
    for (name, schema) in properties {
        let must = if required.iter().any(|r| r == name) { ", required" } else { "" };
        let says = schema.get("description").and_then(Value::as_str).map(|d| format!(": {d}")).unwrap_or_default();
        // Most defaults are in the description; one that is in neither is not known here.
        let default = schema.get("default").map(|d| format!(" Default: {}.", plain(d))).unwrap_or_default();
        out.push_str(&format!("{pad}{name} ({}{must}){says}{default}\n", kind(schema)));
        for (inner, required) in held(schema) {
            describe(inner, required, depth + 1, out);
        }
    }
}

/// The properties, and the required ones, of the objects a setting holds:
/// itself, a list's entries, a map's values, or each way one may be written,
/// none of whose properties is required of the others.
fn held(schema: &Value) -> Vec<(&Map<String, Value>, &[Value])> {
    let object = [Some(schema), schema.get("items"), schema.get("additionalProperties")]
        .into_iter()
        .flatten()
        .find(|s| s.get("properties").is_some());
    if let Some((inner, object)) = object.and_then(|o| Some((o.get("properties")?.as_object()?, o))) {
        let required = object.get("required").and_then(Value::as_array);
        return vec![(inner, required.map(Vec::as_slice).unwrap_or_default())];
    }
    let ways = ways(schema).into_iter().flatten();
    ways.filter_map(|w| w.get("properties")?.as_object()).map(|inner| (inner, [].as_slice())).collect()
}

fn ways(schema: &Value) -> Option<&Vec<Value>> {
    schema.get("anyOf").or_else(|| schema.get("oneOf")).and_then(Value::as_array)
}

/// A value as a person writes it in a sentence: strings in quotes, a list without brackets.
fn plain(value: &Value) -> String {
    match value.as_array() {
        Some(list) => list.iter().map(Value::to_string).collect::<Vec<_>>().join(", "),
        None => value.to_string(),
    }
}

/// What a setting takes, in words.
fn kind(schema: &Value) -> String {
    if let Some(one) = schema.get("const") {
        return plain(one);
    }
    if let Some(any) = schema.get("enum") {
        return format!("one of {}", plain(any));
    }
    if let Some(ways) = ways(schema) {
        let mut kinds: Vec<String> = ways.iter().map(kind).collect();
        kinds.dedup();
        return kinds.join(" or ");
    }
    match schema.get("type").and_then(Value::as_str) {
        Some("array") => format!("list of {}", schema.get("items").map_or_else(|| "values".to_owned(), items)),
        Some("integer") => format!("whole number{}", bounds(schema)),
        Some("number") => format!("number{}", bounds(schema)),
        Some("boolean") => "true or false".to_owned(),
        Some("object") => match schema.pointer("/additionalProperties/enum") {
            Some(any) => format!("object, each value one of {}", plain(any)),
            None => "object".to_owned(),
        },
        Some(other) => other.to_owned(),
        None => "value".to_owned(),
    }
}

fn items(schema: &Value) -> String {
    match schema.get("type").and_then(Value::as_str) {
        Some(one @ ("string" | "object")) => format!("{one}s"),
        _ => kind(schema),
    }
}

fn bounds(schema: &Value) -> String {
    [("minimum", "at least"), ("exclusiveMinimum", "above"), ("maximum", "at most")]
        .iter()
        .filter_map(|(key, word)| schema.get(key).map(|n| format!(", {word} {n}")))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::explain::explain;
    use serde_json::json;

    fn text(id: &str) -> String {
        explained_text(&explain(id).unwrap(), "1.2.3")
    }

    #[test]
    fn a_setting_shows_its_default_when_the_schema_has_one_and_is_silent_when_it_has_none() {
        let own = json!({
            "a": { "type": "integer", "minimum": 1, "default": 50, "description": "The fewest." },
            "b": { "type": "array", "items": { "type": "string" }, "default": ["x", "y"] },
            "c": { "type": "boolean", "description": "On or off." },
        });
        let settings = Settings { at: "checks.x".to_owned(), own: own.as_object().unwrap().clone() };
        let want = "\nSettings, under `checks.x` in .tidemark/config.json:\n  \
                    a (whole number, at least 1): The fewest. Default: 50.\n  \
                    b (list of strings) Default: \"x\", \"y\".\n  \
                    c (true or false): On or off.\n";
        assert_eq!(settings_text(&settings, false), want);
    }

    #[test]
    fn a_check_says_its_defaults_waiver_and_page() {
        let out = text("size");
        assert!(out.starts_with("size — "), "{out}");
        for part in [
            "\n  maxFileLines (whole number, at least 1): Code lines a file may have (default 400).\n",
            "\n  tidemark: allow size <reason>\n",
            "`tidemark baseline --accept-new` records",
            "/blob/v1.2.3/docs/checks.md\n",
        ] {
            assert!(out.contains(part), "{part}: {out}");
        }
    }

    #[test]
    fn the_objects_a_setting_holds_are_described_beneath_it() {
        let out = text("layers");
        assert!(
            out.contains("\n  rules (list of objects)") && out.contains("\n    forbid (list of strings, required)")
        );
        let out = text("coverage");
        assert!(out.contains("\n    lcov (string or list of strings, required): "), "{out}");
        assert!(
            out.contains("\n      contexts (string or list of strings): ") && out.contains("\n      v8 (string): ")
        );
        assert!(text("sarif:ruff").contains("severity (object, each value one of \"high\", \"medium\", \"low\")"));
    }

    #[test]
    fn what_no_comment_waives_and_accept_new_leaves_out_is_said() {
        assert!(!text("mutation").contains("tidemark: allow"));
        assert!(text("hidden-unicode").contains("does not record a new high one"));
        assert!(text("sarif:gitleaks").contains("unless `noAccept` is false"));
        assert!(!text("sarif:ruff").contains("does not record a new one"));
    }
}
