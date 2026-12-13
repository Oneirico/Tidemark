//! A function's `owner` (#69): two same-named methods on different owners
//! read apart, and the nearest false positives — a function nested in a
//! method, a function assigned to a class from outside it — have none.
use std::time::Duration;

use super::*;
use crate::lang::{pack_of, parse};

/// (name, owner) of each function, outermost first.
fn owners(path: &str, text: &str) -> Vec<(String, Option<String>)> {
    let pack = pack_of(path).unwrap();
    let parsed = parse(pack, path, text, Duration::from_secs(5));
    assert!(parsed.issues.is_empty(), "{path}: {:?}", parsed.issues);
    functions_of(pack, parsed.tree.as_ref().unwrap(), text).into_iter().map(|f| (f.name, f.owner)).collect()
}

fn of(name: &str, owner: Option<&str>) -> (String, Option<String>) {
    (name.to_owned(), owner.map(str::to_owned))
}

#[test]
fn python_reads_the_class_through_decorators_and_not_into_a_nested_def() {
    let text = "class Handler:\n    def setup(self):\n        def inner():\n            pass\n\nclass Client:\n    @staticmethod\n    def setup():\n        pass\n\ndef free():\n    pass\n\nclass Late:\n    hook = free\n";
    assert_eq!(
        owners("a.py", text),
        vec![of("setup", Some("Handler")), of("inner", None), of("setup", Some("Client")), of("free", None)]
    );
}

#[test]
fn javascript_reads_a_class_or_the_name_an_object_literal_is_bound_to() {
    let text = "class Handler {\n  setup() {\n    const inner = () => 1;\n  }\n  put = (k) => k;\n}\nconst Client = class {\n  setup() {}\n};\nconst store = { setup() {}, save: function () {} };\nHandler.load = function () {};\nfunction free() {}\nconst nested = { deep: { f() {} } };\n";
    assert_eq!(
        owners("a.js", text),
        vec![
            of("setup", Some("Handler")),
            of("inner", None),
            of("put", Some("Handler")),
            of("setup", Some("Client")),
            of("setup", Some("store")),
            of("save", Some("store")),
            of("Handler.load", None),
            of("free", None),
            of("f", None),
        ]
    );
}

#[test]
fn typescript_reads_an_abstract_class_and_a_field() {
    let text = "abstract class Handler { setup(): void {} }\nclass Client { setup = (): void => {}; }\n";
    assert_eq!(owners("a.ts", text), vec![of("setup", Some("Handler")), of("setup", Some("Client"))]);
}

#[test]
fn rust_reads_the_impl_type_not_the_trait_nor_into_a_nested_fn() {
    let text = "impl Check for Handler {\n    fn setup(&self) {\n        fn inner() {}\n        let c = || 1;\n    }\n}\nimpl<T> Client<T> {\n    fn setup(&self) {}\n}\nstruct S { f: fn() }\nfn free() {}\nfn make() -> S {\n    S { f: free }\n}\n";
    assert_eq!(
        owners("a.rs", text),
        vec![
            of("Handler::setup", Some("Handler")),
            of("inner", None),
            of(ANONYMOUS, None),
            of("Client::setup", Some("Client")),
            of("free", None),
            of("make", None),
        ]
    );
}

#[test]
fn go_keeps_the_receiver_in_the_name_and_reads_it_as_the_owner() {
    let text = "package p\n\nfunc (h *Handler) Setup() {\n\tinner := func() {}\n\t_ = inner\n}\n\nfunc (Client) Setup() {}\n\nfunc Free() {}\n\nfunc wire(s *Store) {\n\ts.hook = func() {}\n}\n";
    assert_eq!(
        owners("a.go", text),
        vec![
            of("Handler.Setup", Some("Handler")),
            of(ANONYMOUS, None),
            of("Client.Setup", Some("Client")),
            of("Free", None),
            of("wire", None),
            of(ANONYMOUS, None),
        ]
    );
}

#[test]
fn julia_has_no_owner() {
    assert_eq!(
        owners("a.jl", "function Base.show(io, x)\nend\nf(x) = x\n"),
        vec![of("Base.show", None), of("f", None)]
    );
}
