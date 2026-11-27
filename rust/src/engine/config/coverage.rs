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
    /// Which test ran each line (#106); without it the layer's padding is unmeasured.
    pub tests: Option<PerTest>,
}

/// A layer's per-test coverage, as its collector writes it.
#[derive(Clone, Debug, PartialEq)]
pub enum PerTest {
    /// coverage.py's JSON report with `--show-contexts`, one file or several.
    Contexts(Vec<String>),
    /// A directory of V8 coverage files, one per test, each naming its test.
    V8(String),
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
    let mut out = Layer { name: name.to_owned(), lcov: Vec::new(), end_to_end: false, tests: None };
    for (key, v) in fields {
        let here = format!("{at}.{key}");
        match key.as_str() {
            "lcov" => out.lcov = lcov(v, &here, errors),
            "tests" => out.tests = per_test(v, &here, errors),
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

/// `{"contexts": path(s)}` or `{"v8": directory}`: exactly one.
fn per_test(value: &Value, at: &str, errors: &mut Vec<String>) -> Option<PerTest> {
    let fields = value.as_object().filter(|f| f.len() == 1);
    let Some((key, v)) = fields.and_then(|f| f.iter().next()) else {
        errors.push(format!("{at}: must be {{\"contexts\": …}} or {{\"v8\": …}}"));
        return None;
    };
    match (key.as_str(), v) {
        ("contexts", _) => Some(PerTest::Contexts(lcov(v, &format!("{at}.contexts"), errors))),
        ("v8", Value::String(dir)) if !dir.is_empty() => Some(PerTest::V8(dir.clone())),
        ("v8", _) => {
            errors.push(format!("{at}.v8: must be a directory"));
            None
        }
        _ => {
            errors.push(format!("{at}.{key}: unknown setting"));
            None
        }
    }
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
        assert!(s.layers.iter().all(|l| l.tests.is_none()));
    }

    #[test]
    fn per_test_coverage_is_contexts_or_a_v8_directory() {
        let (s, errors) = read(json!({"layers": {
            "py": {"lcov": "p.info", "tests": {"contexts": "cov.json"}},
            "js": {"lcov": "j.info", "tests": {"v8": "coverage/tests"}}}}));
        assert!(errors.is_empty(), "{errors:?}");
        let tests: Vec<_> = s.layers.iter().map(|l| l.tests.clone()).collect();
        assert_eq!(
            tests,
            [Some(PerTest::V8("coverage/tests".to_owned())), Some(PerTest::Contexts(vec!["cov.json".to_owned()]))]
        );
        let (_, errors) = read(json!({"layers": {
            "a": {"lcov": "x", "tests": {}}, "b": {"lcov": "x", "tests": {"v8": ""}},
            "c": {"lcov": "x", "tests": {"sqlite": ".coverage"}}, "d": {"lcov": "x", "tests": {"contexts": []}}}}));
        for want in [
            "coverage.layers.a.tests: must be {\"contexts\": …} or {\"v8\": …}",
            "coverage.layers.b.tests.v8: must be a directory",
            "coverage.layers.c.tests.sqlite: unknown setting",
            "coverage.layers.d.tests.contexts: must name at least one file",
        ] {
            assert!(errors.iter().any(|e| e == want), "{want}: {errors:?}");
        }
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
