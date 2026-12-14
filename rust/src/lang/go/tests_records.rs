//! The Go pack's `records`, `seams` and `literals` read against Go source:
//! what each finds and what it leaves alone. The checks that use them are
//! tested through Go files in `checks/tests_go_records.rs`.
use std::time::Duration;

use tree_sitter::Tree;

use crate::lang::gates::descendants;
use crate::lang::literals::Value;
use crate::lang::seams::Member;
use crate::lang::{GO, parse, text_of};

fn tree(text: &str) -> Tree {
    let parsed = parse(&GO, "a.go", text, Duration::from_secs(5));
    assert!(parsed.issues.is_empty(), "{:?}\n{text}", parsed.issues);
    parsed.tree.unwrap()
}

const RECORDS: &str = r#"package a

type Base struct{ ID string }

type User struct {
	Base
	*audit.Stamp
	Name, Email string
	Age  int `json:"age"`
}

type Store interface{ Get(id string) string }

type ID int

var injectedArgs = []string{"tenant_id", "run_id"}

var (
	sharedKeys = [...]string{"a", "b"}
	messages   = []string{"no such user", "denied"}
	mixed      = []any{"a", 1}
)

func f() {
	localArgs := []string{"x", "y"}
	var innerArgs = []string{"x", "y"}
	_, _ = localArgs, innerArgs
}
"#;

#[test]
fn a_struct_is_a_record_of_its_named_fields_extending_what_it_embeds() {
    let t = tree(RECORDS);
    let found = (GO.caps.records.unwrap().records)(&t, RECORDS);
    let shown: Vec<String> = found
        .iter()
        .map(|r| {
            format!("{}{} {} <{}>", r.name, if r.list { "[]" } else { "" }, r.fields.join(","), r.extends.join(","))
        })
        .collect();
    // An interface, a named int, a list of messages or of mixed values, and
    // a list inside a function are no records.
    assert_eq!(
        shown,
        ["Base ID <>", "User Name,Email,Age <Base,Stamp>", "injectedArgs[] tenant_id,run_id <>", "sharedKeys[] a,b <>"]
    );
}

const SEAMS: &str = r#"package a

import "example.com/db"

type Store interface {
	Get(id string) string
	Put(id, v string)
}

type Number interface{ ~int | ~float64 }

type ReadWriter interface {
	db.Reader
	Write()
}

type Memory struct{ fallback }

func (m *Memory) Get(id string) string { return id }

func (Memory) Put(id, v string) {}

type Alias = Memory

var _ Store = (*Memory)(nil)
var _ db.Store = &Pg{}
var _ Store = Disk{}
var x Store = Memory{}

func load(id string) string { return get(id) }

//go:noinline
func fast(id string) string { return get(id) }

func (m *Memory) wrap(id string) string { return get(id) }
"#;

#[test]
fn an_interface_that_lists_a_method_is_an_abstraction_and_a_constraint_is_not() {
    let t = tree(SEAMS);
    let s = GO.caps.seams.unwrap();
    let names: Vec<&str> = descendants(t.root_node())
        .into_iter()
        .filter_map(|n| (s.abstraction)(n, SEAMS))
        .map(|n| text_of(&n, SEAMS))
        .collect();
    assert_eq!(names, ["Store", "ReadWriter"]);
}

#[test]
fn an_assertion_to_the_blank_name_implements_and_a_typed_variable_does_not() {
    let t = tree(SEAMS);
    let s = GO.caps.seams.unwrap();
    let found: Vec<String> = descendants(t.root_node())
        .into_iter()
        .flat_map(|n| (s.implements)(n, SEAMS))
        .map(|i| format!("{} {}", i.seam, i.by))
        .collect();
    assert_eq!(found, ["Store Memory", "Store Pg", "Store Disk"]);
}

#[test]
fn a_type_has_its_methods_by_receiver_and_what_it_embeds_or_aliases() {
    let t = tree(SEAMS);
    let s = GO.caps.seams.unwrap();
    let members = s.members.unwrap();
    let found: Vec<String> = descendants(t.root_node())
        .into_iter()
        .flat_map(|n| members(n, SEAMS))
        .map(|(ty, m)| match m {
            Member::Method(m) => format!("{ty}.{m}"),
            Member::Embeds(e) => format!("{ty}<{e}"),
        })
        .collect();
    let want = ["Store.Get", "Store.Put", "ReadWriter<Reader", "ReadWriter.Write", "Memory<fallback", "Memory.Get"];
    assert_eq!(found, [&want[..], &["Memory.Put", "Alias<Memory", "Memory.wrap"]].concat());
}

#[test]
fn a_top_level_function_is_plain_and_a_method_or_a_directed_one_is_not() {
    let t = tree(SEAMS);
    let s = GO.caps.seams.unwrap();
    let nodes = descendants(t.root_node());
    let plain: Vec<usize> =
        nodes.iter().filter_map(|n| (s.plain)(*n, SEAMS)).map(|n| n.start_position().row + 1).collect();
    assert_eq!(plain, [30]);
    let callees: Vec<&str> = nodes.iter().filter_map(|n| (s.callee)(*n, SEAMS)).map(|n| text_of(&n, SEAMS)).collect();
    assert_eq!(callees, ["get", "get", "get"]);
    assert_eq!(nodes.iter().filter(|n| (s.import)(**n)).count(), 1);
}

const LITERALS: &str = r#"package a

import "fmt"

type T struct {
	Name string `json:"name"`
}

var refusal = Refusal{Code: 400, Errors: []string{}, Reason: "access denied for you"}
var dynamic = Refusal{Code: code, Reason: "built around a value"}
var table = map[string]int{"a": 1, "b": -2}
var lookup = map[string]func(){"key here": f}

func f(m map[string]int) error {
	_ = m["index key"]
	fmt.Println("printed to the screen")
	log.Printf("logged for an operator")
	panic("this cannot happen here")
	_ = fmt.Errorf("no user %d found", 3)
	_ = fmt.Errorf("plain error message here")
	return errors.New(`raw error message here`)
}
"#;

#[test]
fn strings_and_composites_of_literals_are_values_and_messages_keys_and_tags_are_not() {
    let t = tree(LITERALS);
    let found = (GO.caps.literals.unwrap().found)(&t, LITERALS);
    let text = |s: &str| Value::Text(s.to_owned());
    let atom = |s: &str| Value::Atom(s.to_owned());
    let refusal = Value::Map(vec![
        ("Code".to_owned(), atom("400")),
        ("Errors".to_owned(), Value::List(vec![])),
        ("Reason".to_owned(), text("access denied for you")),
    ]);
    let table = Value::Map(vec![("a".to_owned(), atom("1")), ("b".to_owned(), atom("-2"))]);
    let want = [
        (refusal, 8),
        (text("built around a value"), 9),
        (table, 10),
        (text("plain error message here"), 19),
        (text("raw error message here"), 20),
    ];
    let got: Vec<(Value, usize)> = found.into_iter().map(|f| (f.value, f.row)).collect();
    assert_eq!(got, want);
}
