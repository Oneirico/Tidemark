use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};

use super::*;
use crate::checks::finding::Scope;
use crate::lang::pack_of;

fn run(files: &[(&str, &str)], settings: Value) -> Vec<Finding> {
    let files: Vec<SourceFile> = files
        .iter()
        .map(|(rel, text)| {
            let pack = pack_of(rel).unwrap();
            let is_test = rel.contains(".test.") || rel.starts_with("test/");
            SourceFile::new(PathBuf::from(rel), (*rel).to_owned(), pack, is_test, Scope::Runtime, (*text).to_owned())
        })
        .collect();
    let ctx = Ctx { root: Path::new("."), files: &files };
    let settings: Map<String, Value> = settings.as_object().unwrap().clone();
    Size.validate(&settings).unwrap();
    Size.run(&ctx, &settings)
        .into_iter()
        .filter_map(|o| match o {
            Output::Finding(f) => Some(f),
            Output::Floor { .. } => None,
        })
        .collect()
}

fn got(fs: &[Finding]) -> Vec<String> {
    fs.iter().map(|f| format!("{}:{}:{}", f.rule, f.key, f.measure.unwrap())).collect()
}

#[test]
fn a_long_python_function_and_an_over_limit_file_are_measured_findings() {
    let body: Vec<String> = (0..6).map(|i| format!("    x{i} = {i}")).collect();
    let text = format!("def long():\n{}\n\ndef short():\n    return 1\n", body.join("\n"));
    let fs = run(&[("a.py", &text)], json!({ "maxFunctionLines": 4, "maxFileLines": 5 }));
    assert_eq!(got(&fs), ["file:file:9", "function:long:7"]);
    assert_eq!((fs[0].line, fs[1].line), (1, 1));
    assert_eq!(fs[1].message, "long() is 7 code lines (limit 4)");
    assert_eq!(fs[0].severity, Severity::Medium);
}

#[test]
fn a_long_typescript_function_is_named_and_a_short_one_is_not() {
    let body: Vec<String> = (0..5).map(|i| format!("  const v{i} = {i};")).collect();
    let text =
        format!("export function big() {{\n{}\n}}\nexport const small = () => {{\n  return 1;\n}};\n", body.join("\n"));
    assert_eq!(got(&run(&[("src/a.ts", &text)], json!({ "maxFunctionLines": 4 }))), ["function:big:7"]);
}

#[test]
fn a_julia_body_runs_to_its_own_end_not_an_index_or_a_comprehension() {
    let text = "function solve(x)\n  y = x[end]\n  for i in 1:3\n    z = [k for k in 1:i if k > 1]\n  end\n  map(xs) do x\n    x\n  end\nend\nf(x) = x\n";
    assert_eq!(got(&run(&[("a.jl", text)], json!({ "maxFunctionLines": 8 }))), ["function:solve:9"]);
}

#[test]
fn comments_and_blank_lines_are_not_code() {
    // Within the limit: the comments, the docstring and the blank
    // lines would take either over if they were counted.
    let py = "def f():\n    \"\"\"Doc.\n\n    More.\n    \"\"\"\n    # why\n\n    return 1\n";
    let js = "/**\n * Doc.\n */\nfunction f() {\n  // why\n\n  return 1; /* trailing */\n}\n";
    let fs = run(&[("a.py", py), ("a.js", js)], json!({ "maxFunctionLines": 3, "maxFileLines": 3 }));
    assert_eq!(got(&fs), Vec::<String>::new());
}

#[test]
fn every_language_has_a_file_limit_even_without_functions() {
    let fs = run(&[("a.sh", "a=1\nb=2\n# c\n\nf() { echo; }\n")], json!({ "maxFileLines": 2 }));
    assert_eq!(got(&fs), ["file:file:3"]);
}

#[test]
fn test_files_are_not_measured_and_the_key_is_the_name_never_the_line() {
    let src = "function big() {\n  a();\n  b();\n}\n";
    assert!(run(&[("test/a.test.ts", src)], json!({ "maxFunctionLines": 2 })).is_empty());
    let moved = format!("\n\n\n{src}");
    let fs = run(&[("src/a.ts", &moved)], json!({ "maxFunctionLines": 2 }));
    assert_eq!((fs[0].key.as_str(), fs[0].line), ("big", 4));
}

#[test]
fn the_defaults_are_400_and_80() {
    // 78 statements and the two lines of braces: 80 lines, at the limit.
    let body: String = (0..78).map(|i| format!("  a{i}();\n")).collect();
    let at = format!("function at() {{\n{body}}}\n");
    let over = format!("function over() {{\n{body}  b();\n}}\n");
    assert_eq!(got(&run(&[("a.js", &at)], json!({}))), Vec::<String>::new());
    assert_eq!(got(&run(&[("a.js", &over)], json!({}))), ["function:over:81"]);
    let long: String = (0..401).map(|i| format!("a{i} = 1\n")).collect();
    assert_eq!(got(&run(&[("a.py", &long)], json!({}))), ["file:file:401"]);
}

#[test]
fn settings_are_refused_by_name_and_type() {
    let refused = |v: Value| Size.validate(v.as_object().unwrap()).unwrap_err();
    assert_eq!(refused(json!({ "maxFileLine": 300 })), "maxFileLine: unknown setting");
    assert_eq!(refused(json!({ "maxFileLines": "300" })), "maxFileLines: must be an integer of at least 1");
    assert_eq!(refused(json!({ "maxFunctionLines": 0 })), "maxFunctionLines: must be an integer of at least 1");
    assert_eq!(refused(json!({ "maxFunctionLines": 1.5 })), "maxFunctionLines: must be an integer of at least 1");
    assert_eq!(Size.validate(json!({ "maxFileLines": 1, "maxFunctionLines": 1 }).as_object().unwrap()), Ok(()));
}
