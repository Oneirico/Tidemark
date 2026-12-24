//! Places a new tag cannot miss, because the compiler refuses it there, and
//! beside each its nearest miss: the same code with nothing that refuses (#142).
use super::tests::{file, keys, run};

/// `n` files of `code`, `NAME` made unique in each.
fn copies(n: usize, ext: &str, code: &str) -> Vec<(String, String)> {
    (0..n).map(|i| file(&format!("src/m{i}.{ext}"), &code.replace("NAME", &format!("f{i}")))).collect()
}

const ARMS: &str = "case \"copy\": return 1; case \"fork\": return 2; case \"snapshot\": return 3;";

/// A function switching on `x.kind`, returning `returns`, its switch closed by `rest`.
fn switch(returns: &str, rest: &str) -> String {
    format!("export function NAME(x: Link){returns} {{\n  switch (x.kind) {{ {ARMS} {rest} }}\n}}\n")
}

fn passes(ext: &str, code: &str) {
    let fs = run(&copies(4, ext, code));
    assert!(fs.is_empty(), "{code}\n{:?}", keys(&fs));
}

fn found(ext: &str, code: &str) {
    assert_eq!(run(&copies(4, ext, code)).len(), 4, "{code}");
}

#[test]
fn a_switch_that_ends_in_never_is_not_a_site_and_any_other_default_is() {
    for rest in [
        "default: { const rest: never = x; throw new Error(String(rest)); }",
        "default: throw new Error(`unknown ${x satisfies never}`);",
        "default: return assertNever(x);",
        "default: assertUnreachable(x.kind);",
    ] {
        passes("ts", &switch("", rest));
    }
    for rest in [
        "default: return 0;",
        "default: throw new Error(`unknown ${x.kind}`);",
        // A cast tells the compiler, and asks it nothing.
        "default: { const rest: never = x as never; throw rest; }",
        "default: return assertNever(x as never);",
        // Another subject's never.
        "default: switch (x.mode) { case \"on\": return 4; default: return assertNever(x.mode); }",
    ] {
        found("ts", &switch("", rest));
    }
}

#[test]
fn a_switch_that_ends_a_function_which_must_return_is_not_a_site() {
    passes("ts", &switch(": number", ""));
    passes("tsx", &switch(": string | null", "// every kind"));
    passes(
        "ts",
        &format!("export const NAME = async (x: Link): Promise<number> => {{ switch (x.kind) {{ {ARMS} }} }};\n"),
    );
    // No type written, or one that lets the end be reached.
    for returns in ["", ": number | undefined", ": void", ": Promise<void>", ": any", ": unknown"] {
        found("ts", &switch(returns, ""));
    }
    found("ts", &switch(": number", "default: return 0;"));
    // What follows the switch is where a new tag goes.
    found("ts", &format!("export function NAME(x: Link): number {{ switch (x.kind) {{ {ARMS} }} return 0; }}\n"));
    found("js", &format!("export function NAME(x) {{ switch (x.kind) {{ {ARMS} }} }}\n"));
}

#[test]
fn a_ladder_that_ends_in_never_is_not_a_site_and_one_that_falls_through_is() {
    let ladder = |rest: &str| {
        format!(
            "export function NAME(x: Link) {{\n  if (x.kind === \"copy\") return 1;\n  else if (x.kind === \"fork\" || x.kind === \"snapshot\") return 2;\n{rest}}}\n"
        )
    };
    passes("ts", &ladder("  else assertNever(x);\n"));
    passes("ts", &ladder("  else { const rest: never = x; throw rest; }\n"));
    found("ts", &ladder(""));
    found("ts", &ladder("  else return 0;\n"));
    // One ladder checked, and one beside it that is not.
    found("ts", &(ladder("  else assertNever(x);\n  if (x.kind === \"copy\") go();\n")));
}

#[test]
fn python_has_assert_never_and_a_literal_type_is_not_enough() {
    let cases = |rest: &str| {
        format!(
            "def NAME(kind: Literal[\"copy\", \"fork\", \"snapshot\"]):\n    match kind:\n        case \"copy\":\n            return 1\n        case \"fork\" | \"snapshot\":\n            return 2\n{rest}"
        )
    };
    passes("py", &cases("        case _:\n            assert_never(kind)\n"));
    passes("py", &cases("        case _ as rest:\n            typing.assert_never(rest)\n"));
    found("py", &cases(""));
    found("py", &cases("        case _:\n            raise ValueError(kind)\n"));
    let ladder = |rest: &str| {
        format!(
            "def NAME(kind: Kind):\n    if kind == \"copy\":\n        return 1\n    elif kind in (\"fork\", \"snapshot\"):\n        return 2\n{rest}"
        )
    };
    passes("py", &ladder("    else:\n        assert_never(kind)\n"));
    found("py", &ladder("    else:\n        raise ValueError(kind)\n"));
    found("py", &ladder(""));
}

/// Four tables `code`, beside one ladder that establishes the vocabulary.
fn tables(code: &str) -> Vec<String> {
    let mut files = copies(4, "ts", code);
    files.push(file(
        "src/a.ts",
        "export const a = (x) => (x.kind === \"copy\" ? 1 : x.kind === \"fork\" ? 2 : x.kind === \"snapshot\" ? 3 : 0);\n",
    ));
    keys(&run(&files))
}

#[test]
fn a_table_typed_by_the_vocabulary_is_not_a_site_and_one_typed_by_string_is() {
    const ROWS: &str = "{ copy: \"Copy\", fork: \"Fork\", snapshot: \"Snapshot\" }";
    for key in
        ["Kind", "Link[\"kind\"]", "lib.Kind", "(typeof KINDS)[number]", "Exclude<Kind, \"pin\">", "Kind | \"pin\""]
    {
        let table = format!("export const NAME: Record<{key}, string> = {ROWS};\n");
        assert_eq!(tables(&table), Vec::<String>::new(), "{table}");
    }
    for table in [
        format!("export const NAME: Readonly<Record<Kind, string>> = {ROWS};\n"),
        format!("export const NAME = {ROWS} satisfies Record<Kind, string>;\n"),
        format!("export const NAME = {ROWS} as const satisfies Record<Kind, string>;\n"),
    ] {
        assert_eq!(tables(&table), Vec::<String>::new(), "{table}");
    }
    for table in [
        format!("export const NAME = {ROWS};\n"),
        format!("export const NAME: Record<string, string> = {ROWS};\n"),
        format!("export const NAME: Record<Kind | string, string> = {ROWS};\n"),
        format!("export const NAME: Partial<Record<Kind, string>> = {ROWS};\n"),
        format!("export const NAME = {ROWS} as Record<Kind, string>;\n"),
        // A list of its own: it stays short when the vocabulary grows.
        format!("export const NAME: Record<\"copy\" | \"fork\" | \"snapshot\", string> = {ROWS};\n"),
    ] {
        assert_eq!(tables(&table).len(), 5, "{table}");
    }
}

#[test]
fn a_closed_list_does_not_make_the_ladders_on_it_exhaustive() {
    let mut files = copies(
        3,
        "ts",
        "export function NAME(x: Link) { if (x.kind === \"copy\") return 1; if (x.kind === \"fork\") return 2; return x.kind === \"snapshot\" ? 3 : 0; }\n",
    );
    files.push(file(
        "src/kinds.ts",
        "export const KINDS = [\"copy\", \"fork\", \"snapshot\"] as const;\nexport type Kind = (typeof KINDS)[number];\n",
    ));
    let fs = run(&files);
    assert_eq!(fs.len(), 3);
    // The message says what a closed list can do instead of a waiver a place.
    assert!(fs[0].message.contains("make it exhaustive") && fs[0].message.contains("`allow`"), "{}", fs[0].message);
}

#[test]
fn drift_beside_exhaustive_places_is_found_and_keeps_its_key() {
    // Tables nothing checks, in three files: the exhaustive switches alone
    // say they are keyed by a vocabulary.
    let mut files =
        copies(3, "ts", "export const NAME = { copy: \"Copy\", fork: \"Fork\", snapshot: \"Snapshot\" };\n");
    files.push(file("src/s.ts", &switch(": number", "")));
    assert_eq!(
        keys(&run(&files)),
        [
            "src/m0.ts:low:copy|fork|snapshot=1",
            "src/m1.ts:low:copy|fork|snapshot=1",
            "src/m2.ts:low:copy|fork|snapshot=1"
        ]
    );
    // A file with both is counted for the open one alone, under the key it
    // had when both counted, and at the open one's line.
    let open = "export function NAME(x: Link) { if (x.kind === \"fork\") return 1; if (x.kind === \"pin\") return 2; return x.kind === \"snapshot\" ? 3 : 0; }\n";
    let mut files = copies(3, "ts", open);
    files[0].1 = format!("{}{}", switch(": number", "").replace("NAME", "g"), files[0].1);
    let fs = run(&files);
    let mixed = fs.iter().find(|f| f.file == "src/m0.ts").unwrap();
    assert_eq!((mixed.key.as_str(), mixed.measure, mixed.line), ("copy|fork|pin", Some(1), 4));
    assert!(mixed.message.contains("in 3 places across 3 files"), "{}", mixed.message);
}
