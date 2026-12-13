use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

use serde_json::json;

use super::{Duplication, ID};
use crate::checks::Check;
use crate::checks::finding::Finding;
use crate::engine::run::{RunOptions, run_checks};

struct Repo(PathBuf);

impl Drop for Repo {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn run(files: &[(&str, &str)], settings: &str) -> Vec<Finding> {
    static N: AtomicU32 = AtomicU32::new(0);
    let n = N.fetch_add(1, Ordering::SeqCst);
    let repo = Repo(std::env::temp_dir().join(format!("tidemark-duplication-{}-{n}", std::process::id())));
    let _ = std::fs::remove_dir_all(&repo.0);
    let config = format!(r#"{{ "checks": {{ "{ID}": {settings} }} }}"#);
    for (rel, text) in [(".tidemark/config.json", config.as_str())].iter().chain(files) {
        let path = repo.0.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    let options = RunOptions { only: Some(vec![ID.to_owned()]), ..RunOptions::default() };
    run_checks(&repo.0, &options).unwrap().findings
}

/// `file:line key` of each finding.
fn found(files: &[(&str, &str)]) -> Vec<String> {
    run(files, "{}").into_iter().map(|f| format!("{}:{} {}", f.file, f.line, f.key)).collect()
}

/// A body of some sixty tokens, under `name`.
fn total(name: &str) -> String {
    format!(
        "export function {name}(items: Item[], rate: number): number {{
  let sum = 0;
  for (const item of items) {{
    if (item.count > 0 && !item.skipped) {{
      sum += item.price * item.count;
    }}
  }}
  const taxed = sum + sum * rate;
  return Math.round(taxed * 100) / 100;
}}
"
    )
}

#[test]
fn a_function_copied_into_another_file_is_one_finding_on_the_later_copy() {
    let a = format!("import {{ Item }} from './item';\n\n{}", total("orderTotal"));
    // Renamed, re-indented and commented: still the same tokens.
    let b = format!(
        "// Invoices.\nimport {{ Item }} from './item';\n\nexport const x = 1;\n\n{}",
        total("invoiceTotal").replace("  let sum", "    // start at zero\n    let   sum")
    );
    let got = run(&[("src/orders.ts", &a), ("src/invoices.ts", &b)], "{}");
    assert_eq!(got.len(), 1, "{got:?}");
    let f = &got[0];
    assert_eq!((f.file.as_str(), f.line, f.rule.as_str()), ("src/orders.ts", 3, "copied"));
    assert!(f.key.starts_with("orderTotal copies src/invoices.ts:invoiceTotal #"), "{}", f.key);
    assert!(f.message.contains("src/invoices.ts:6"), "{}", f.message);
    assert!(!f.advisory);
}

#[test]
fn the_key_does_not_move_with_the_copy_and_changes_with_its_text() {
    let a = total("orderTotal");
    let b = total("invoiceTotal");
    let key = |files: &[(&str, &str)]| run(files, "{}").into_iter().map(|f| f.key).collect::<Vec<_>>();
    let first = key(&[("src/a.ts", &a), ("src/b.ts", &b)]);
    let moved = format!("\n\n\nexport const y = 2;\n\n{a}");
    assert_eq!(key(&[("src/a.ts", &moved), ("src/b.ts", &b)]), first);
    let edited = b.replace("const taxed = sum + sum * rate;", "const taxed = sum + sum * rate; // same");
    assert_eq!(key(&[("src/a.ts", &a), ("src/b.ts", &edited)]), first, "a comment is not code");
    let changed = b.replace("Math.round", "Math.floor");
    let after = key(&[("src/a.ts", &a), ("src/b.ts", &changed)]);
    assert_eq!(after.len(), 1);
    assert_ne!(after, first);
}

#[test]
fn a_copy_in_the_same_file_is_found_and_a_closure_inside_its_copy_is_not_a_second() {
    let inner = total("inner").replace("export function", "function");
    let wrap = |name: &str| {
        format!(
            "export function {name}(items: Item[], rate: number): number {{\n{inner}\n  const n = items.length;\n  return inner(items, rate) + n;\n}}\n"
        )
    };
    let text = format!("{}\n{}", wrap("first"), wrap("second"));
    let got = found(&[("src/both.ts", &text)]);
    assert_eq!(got.len(), 1, "{got:?}");
    assert!(got[0].starts_with("src/both.ts:"), "{got:?}");
    assert!(got[0].contains("second copies src/both.ts:first #"), "{got:?}");
}

#[test]
fn python_copies_are_found_too() {
    let def = |name: &str| {
        format!(
            "def {name}(items, rate):\n    \"\"\"Sum the priced items.\"\"\"\n    total = 0\n    for item in items:\n        if item.count > 0 and not item.skipped:\n            total += item.price * item.count\n    taxed = total + total * rate\n    if taxed < 0:\n        raise ValueError(\"negative total\", taxed)\n    return round(taxed * 100) / 100\n"
        )
    };
    let got = found(&[("pkg/a.py", &def("order_total")), ("pkg/b.py", &def("invoice_total"))]);
    assert_eq!(got.len(), 1, "{got:?}");
}

#[test]
fn the_nearest_false_positives_pass() {
    // The same imports, at the top of two files: not inside a function.
    let imports: String = (0..20).map(|i| format!("import {{ thing{i} }} from './things/thing{i}';\n")).collect();
    // Two tables alike in shape, with their own literals.
    let table = |name: &str, base: u32| {
        let rows: String =
            (0..12).map(|i| format!("    {{ code: 'E{}', status: {}, retry: false }},\n", base + i, 400 + i)).collect();
        format!("export function {name}() {{\n  return [\n{rows}  ];\n}}\n")
    };
    let files = [
        ("src/one.ts", format!("{imports}{}", table("clientErrors", 100))),
        ("src/two.ts", format!("{imports}{}", table("serverErrors", 500))),
        // Generated: its copy is the generator's.
        ("src/api.gen.ts", format!("// @generated by a code generator. DO NOT EDIT.\n{}", total("copyA"))),
        ("src/api.ts", total("orderTotal")),
        // A test repeats its setup on purpose.
        ("src/api.test.ts", total("fixtureTotal")),
    ];
    let files: Vec<(&str, &str)> = files.iter().map(|(r, t)| (*r, t.as_str())).collect();
    assert_eq!(found(&files), Vec::<String>::new());
    // The control: the same table under two names is a copy.
    let same = [("src/one.ts", table("clientErrors", 100)), ("src/two.ts", table("otherErrors", 100))];
    assert_eq!(found(&same.iter().map(|(r, t)| (*r, t.as_str())).collect::<Vec<_>>()).len(), 1);
}

#[test]
fn a_body_under_min_tokens_is_not_compared() {
    let small =
        |name: &str| format!("export function {name}(a: number, b: number): number {{\n  return a * b + a - b;\n}}\n");
    assert!(found(&[("src/a.ts", &small("f")), ("src/b.ts", &small("g"))]).is_empty());
    // With the threshold lowered to the shingle width, the same pair is a copy.
    let low = run(&[("src/a.ts", &small("f")), ("src/b.ts", &small("g"))], r#"{ "minTokens": 10 }"#);
    assert_eq!(low.len(), 1);
}

#[test]
fn settings_are_validated() {
    let check = Duplication;
    let map = |v: serde_json::Value| v.as_object().unwrap().clone();
    assert!(check.validate(&map(json!({ "minTokens": 80, "minShare": 90 }))).is_ok());
    assert!(check.validate(&map(json!({ "minShare": 0 }))).is_err());
    assert!(check.validate(&map(json!({ "minShare": 101 }))).is_err());
    assert!(check.validate(&map(json!({ "minTokens": 3 }))).is_err());
    assert!(check.validate(&map(json!({ "minToken": 80 }))).is_err());
}

#[test]
fn rust_tests_inside_a_source_file_are_not_compared_and_its_functions_are() {
    let body = "    let mut total = 0;\n    for item in items {\n        if item.count > 0 && !item.skipped {\n            total += item.price * item.count;\n        }\n    }\n    let taxed = total + total * rate / 100;\n    assert!(taxed >= total, \"{taxed}\");\n    taxed\n";
    let as_fns = format!(
        "pub fn order(items: &[Item], rate: u64) -> u64 {{\n{body}}}\n\npub fn invoice(items: &[Item], rate: u64) -> u64 {{\n{body}}}\n"
    );
    assert_eq!(found(&[("src/lib.rs", &as_fns)]).len(), 1);
    let as_tests = format!(
        "pub fn f() {{}}\n\n#[cfg(test)]\nmod tests {{\n    #[test]\n    fn order() {{\n        let (items, rate) = (Vec::new(), 1);\n{body}    }}\n\n    #[test]\n    fn invoice() {{\n        let (items, rate) = (Vec::new(), 1);\n{body}    }}\n}}\n"
    );
    assert_eq!(found(&[("src/lib.rs", &as_tests)]), Vec::<String>::new());
}
