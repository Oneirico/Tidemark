use std::time::Duration;

use super::Value;
use crate::lang::{pack_of, parse};

/// What the pack finds in `src`, each as `row: literal`.
fn found(rel: &str, src: &str) -> Vec<String> {
    let pack = pack_of(rel).unwrap();
    let parsed = parse(pack, rel, src, Duration::from_secs(5));
    assert!(parsed.issues.is_empty(), "{rel} does not parse: {:?}", parsed.issues);
    let cap = pack.caps.literals.unwrap();
    (cap.found)(parsed.tree.as_ref().unwrap(), src).iter().map(|f| format!("{}: {}", f.row, show(&f.value))).collect()
}

fn show(value: &Value) -> String {
    match value {
        Value::Text(s) => format!("'{s}'"),
        Value::Atom(a) => a.clone(),
        Value::List(items) => format!("[{}]", items.iter().map(show).collect::<Vec<_>>().join(", ")),
        Value::Map(entries) => {
            let pairs: Vec<String> = entries.iter().map(|(k, v)| format!("{k}: {}", show(v))).collect();
            format!("{{{}}}", pairs.join(", "))
        }
    }
}

#[test]
fn python_strings_and_dictionaries_of_literals_are_found() {
    let py = [
        "def refuse(tenant):",
        "    if not tenant:",
        "        raise Refused('tenant is required here')",
        "    return {\"error\": \"no_tenant\", \"items\": [], \"more\": [], \"code\": -1, \"done\": None}",
        "WORDING = (\"one rule \"",
        "           \"in two parts\")",
        "plain = f\"no placeholder\"",
    ]
    .join("\n");
    assert_eq!(
        found("app/rules.py", &py),
        [
            "2: 'tenant is required here'",
            "3: {error: 'no_tenant', items: [], more: [], code: -1, done: None}",
            "4: 'one rule in two parts'",
            "6: 'no placeholder'",
        ]
    );
}

#[test]
fn python_prose_formats_logs_types_imports_and_keys_are_not_values() {
    let py = [
        "\"\"\"The module's docstring.\"\"\"",
        "from typing import Literal",
        "def f(x: \"Some Forward Ref\", mode: Literal[\"a b\"]) -> \"Other Type\":",
        "    \"\"\"A function's docstring.\"\"\"",
        "    logger.warning(\"could not reach it\")",
        "    print(\"printed to the console\")",
        "    warnings.warn(\"this is deprecated now\")",
        "    a = \"%s was not found\" % x",
        "    b = \"{} was not found\".format(x)",
        "    c = f\"{x} was not found\"",
        "    d = row[\"a key with spaces\"]",
        "    e = {\"a key with spaces\": x}",
        "    return {\"name\": x}",
    ]
    .join("\n");
    assert!(found("app/quiet.py", &py).is_empty(), "{:?}", found("app/quiet.py", &py));
}

#[test]
fn python_a_dictionary_with_a_computed_value_is_entered_not_taken() {
    let py =
        "reply = {\"error\": \"no such thing here\", \"id\": thing.id, \"extra\": {\"kind\": \"fixed\", \"n\": 1}}\n";
    assert_eq!(found("app/reply.py", py), ["0: 'no such thing here'", "0: {kind: 'fixed', n: 1}"]);
}

#[test]
fn javascript_strings_templates_and_objects_of_literals_are_found() {
    let ts = [
        "export function refuse(): Reply {",
        "  throw new Refused('tenant is required here');",
        "}",
        "const EMPTY = { error: \"no_tenant\", items: [], 'more': [], n: -1, ok: false, x: null, y: undefined } as const;",
        "const plain = `a template with no placeholder`;",
    ]
    .join("\n");
    assert_eq!(
        found("src/rules.ts", &ts),
        [
            "1: 'tenant is required here'",
            "3: {error: 'no_tenant', items: [], more: [], n: -1, ok: false, x: null, y: undefined}",
            "4: 'a template with no placeholder'",
        ]
    );
}

#[test]
fn javascript_directives_imports_types_markup_logs_and_keys_are_not_values() {
    let tsx = [
        "\"use client\";",
        "import { a } from \"./a module path\";",
        "export { b } from \"./b module path\";",
        "const c = require(\"./c module path\");",
        "type Mode = \"a b\" | \"c d\";",
        "interface Shape { kind: \"one of them\" }",
        "function f(m: \"x y z\"): void {",
        "  console.error(\"could not reach it\");",
        "  logger.info(\"still waiting for it\");",
        "  const t = `${m} was not found`;",
        "  const k = row[\"a key with spaces\"];",
        "  const o = { \"a key with spaces\": m };",
        "  return <div className=\"flex items-center gap-2\" title=\"a long label here\" />;",
        "}",
    ]
    .join("\n");
    assert!(found("src/quiet.tsx", &tsx).is_empty(), "{:?}", found("src/quiet.tsx", &tsx));
}

#[test]
fn rust_strings_are_found_outside_formats_attributes_and_tests() {
    let rs = [
        "#[serde(rename = \"a renamed field\")]",
        "struct S;",
        "const RULE: &str = \"tenant is required here\";",
        "fn f(id: u32) -> Result<(), String> {",
        "    println!(\"printed to the console\");",
        "    log::warn!(\"could not reach it\");",
        "    let m = format!(\"{id} was not found\");",
        "    bail!(\"{id} was not found\");",
        "    bail!(\"no such thing here\");",
        "    Err(\"no such thing here\".into())",
        "}",
        "#[cfg(test)]",
        "mod tests {",
        "    const FIXTURE: &str = \"tenant is required here\";",
        "}",
    ]
    .join("\n");
    assert_eq!(
        found("src/rules.rs", &rs),
        ["2: 'tenant is required here'", "8: 'no such thing here'", "9: 'no such thing here'"]
    );
}
