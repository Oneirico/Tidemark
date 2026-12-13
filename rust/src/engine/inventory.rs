//! Every file the run read, with its code lines (#70): totals across a
//! repository need every file, not only those holding a function or over a
//! limit. One object per file, so what else a file holds can join it.
use serde::Serialize;

use crate::checks::context::SourceFile;

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileEntry<'a> {
    /// Repository-relative, forward slashes.
    pub path: &'a str,
    /// The language pack that read it, for display.
    pub language: &'static str,
    pub test: bool,
    /// What `size` counts: non-blank lines, comments blanked.
    pub code_lines: u64,
}

/// One entry per file, in the order given (the run's: by path).
pub fn inventory(sources: &[SourceFile]) -> Vec<FileEntry<'_>> {
    sources
        .iter()
        .map(|f| FileEntry { path: &f.rel, language: f.pack.id, test: f.is_test, code_lines: f.code_lines() })
        .collect()
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::path::Path;

    use super::*;
    use crate::engine::config::{CheckSetting, load_config};
    use crate::engine::run::{RunOptions, RunResult, Tree, run_with};

    fn run(files: &[(&str, &str)], settings: Option<serde_json::Value>) -> RunResult {
        let tree: BTreeMap<String, Vec<u8>> =
            files.iter().map(|(k, v)| ((*k).to_owned(), v.as_bytes().to_vec())).collect();
        let root = Path::new("/tidemark-inventory-test-nowhere");
        let mut config = load_config(root).unwrap();
        config.exclude.push("generated/**".to_owned());
        if let Some(serde_json::Value::Object(settings)) = settings {
            config.checks.insert("size".to_owned(), CheckSetting::On { exclude: Vec::new(), settings });
        }
        run_with(root, config, Tree::Memory(&tree), &RunOptions::default()).unwrap()
    }

    const CONSTANTS: &str = "\"\"\"Limits.\"\"\"\n# the ceiling\nMAX = 3\n\nMIN = 1  # floor\n";

    #[test]
    fn a_file_without_a_function_is_counted_and_a_skipped_or_excluded_one_is_not() {
        let r = run(
            &[
                ("src/constants.py", CONSTANTS),
                ("src/a.test.js", "test('a', () => {});\n"),
                ("node_modules/dep/index.js", "export const x = 1;\n"),
                ("generated/out.js", "export const y = 2;\n"),
            ],
            None,
        );
        let got = inventory(&r.sources);
        let paths: Vec<&str> = got.iter().map(|e| e.path).collect();
        assert_eq!(paths, ["src/a.test.js", "src/constants.py"]);
        let constants = got.iter().find(|e| e.path == "src/constants.py").unwrap();
        assert_eq!(constants.code_lines, 2, "{constants:?}");
        assert!(!constants.test);
        assert!(got.iter().find(|e| e.path == "src/a.test.js").unwrap().test);
    }

    #[test]
    fn its_count_is_what_size_measures() {
        let r = run(&[("src/constants.py", CONSTANTS)], Some(serde_json::json!({ "maxFileLines": 1 })));
        let measured = r.findings.iter().find(|f| f.check == "size" && f.rule == "file").and_then(|f| f.measure);
        assert_eq!(measured, Some(inventory(&r.sources)[0].code_lines));
    }
}
