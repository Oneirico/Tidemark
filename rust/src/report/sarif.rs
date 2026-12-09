//! SARIF 2.1.0 for code scanning. Other tools read it (Oneirico's own among them), so
//! its shape follows what the JavaScript wrote.
use std::collections::HashMap;

use serde_json::{Value, json};

use super::View;
use crate::checks::by_id;
use crate::checks::finding::{Finding, Severity};
use crate::engine::schema::REPOSITORY;

fn level(s: Severity) -> &'static str {
    match s {
        Severity::High => "error",
        Severity::Medium => "warning",
        Severity::Low => "note",
    }
}

fn rule_of(f: &Finding) -> Value {
    let id = format!("{}/{}", f.check, f.rule);
    let check = by_id(&f.check);
    json!({
        "id": id,
        "name": id,
        "shortDescription": { "text": check.map_or(f.check.as_str(), |c| c.title()) },
        "fullDescription": { "text": check.map_or(f.check.as_str(), |c| c.description()) },
    })
}

fn result_of(f: &Finding, index: usize) -> Value {
    let mut physical = json!({ "artifactLocation": { "uri": f.file } });
    if let (true, Some(o)) = (f.line > 0, physical.as_object_mut()) {
        o.insert("region".to_owned(), json!({ "startLine": f.line }));
    }
    json!({
        "ruleId": format!("{}/{}", f.check, f.rule),
        "ruleIndex": index,
        "level": level(f.severity),
        "message": { "text": f.message },
        "baselineState": if f.is_new() { "new" } else { "unchanged" },
        "locations": [{ "physicalLocation": physical }],
        "partialFingerprints": { "tidemark": f.baseline_key() },
    })
}

pub fn sarif(view: &View) -> String {
    let mut rules = Vec::new();
    let mut index: HashMap<String, usize> = HashMap::new();
    let mut results = Vec::new();
    for f in view.findings {
        let id = format!("{}/{}", f.check, f.rule);
        let at = *index.entry(id).or_insert_with(|| {
            rules.push(rule_of(f));
            rules.len() - 1
        });
        results.push(result_of(f, at));
    }
    let doc = json!({
        "$schema": "https://json.schemastore.org/sarif-2.1.0.json",
        "version": "2.1.0",
        "runs": [{
            "tool": { "driver": {
                "name": "tidemark",
                "version": view.version,
                "informationUri": REPOSITORY,
                "rules": rules,
            } },
            "results": results,
        }],
    });
    serde_json::to_string_pretty(&doc).unwrap_or_else(|_| "{}".to_owned()) + "\n"
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::super::fixture::{finding, view};
    use super::*;

    #[test]
    fn one_rule_per_check_rule_and_a_result_per_finding() {
        let fs = [finding(Severity::High, "a.js", 2, true), finding(Severity::Low, "b.js", 0, false)];
        let (ran, waived) = (vec!["parse".to_owned()], BTreeMap::new());
        let v: Value = serde_json::from_str(&sarif(&view(&fs, &ran, &waived, false))).unwrap();
        assert_eq!(v["version"], "2.1.0");
        let run = &v["runs"][0];
        assert_eq!(run["tool"]["driver"]["name"], "tidemark");
        assert_eq!(run["tool"]["driver"]["version"], "0.5.0");
        let rules = run["tool"]["driver"]["rules"].as_array().unwrap();
        assert_eq!(rules.len(), 1);
        assert_eq!(rules[0]["id"], "parse/syntax");
        assert_eq!(rules[0]["shortDescription"]["text"], "Files that do not parse");
        let r = &run["results"];
        assert_eq!(r[0]["level"], "error");
        assert_eq!(r[0]["ruleIndex"], 0);
        assert_eq!(r[0]["baselineState"], "new");
        assert_eq!(r[0]["locations"][0]["physicalLocation"]["region"]["startLine"], 2);
        assert_eq!(r[0]["partialFingerprints"]["tidemark"], "parse|syntax|a.js|a.js");
        assert_eq!(r[1]["level"], "note");
        assert_eq!(r[1]["baselineState"], "unchanged");
        assert!(r[1]["locations"][0]["physicalLocation"].get("region").is_none());
    }

    #[test]
    fn an_imported_driver_is_described_by_its_own_name() {
        let mut f = finding(Severity::Medium, "a.yml", 1, false);
        "sarif:other".clone_into(&mut f.check);
        let (fs, ran, waived) = ([f], vec![], BTreeMap::new());
        let v: Value = serde_json::from_str(&sarif(&view(&fs, &ran, &waived, false))).unwrap();
        assert_eq!(v["runs"][0]["tool"]["driver"]["rules"][0]["fullDescription"]["text"], "sarif:other");
    }
}
