//! `coverage` (#92): the adopter's test layers, each an LCOV file its CI
//! wrote. Tidemark runs no test: `--coverage` only reads what is named here.
use serde_json::Value;

use super::strings;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct CoverageSettings {
    /// By name: the order the report lists them in.
    pub layers: Vec<Layer>,
    /// Source the layers are meant to cover: a file here that no LCOV names
    /// is covered by no layer, not left out (a collector that never loaded it).
    pub files: Vec<String>,
    /// Source no layer is asked to cover.
    pub exclude: Vec<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Layer {
    /// The adopter's own word: `unit`, `integration`, `e2e`, `campaign`.
    pub name: String,
    /// LCOV files, relative to the repository root; each must exist.
    pub lcov: Vec<String>,
    /// Drives the product from outside (a browser, a campaign): code only
    /// such a layer reaches is covered only end to end.
    pub end_to_end: bool,
}

pub(super) fn read_coverage(value: &Value, errors: &mut Vec<String>) -> CoverageSettings {
    let mut out = CoverageSettings::default();
    let Some(fields) = value.as_object() else {
        errors.push("coverage: must be an object".to_owned());
        return out;
    };
    for (key, v) in fields {
        let at = format!("coverage.{key}");
        match key.as_str() {
            "layers" => out.layers = layers(v, errors),
            "files" => out.files = strings(v, &at, errors),
            "exclude" => out.exclude = strings(v, &at, errors),
            _ => errors.push(format!("{at}: unknown setting")),
        }
    }
    out
}

fn layers(value: &Value, errors: &mut Vec<String>) -> Vec<Layer> {
    let Some(entries) = value.as_object() else {
        errors.push("coverage.layers: must be an object".to_owned());
        return Vec::new();
    };
    entries.iter().filter_map(|(name, v)| layer(name, v, errors)).collect()
}

fn layer(name: &str, value: &Value, errors: &mut Vec<String>) -> Option<Layer> {
    let at = format!("coverage.layers.{name}");
    if name.is_empty() || name.contains(['|', '/']) {
        errors.push(format!("{at}: a layer's name must be a word"));
        return None;
    }
    let Some(fields) = value.as_object() else {
        errors.push(format!("{at}: must be an object"));
        return None;
    };
    let mut out = Layer { name: name.to_owned(), lcov: Vec::new(), end_to_end: false };
    for (key, v) in fields {
        let here = format!("{at}.{key}");
        match key.as_str() {
            "lcov" => out.lcov = lcov(v, &here, errors),
            "endToEnd" => match v.as_bool() {
                Some(b) => out.end_to_end = b,
                None => errors.push(format!("{here}: must be a boolean")),
            },
            _ => errors.push(format!("{here}: unknown setting")),
        }
    }
    if out.lcov.is_empty() && !fields.contains_key("lcov") {
        errors.push(format!("{at}.lcov: required"));
    }
    Some(out)
}

/// One path or a list of them; never empty: a layer with no file measures nothing.
fn lcov(value: &Value, at: &str, errors: &mut Vec<String>) -> Vec<String> {
    let paths = match value {
        Value::String(s) => vec![s.clone()],
        other => strings(other, at, errors),
    };
    if paths.is_empty() && value.is_array() {
        errors.push(format!("{at}: must name at least one file"));
    }
    paths
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn read(v: Value) -> (CoverageSettings, Vec<String>) {
        let mut errors = Vec::new();
        (read_coverage(&v, &mut errors), errors)
    }

    #[test]
    fn layers_come_by_name_and_take_one_path_or_several() {
        let (s, errors) = read(json!({"layers": {
            "unit": {"lcov": "u.info"}, "e2e": {"lcov": ["a.info", "b.info"], "endToEnd": true}},
            "files": ["src/**"], "exclude": ["gen/**"]}));
        assert!(errors.is_empty(), "{errors:?}");
        let names: Vec<_> = s.layers.iter().map(|l| (l.name.as_str(), l.lcov.len(), l.end_to_end)).collect();
        assert_eq!(names, [("e2e", 2, true), ("unit", 1, false)]);
        assert_eq!((s.files, s.exclude), (vec!["src/**".to_owned()], vec!["gen/**".to_owned()]));
    }

    #[test]
    fn a_misspelt_or_empty_setting_is_refused() {
        let (_, errors) = read(json!({"layerz": {}, "layers": {
            "a": {}, "b": {"lcov": []}, "c": {"lcov": "x", "endtoend": true}, "d": {"lcov": "x", "endToEnd": 1},
            "e/f": {"lcov": "x"}}}));
        for want in [
            "coverage.layerz: unknown setting",
            "coverage.layers.a.lcov: required",
            "coverage.layers.b.lcov: must name at least one file",
            "coverage.layers.c.endtoend: unknown setting",
            "coverage.layers.d.endToEnd: must be a boolean",
            "coverage.layers.e/f: a layer's name must be a word",
        ] {
            assert!(errors.iter().any(|e| e == want), "{want}: {errors:?}");
        }
        assert_eq!(read(json!([])).1, ["coverage: must be an object"]);
    }
}
