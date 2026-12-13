//! Every file the run read, with its code lines (#70): totals across a
//! repository need every file, not only those holding a function or over a
//! limit. One object per file, so what else a file holds can join it: its
//! classes (#71).
use serde::Serialize;

use crate::checks::context::{SourceFile, count_code};
use crate::lang::classes::classes_of;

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
    /// Every class-like type the file declares, in source order.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub classes: Vec<ClassEntry>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClassEntry {
    pub name: String,
    /// `record`, `exception`, `interface`, `enum` or `class`.
    pub kind: &'static str,
    pub methods: u64,
    /// The declaration's code lines, as `size` counts them; a Rust or Go
    /// type's `impl` blocks and methods are not in its declaration.
    pub code_lines: u64,
    /// 1-based: where the declaration begins.
    pub line: u32,
}

/// One entry per file, in the order given (the run's: by path).
pub fn inventory(sources: &[SourceFile]) -> Vec<FileEntry<'_>> {
    sources
        .iter()
        .map(|f| FileEntry {
            path: &f.rel,
            language: f.pack.id,
            test: f.is_test,
            code_lines: f.code_lines(),
            classes: classes(f),
        })
        .collect()
}

fn classes(file: &SourceFile) -> Vec<ClassEntry> {
    let Some(tree) = file.parsed().tree.as_ref() else { return Vec::new() };
    let code = file.code();
    classes_of(file.pack, tree, &file.text)
        .into_iter()
        .map(|c| ClassEntry {
            kind: c.kind.as_str(),
            methods: u64::try_from(c.methods).unwrap_or(u64::MAX),
            code_lines: count_code(code.get(c.span.start_line..=c.span.end_line).unwrap_or_default().iter()),
            line: u32::try_from(c.span.start_line.saturating_add(1)).unwrap_or(u32::MAX),
            name: c.name,
        })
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

    #[test]
    fn each_file_lists_its_classes_and_a_file_without_one_omits_the_key() {
        let store = "class Store:\n    # the items\n    items: list\n\n    def get(self):\n        return 1\n";
        let r = run(&[("src/store.py", store), ("src/constants.py", CONSTANTS)], None);
        let got = serde_json::to_value(inventory(&r.sources)).unwrap();
        assert!(got[0].get("classes").is_none(), "{got}");
        assert_eq!(
            got[1]["classes"],
            serde_json::json!([{ "name": "Store", "kind": "class", "methods": 1, "codeLines": 4, "line": 1 }])
        );
    }
}
