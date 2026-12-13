//! A check says what it accepts twice: `validate` (what a run enforces) and
//! `settings()` (what `tidemark schema` prints, and an editor completes). These
//! tests hold the two together, so neither can drift:
//!
//! - a value the schema accepts for every setting at once, `validate` accepts;
//! - a value of the wrong type for any one setting, `validate` refuses;
//! - every key `validate` knows is in the schema, at the same place: each word
//!   quoted in the check's source is tried where the schema has an object, and
//!   `validate` must call it unknown unless the schema names it there.
use std::path::Path;

use regex::Regex;
use serde_json::{Map, Value, json};

use super::{Check, all, by_id};

/// A value `schema` accepts, with every property filled in.
fn sample(schema: &Value) -> Value {
    if let Some(first) = schema.get("enum").and_then(|e| e.get(0)).or_else(|| schema.get("const")) {
        return first.clone();
    }
    match schema.get("type").and_then(Value::as_str) {
        Some("string") => json!("x"),
        Some("integer") => json!(schema.get("minimum").and_then(Value::as_u64).unwrap_or(1)),
        Some("number") => json!(1),
        Some("boolean") => json!(true),
        Some("array") => {
            let n = schema.get("minItems").and_then(Value::as_u64).unwrap_or(1).max(1);
            Value::Array(schema.get("items").map(sample).into_iter().cycle().take(n as usize).collect())
        }
        _ => match schema.get("properties").and_then(Value::as_object) {
            Some(props) => {
                let mut out: Map<String, Value> = props.iter().map(|(k, s)| (k.clone(), sample(s))).collect();
                // A property present narrows others (`dependentSchemas`): honour it.
                for (_, narrowed) in schema.get("dependentSchemas").and_then(Value::as_object).into_iter().flatten() {
                    out.extend(sample(narrowed).as_object().into_iter().flatten().map(|(k, v)| (k.clone(), v.clone())));
                }
                Value::Object(out)
            }
            None => Value::Null,
        },
    }
}

/// A value of another type than `schema`'s, or below its minimum.
fn wrong(schema: &Value) -> Value {
    if let Some(min) = schema.get("minimum").and_then(Value::as_u64).filter(|m| *m > 0) {
        return json!(min - 1);
    }
    match schema.get("type").and_then(Value::as_str) {
        Some("string") => json!(1),
        Some(_) => json!("x"),
        None => json!("not one of them"),
    }
}

/// `sample(schema)` with `probe` added to one of its objects, once per object.
fn probed(schema: &Value, probe: &str) -> Vec<Value> {
    let base = sample(schema);
    let mut out = Vec::new();
    if let Some(props) = schema.get("properties").and_then(Value::as_object) {
        if !props.contains_key(probe) {
            let mut with = base.clone();
            with[probe] = Value::Null;
            out.push(with);
        }
        for (key, inner) in props {
            for v in probed(inner, probe) {
                let mut with = base.clone();
                with[key.as_str()] = v;
                out.push(with);
            }
        }
    }
    if let Some(items) = schema.get("items") {
        out.extend(probed(items, probe).into_iter().map(|v| json!([v])));
    }
    out
}

/// Every word in quotes in the check's module and its submodules.
fn quoted(check: &dyn Check) -> Vec<String> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/checks");
    let name = check.id().replace('-', "_");
    let mut paths = vec![dir.join(format!("{name}.rs"))];
    if let Ok(entries) = std::fs::read_dir(dir.join(&name)) {
        paths.extend(entries.flatten().map(|e| e.path()));
    }
    let word = Regex::new(r#""([A-Za-z][A-Za-z0-9_]*)""#).unwrap();
    let mut out: Vec<String> = paths
        .iter()
        .filter_map(|p| std::fs::read_to_string(p).ok())
        .flat_map(|text| word.captures_iter(&text).map(|c| c[1].to_owned()).collect::<Vec<_>>())
        .collect();
    out.sort();
    out.dedup();
    out
}

fn object(v: Value) -> Map<String, Value> {
    match v {
        Value::Object(m) => m,
        other => panic!("not an object: {other}"),
    }
}

/// Where `settings` (a check's `settings()`) and `validate` part.
fn disagreements(check: &dyn Check, settings: &Value) -> Vec<String> {
    let schema = json!({ "type": "object", "properties": settings });
    let full = object(sample(&schema));
    let mut out = Vec::new();
    if let Err(e) = check.validate(&full) {
        out.push(format!("refuses what its schema accepts, {}: {e}", Value::Object(full.clone())));
    }
    for (key, inner) in settings.as_object().into_iter().flatten() {
        let mut bad = full.clone();
        bad.insert(key.clone(), wrong(inner));
        if check.validate(&bad).is_ok() {
            out.push(format!("accepts {key}: {}, which its schema refuses", bad[key.as_str()]));
        }
    }
    for probe in quoted(check) {
        for v in probed(&schema, &probe) {
            match check.validate(&object(v.clone())) {
                Err(e) if e.contains("unknown") && e.contains(probe.as_str()) => {}
                _ => out.push(format!("knows `{probe}` where its schema does not: {v}")),
            }
        }
    }
    out
}

#[test]
fn every_check_validates_what_its_schema_says() {
    for check in all() {
        let found = disagreements(*check, &check.settings());
        assert!(found.is_empty(), "{}:\n{}", check.id(), found.join("\n"));
    }
}

#[test]
fn a_schema_missing_a_setting_validate_accepts_fails() {
    let size = by_id("size").unwrap();
    let mut settings = size.settings();
    settings.as_object_mut().unwrap().remove("maxFunctionLines");
    let found = disagreements(size, &settings);
    assert!(found.iter().any(|f| f.contains("`maxFunctionLines`")), "{found:?}");
}

#[test]
fn a_schema_missing_a_nested_setting_fails() {
    let layers = by_id("layers").unwrap();
    let mut settings = layers.settings();
    settings["rules"]["items"]["properties"].as_object_mut().unwrap().remove("because");
    let found = disagreements(layers, &settings);
    assert!(found.iter().any(|f| f.contains("`because`")), "{found:?}");
}

#[test]
fn a_schema_naming_a_setting_validate_refuses_fails() {
    let size = by_id("size").unwrap();
    let mut settings = size.settings();
    settings["maxFileLength"] = json!({ "type": "integer" });
    assert!(!disagreements(size, &settings).is_empty());
}

#[test]
fn a_schema_looser_than_validate_fails() {
    let complexity = by_id("complexity").unwrap();
    let mut settings = complexity.settings();
    settings["tests"] = json!({ "type": "string" });
    assert!(!disagreements(complexity, &settings).is_empty());
}
