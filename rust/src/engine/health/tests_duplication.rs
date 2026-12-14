// health@2's `duplication` rule (#95): both sides of a copy the `duplication`
// check reports lose health for it, and a repeat too small for that check to
// report costs nothing.
use std::collections::BTreeMap;

use serde_json::json;

use super::tests::repo;
use super::*;
use crate::engine::run::{RunOptions, run_checks};

/// A body of some sixty tokens, under `name`: over `duplication`'s minimum.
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

/// A body of some twenty tokens: under `duplication`'s minimum of 50.
fn small(name: &str) -> String {
    format!("export function {name}(a: number, b: number): number {{\n  return Math.max(a, b) * 2 + 1;\n}}\n")
}

/// Each function's health, by `file:key`, with `complexity` and `duplication` run.
fn scored(files: &[(&str, String)]) -> BTreeMap<String, FunctionHealth> {
    let r = repo(&json!({}), files);
    let only = ["complexity", "duplication"].map(str::to_owned).to_vec();
    let run = run_checks(&r.0, &RunOptions { only: Some(only), ..RunOptions::default() }).unwrap();
    let health = run.health.unwrap();
    health
        .files
        .into_iter()
        .flat_map(|f| f.functions.into_iter().map(move |g| (format!("{}:{}", f.file, g.key), g)))
        .collect()
}

#[test]
fn a_copied_pair_lowers_both_functions_by_the_duplication_rule() {
    let a = format!("import {{ Item }} from './item';\n\n{}", total("orderTotal"));
    let b = format!("import {{ Item }} from './item';\n\n{}", total("cartTotal"));
    let fns = scored(&[("src/order.ts", a), ("src/cart.ts", b)]);
    for key in ["src/order.ts:orderTotal", "src/cart.ts:cartTotal"] {
        let f = &fns[key];
        assert_eq!(f.measures.duplicated, 100, "{key}");
        // 1.5 × (1 + log2(100 / 80)) = 1.98: the only deduction.
        assert_eq!(f.deductions, [Deduction { rule: "duplication", measure: 100, limit: 80, points: 1.98 }], "{key}");
        assert_eq!(f.score, 8.0, "{key}");
    }
}

#[test]
fn a_repeat_under_the_checks_minimum_costs_nothing() {
    let fns = scored(&[("src/a.ts", small("larger")), ("src/b.ts", small("bigger"))]);
    for f in fns.values() {
        assert_eq!((f.measures.duplicated, f.score), (0, 10.0), "{}", f.key);
    }
}

#[test]
fn without_the_duplication_check_a_copy_costs_nothing() {
    let files = [("src/a.ts", total("one")), ("src/b.ts", total("two"))];
    let r = repo(&json!({ "checks": { "duplication": false } }), &files);
    let health = run_checks(&r.0, &RunOptions::default()).unwrap().health.unwrap();
    assert_eq!(health.limits.get("duplication"), None);
    assert!(health.files.iter().flat_map(|f| &f.functions).all(|f| f.score == 10.0));
}

#[test]
fn a_copy_counts_from_the_limit_and_a_function_in_two_copies_takes_the_larger_share() {
    let limits = Limits(vec![("duplication", 80)]);
    let at = |d| score(&Measures { duplicated: d, ..Measures::default() }, &limits);
    assert_eq!(at(0), (10.0, Vec::new()));
    assert_eq!(at(79).0, 10.0);
    assert_eq!(at(80).1, [Deduction { rule: "duplication", measure: 80, limit: 80, points: 1.5 }]);
    assert_eq!(at(80).0, 8.5);
    let side = |line, share| Copied { file: "a.ts".to_owned(), key: "f".to_owned(), line, share };
    let sides = [side(3, 85), side(3, 92), side(9, 81)];
    let got = shares(&sides);
    assert_eq!(got.get(&("a.ts", "f", 3)), Some(&92));
    assert_eq!(got.get(&("a.ts", "f", 9)), Some(&81));
}
