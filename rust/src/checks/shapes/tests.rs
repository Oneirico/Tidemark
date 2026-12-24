use std::path::{Path, PathBuf};

use super::*;
use crate::checks::finding::Scope;

fn findings(files: &[(&str, &str)], settings: serde_json::Value) -> Vec<Finding> {
    let sources: Vec<SourceFile> = files
        .iter()
        .map(|(rel, text)| {
            let pack = crate::lang::pack_of(rel).unwrap();
            let is_test = rel.starts_with("tests/");
            SourceFile::new(PathBuf::from(rel), (*rel).to_owned(), pack, is_test, Scope::Runtime, (*text).to_owned())
        })
        .collect();
    let ctx = Ctx::new(Path::new("."), &sources);
    let settings = settings.as_object().cloned().unwrap_or_default();
    assert_eq!(Shapes.validate(&settings), Ok(()));
    Shapes
        .run(&ctx, &settings)
        .into_iter()
        .filter_map(|o| match o {
            Output::Finding(f) => Some(f),
            _ => None,
        })
        .collect()
}

/// `file:line:rule:key`, in the order reported.
fn keys(files: &[(&str, &str)]) -> Vec<String> {
    keys_with(files, serde_json::json!({}))
}

fn keys_with(files: &[(&str, &str)], settings: serde_json::Value) -> Vec<String> {
    findings(files, settings).iter().map(|f| format!("{}:{}:{}:{}", f.file, f.line, f.rule, f.key)).collect()
}

const ORDER: &str =
    "@dataclass\nclass Order:\n    id: str\n    tenant_id: str\n    total: int\n    placed_at: str\n    status: str\n";
const PURCHASE: &str = "class Purchase(TypedDict):\n    id: str\n    tenantId: str\n    total: int\n    placed_at: str\n    status: str\n    note: str\n";

#[test]
fn two_types_with_nearly_the_same_fields_are_reported_once_keyed_by_their_names() {
    let found = keys(&[("pkg/orders.py", ORDER), ("pkg/shop/purchase.py", PURCHASE)]);
    assert_eq!(found, ["pkg/orders.py:2:overlap:Order ~ Purchase"]);
    let f = findings(&[("pkg/orders.py", ORDER), ("pkg/shop/purchase.py", PURCHASE)], serde_json::json!({}));
    assert!(f[0].message.contains("share 5 of 6"), "{}", f[0].message);
    assert!(f[0].message.contains("pkg/shop/purchase.py:1"), "{}", f[0].message);
}

#[test]
fn types_sharing_fewer_fields_or_with_too_few_fields_are_not() {
    let other = "class Invoice:\n    id: str\n    tenant_id: str\n    amount: int\n    due: str\n    paid: bool\n";
    assert!(keys(&[("pkg/orders.py", ORDER), ("pkg/invoice.py", other)]).is_empty());
    let small = "class A:\n    x: int\n    y: int\n    z: int\n";
    let same = "class B:\n    x: int\n    y: int\n    z: int\n";
    assert!(keys(&[("pkg/a.py", small), ("pkg/b.py", same)]).is_empty());
    assert_eq!(
        keys_with(&[("pkg/a.py", small), ("pkg/b.py", same)], serde_json::json!({ "minFields": 3 })),
        ["pkg/a.py:1:overlap:A ~ B"]
    );
    let looser = serde_json::json!({ "overlap": 0.25 });
    assert_eq!(
        keys_with(&[("pkg/orders.py", ORDER), ("pkg/invoice.py", other)], looser),
        ["pkg/invoice.py:1:overlap:Invoice ~ Order"]
    );
}

#[test]
fn a_type_and_its_own_extension_are_no_pair() {
    let base = "class Base:\n    id: str\n    tenant_id: str\n    total: int\n    placed_at: str\n";
    let sub = "from pkg.base import Base\nclass Order(Base):\n    id: str\n    tenant_id: str\n    total: int\n    placed_at: str\n    status: str\n";
    let deeper = "class Late(Order):\n    id: str\n    tenant_id: str\n    total: int\n    placed_at: str\n";
    assert!(keys(&[("pkg/base.py", base), ("pkg/order.py", sub), ("pkg/late.py", deeper)]).is_empty());
    let ts = "export interface Row { id: string; a: string; b: string; c: string }\nexport interface Wide extends Row { id: string; a: string; b: string; c: string; d: string }\ntype Also = Wide & { id: string; a: string; b: string; c: string };\n";
    assert!(keys(&[("src/row.ts", ts)]).is_empty());
    // Siblings that each spell the shared fields out again are still a pair.
    let one = "class One(Base):\n    id: str\n    tenant_id: str\n    total: int\n    placed_at: str\n";
    let two = "class Two(Base):\n    id: str\n    tenant_id: str\n    total: int\n    placed_at: str\n";
    assert_eq!(
        keys(&[("pkg/base.py", base), ("pkg/one.py", one), ("pkg/two.py", two)]),
        ["pkg/one.py:1:overlap:One ~ Two"]
    );
}

const INJECTED: &str = "@dataclass\nclass Injected:\n    scope: str\n    permissions: list\n    run_id: str\n    project_id: str\n    scenario_id: str\n";
const INJECTION: &str = "@dataclass\nclass Injection:\n    tenant_id: str\n    run_id: str\n    project_id: str\n    scope: str\n    permissions: list\n    scenario_id: str\n    bound: dict\n    against: str\n    vouched: list\n    asked: str\n";
const ARGS: &str = "INJECTED_ARGS = (\"tenant_id\", \"run_id\", \"db_path\", \"scenario_id\", \"project_id\",\n    \"scope\", \"permissions\", \"is_admin\", \"referent\", \"attempt_id\", \"against\")\n";

#[test]
fn second_spellings_of_one_name_are_reported() {
    let found = keys(&[("agent/query.py", INJECTED), ("agent/scout.py", INJECTION), ("agent/tools.py", ARGS)]);
    assert_eq!(
        found,
        ["agent/query.py:2:spelling:Injected ~ Injection", "agent/query.py:2:spelling:INJECTED_ARGS ~ Injected"]
    );
}

#[test]
fn names_that_only_look_alike_or_share_little_are_not_one_spelling() {
    // `Asked` is not `Ask` with a suffix: too little would be left.
    let ask = "class Ask:\n    message: str\n    ctx: dict\n    run_id: str\n";
    let asked = "class Asked:\n    message: str\n    ctx: dict\n    run_id: str\n";
    assert!(keys(&[("a/ask.py", ask), ("a/asked.py", asked)]).is_empty());
    // One spelling, but two shared fields is what unrelated records share.
    let injection = "class Injection:\n    run_id: str\n    scope: str\n    other: int\n";
    let injected = "class Injected:\n    run_id: str\n    scope: str\n    more: int\n";
    assert!(keys(&[("a/one.py", injection), ("a/two.py", injected)]).is_empty());
    // A list of values is a vocabulary, not a shape, whatever it is called.
    let statuses = "STATUSES = (\"open\", \"closed\", \"merged\", \"draft\")\n";
    let again = "STATUSES = (\"open\", \"closed\", \"merged\", \"draft\")\n";
    assert!(keys(&[("a/one.py", statuses), ("a/two.py", again)]).is_empty());
}

#[test]
fn one_name_in_two_modules_is_reported_when_the_fields_agree_too() {
    let draft = "pub struct Target {\n    pub file: String,\n    pub symbol: String,\n    pub lines: Option<u8>,\n}\n";
    let lock = "pub struct Target {\n    pub file: String,\n    pub symbol: String,\n    pub lines: (u8, u8),\n}\n";
    let found = keys(&[("src/draft.rs", draft), ("src/lock.rs", lock)]);
    assert_eq!(found, ["src/draft.rs:1:spelling:Target ~ Target (src/lock.rs)"]);
    // One name for two roles: the fields part ways.
    let judged = "pub struct Target {\n    pub file: String,\n    pub symbol: String,\n    pub line: u8,\n    pub id: String,\n    pub score: f64,\n    pub points: f64,\n    pub churn: u64,\n}\n";
    assert!(keys(&[("src/draft.rs", draft), ("src/judge.rs", judged)]).is_empty());
}

#[test]
fn two_of_one_name_keep_distinct_keys_when_an_unrelated_file_changes() {
    let ask = "class Ask:\n    message: str\n    ctx: dict\n    run_id: str\n    scope: str\n";
    let files = [("a/one.py", ask), ("b/two.py", ask), ("c/three.py", ask)];
    let found = keys(&files);
    assert_eq!(found, ["a/one.py:1:overlap:Ask ~ Ask (b/two.py)", "a/one.py:1:overlap:Ask ~ Ask (c/three.py)"]);
    let unrelated = ("a/aaa.py", "class Zed:\n    q: int\n    r: int\n    s: int\n    t: int\n");
    assert_eq!(keys(&[unrelated, files[0], files[1], files[2]]), found);
}

#[test]
fn copies_of_one_shape_are_one_finding_each_not_one_per_pair() {
    let shape = "export interface X { id: string; name: string; size: number; kind: string }\n";
    let files = [("src/a.ts", shape), ("src/b.ts", shape), ("src/c.ts", shape), ("src/d.ts", shape)];
    let found = keys(&files);
    assert_eq!(found.len(), 3, "{found:?}");
    assert!(found.iter().all(|k| k.starts_with("src/a.ts:1:overlap:X ~ X (src/")), "{found:?}");
}

#[test]
fn a_list_beside_its_type_is_one_place_and_a_list_elsewhere_is_two() {
    let here = "class Row:\n    a: int\n    b: int\n    c: int\n    d: int\nROW_KEYS = (\"a\", \"b\", \"c\", \"d\")\n";
    assert!(keys(&[("pkg/row.py", here)]).is_empty());
    let there = "ROW_KEYS = (\"a\", \"b\", \"c\", \"d\")\n";
    let row = "class Row:\n    a: int\n    b: int\n    c: int\n    d: int\n";
    assert_eq!(keys(&[("pkg/row.py", row), ("pkg/other.py", there)]), ["pkg/other.py:1:overlap:ROW_KEYS ~ Row"]);
}

#[test]
fn tests_other_languages_one_file_and_ignored_names_are_left_out() {
    let ts =
        "export interface Order { id: string; tenant_id: string; total: number; placed_at: string; status: string }\n";
    assert!(keys(&[("pkg/orders.py", ORDER), ("web/order.ts", ts)]).is_empty());
    assert!(keys(&[("pkg/orders.py", ORDER), ("tests/purchase.py", PURCHASE)]).is_empty());
    let twice = "if TYPE_CHECKING:\n    class Order:\n        id: str\n        a: int\n        b: int\n        c: int\nelse:\n    class Order:\n        id: str\n        a: int\n        b: int\n        c: int\n";
    assert!(keys(&[("pkg/order.py", twice)]).is_empty());
    let ignore = serde_json::json!({ "ignore": ["Purchase"] });
    assert!(keys_with(&[("pkg/orders.py", ORDER), ("pkg/purchase.py", PURCHASE)], ignore).is_empty());
}

#[test]
fn findings_are_advisory_until_a_ceiling_is_passed() {
    let files = [("pkg/orders.py", ORDER), ("pkg/purchase.py", PURCHASE)];
    assert!(findings(&files, serde_json::json!({})).iter().all(|f| f.advisory && f.severity == Severity::Low));
    assert!(findings(&files, serde_json::json!({ "ceiling": 1 })).iter().all(|f| f.advisory));
    assert!(findings(&files, serde_json::json!({ "ceiling": 0 })).iter().all(|f| !f.advisory));
}

#[test]
fn settings_out_of_range_or_unknown_are_refused() {
    for bad in [
        serde_json::json!({ "overlap": 0 }),
        serde_json::json!({ "overlap": 1.5 }),
        serde_json::json!({ "minFields": 1 }),
        serde_json::json!({ "ignore": "Props" }),
        serde_json::json!({ "minfields": 3 }),
    ] {
        assert!(Shapes.validate(bad.as_object().unwrap()).is_err(), "{bad}");
    }
    assert_eq!(Shapes.validate(serde_json::json!({ "overlap": 1, "minFields": 2 }).as_object().unwrap()), Ok(()));
}

#[test]
fn a_stem_joins_spellings_of_one_word_and_nothing_more() {
    for (name, list, want) in [
        ("Injected", false, "inject"),
        ("Injection", false, "inject"),
        ("INJECTED_ARGS", true, "inject"),
        ("_INJECTED", true, "inject"),
        ("HTTPServer", false, "http_server"),
        ("Users", false, "user"),
        ("Process", false, "process"),
        ("Ask", false, "ask"),
        ("Asked", false, "asked"),
        ("UserModel", false, "user_model"),
        ("KEYS", true, "keys"),
    ] {
        assert_eq!(stem::stem(name, list), want, "{name}");
    }
    assert!(stem::lists_fields("INJECTED_ARGS") && stem::lists_fields("KEYS") && stem::lists_fields("rowKeys"));
    assert!(!stem::lists_fields("STATUSES") && !stem::lists_fields("TIERS"));
}

#[test]
fn the_name_every_component_gives_its_properties_is_none_to_compare_by() {
    let props = |name: &str, rest: &str| {
        format!(
            "<script lang=\"ts\">\ninterface {name} {{ id: string; label: string; open: boolean; {rest} }}\n</script>"
        )
    };
    let files = |name: &str| [("src/A.svelte", props(name, "a: 1; b: 1")), ("src/B.svelte", props(name, "c: 1"))];
    let found = |name: &str| {
        let files = files(name);
        keys(&files.iter().map(|(rel, text)| (*rel, text.as_str())).collect::<Vec<_>>())
    };
    assert_eq!(found("Item"), ["src/A.svelte:2:spelling:Item ~ Item (src/B.svelte)"]);
    assert!(found("Props").is_empty());
    // One set of fields in two components is still one.
    let same = props("Props", "a: 1; b: 1");
    assert_eq!(keys(&[("src/A.svelte", &same), ("src/B.svelte", &same)]).len(), 1);
}
