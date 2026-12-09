use std::time::Duration;

use super::*;
use crate::lang::{pack_of, parse};

/// Each record of `text` as `name: fields < extends`, `[list]` for a list.
fn read(path: &str, text: &str) -> Vec<String> {
    let pack = pack_of(path).unwrap();
    let parsed = parse(pack, path, text, Duration::from_secs(5));
    assert!(parsed.issues.is_empty(), "{path}: {:?}", parsed.issues);
    let records = pack.caps.records.unwrap();
    (records.records)(&parsed.tree.unwrap(), text)
        .iter()
        .map(|r| {
            let list = if r.list { " [list]" } else { "" };
            format!("{}@{}: {} < {}{list}", r.name, r.row, r.fields.join(","), r.extends.join(","))
        })
        .collect()
}

#[test]
fn a_constant_name_is_upper_case_with_or_without_a_leading_underscore() {
    assert!(constant("INJECTED_ARGS") && constant("_INJECTED") && constant("KEYS2"));
    assert!(!constant("__all__") && !constant("Fields") && !constant("names") && !constant("_"));
}

#[test]
fn python_reads_annotated_fields_and_what_init_sets_on_self() {
    let text = "@dataclass\nclass Injected(Base, total=False):\n    \"\"\"Doc.\"\"\"\n    scope: str\n    run_id: str | None = None\n    cache: ClassVar[dict] = {}\n    plain = 1\n\n    def __init__(self, a):\n        self.extra = a\n        self.scope = a\n        def inner(self):\n            self.no = 1\n";
    assert_eq!(read("a.py", text), ["Injected@1: scope,run_id,extra < Base"]);
}

#[test]
fn python_leaves_out_classes_inside_classes_and_functions() {
    let text = "class Model:\n    a: int\n    class Config:\n        b: int\n\ndef make():\n    class Local:\n        c: int\n";
    assert_eq!(read("a.py", text), ["Model@0: a < "]);
}

#[test]
fn python_reads_a_module_constant_of_field_names_and_nothing_else() {
    let text = "INJECTED_ARGS = (\"tenant_id\", 'run_id',\n    # a comment\n    \"scope\")\nFIELDS = frozenset({\"a\", \"b\"})\n__all__ = [\"a\", \"b\"]\nnames = [\"a\", \"b\"]\nPATHS = (\"a/b\", \"c\")\nMIXED = (\"a\", 1)\nFORMATTED = (f\"a\", \"b\")\ndef f():\n    LOCAL = (\"a\", \"b\")\n";
    assert_eq!(read("a.py", text), ["INJECTED_ARGS@0: tenant_id,run_id,scope <  [list]", "FIELDS@3: a,b <  [list]"]);
}

#[test]
fn typescript_reads_interfaces_and_object_types_with_what_they_extend() {
    let text = "export interface A extends B<C>, ns.D { x: string; 'y'?: number; m(): void }\ntype T = B & { a: string } & { b: number };\ntype U = { c: string };\ntype Union = { a: string } | { b: string };\ntype Alias = string;\n";
    assert_eq!(read("a.ts", text), ["A@0: x,y < B,D", "T@1: a,b < B", "U@2: c < "]);
}

#[test]
fn javascript_reads_a_constant_array_of_field_names() {
    let text = "export const KEYS = ['a', \"b\"];\nconst lower = ['a', 'b'];\nconst LABELS = ['Save file', 'b'];\nconst TEMPLATED = [`a`, 'b'];\n";
    assert_eq!(read("a.js", text), ["KEYS@0: a,b <  [list]"]);
    let typed = "const FIELDS = ['a', 'b'] as const;\nconst NAMES = ['c', 'd'] satisfies string[];\n";
    assert_eq!(read("a.ts", typed), ["FIELDS@0: a,b <  [list]", "NAMES@1: c,d <  [list]"]);
}

#[test]
fn rust_reads_structs_with_named_fields_and_constant_slices_of_names() {
    let text = "pub struct S { pub a: u8, b: String }\nstruct Tuple(u8, u8);\nstruct Unit;\nconst KEYS: &[&str] = &[\"a\", \"b\"];\nconst N: u8 = 1;\nstatic PATHS: [&str; 1] = [\"a/b\"];\n";
    assert_eq!(read("a.rs", text), ["S@0: a,b < ", "KEYS@3: a,b <  [list]"]);
}

#[test]
fn julia_reads_a_struct_its_fields_and_its_supertype() {
    let text = "struct S <: T\n    a::Int\n    b\nend\nmutable struct Q{T}\n  x::T\nend\n";
    assert_eq!(read("a.jl", text), ["S@0: a,b < T", "Q@4: x < "]);
}

#[test]
fn the_shell_declares_no_records() {
    assert!(pack_of("a.sh").unwrap().caps.records.is_none());
}
