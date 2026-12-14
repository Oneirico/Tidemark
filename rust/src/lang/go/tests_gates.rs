//! The Go pack's `gates` and `dispatch` read against Go source: what each
//! finds and what it leaves alone. The checks that use them are tested
//! through Go files in `checks/tests_go_gates.rs`.
use std::time::Duration;

use tree_sitter::Tree;

use super::{dispatch, gates};
use crate::lang::gates::{Gates, Value, descendants};
use crate::lang::{GO, captures, compile, parse, text_of};

fn tree(text: &str) -> Tree {
    let parsed = parse(&GO, "a_test.go", text, Duration::from_secs(5));
    assert!(parsed.issues.is_empty(), "{:?}\n{text}", parsed.issues);
    parsed.tree.unwrap()
}

fn cap() -> &'static Gates {
    GO.caps.gates.unwrap()
}

#[test]
fn every_query_compiles_on_the_go_grammar() {
    let queries =
        [gates::ASSIGNMENTS, gates::SITES, gates::LOOPS, dispatch::BRANCHES, dispatch::TABLES, dispatch::LOOKUPS];
    for q in queries {
        assert_eq!(compile(&GO, "a.go", q), Ok(()), "{q}");
    }
}

/// What the expression `expr`, the value of `v := …`, reads as.
fn value_of(expr: &str) -> String {
    let text = format!("package a\n\nfunc f() {{\n\tv := {expr}\n}}\n");
    let t = tree(&text);
    let decl = descendants(t.root_node()).into_iter().find(|n| n.kind() == "short_var_declaration").unwrap();
    let node = decl.child_by_field_name("right").unwrap().named_child(0).unwrap();
    match (cap().value)(node, &text) {
        Value::Env(v) => format!("env {v}"),
        Value::Unset(v) => format!("unset {v}"),
        Value::Name(n) => format!("name {n}"),
        Value::Not(_) => "not".into(),
        Value::And(..) => "and".into(),
        Value::Or(..) => "or".into(),
        Value::Missing(_) => "missing".into(),
        Value::Same(_) => "same".into(),
        Value::Derived(_) => "derived".into(),
        Value::Join(..) => "join".into(),
        Value::Falsy => "falsy".into(),
        _ => "other".into(),
    }
}

#[test]
fn values_read_the_environment_and_what_holds_when_it_is_unset() {
    assert_eq!(value_of("os.Getenv(\"DB\")"), "env DB");
    assert_eq!(value_of("os.LookupEnv(\"DB\")"), "env DB");
    assert_eq!(value_of("os.Getenv(\"DB\") == \"\""), "missing");
    assert_eq!(value_of("os.Getenv(\"DB\") != \"\""), "same");
    assert_eq!(value_of("len(os.Getenv(\"DB\"))"), "same");
    assert_eq!(value_of("!ok"), "not");
    assert_eq!(value_of("a && b"), "and");
    assert_eq!(value_of("a || b"), "or");
    assert_eq!(value_of("strings.Split(src, \"\\n\")"), "derived");
    assert_eq!(value_of("src[4:]"), "derived");
    assert_eq!(value_of("db"), "name db");
    assert_eq!(value_of("nil"), "falsy");
    assert_eq!(value_of("``"), "falsy");
}

#[test]
fn a_variable_read_by_another_name_or_short_mode_is_not_the_environment() {
    assert_eq!(value_of("config.Getenv(\"DB\")"), "derived");
    assert_eq!(value_of("os.Getenv(name)"), "other");
    assert_eq!(value_of("os.Getenv(\"D\\tB\")"), "other");
    assert_eq!(value_of("testing.Short()"), "derived");
}

/// Each gate's condition, its first line as written, and the tests it holds back.
fn sites(text: &str) -> Vec<(String, String, usize)> {
    let t = tree(text);
    let skips = cap().skips.unwrap();
    captures(&GO, "a_test.go", &t, text, skips.sites)
        .iter()
        .filter_map(|m| m.get("cond"))
        .map(|c| {
            let reads = match (cap().value)(c, text) {
                Value::Unset(v) => format!("unset {v}"),
                _ => String::new(),
            };
            (text_of(&c, text).lines().next().unwrap_or("").to_owned(), reads, (skips.held)(c, text))
        })
        .collect()
}

fn site(cond: &str, reads: &str, held: usize) -> (String, String, usize) {
    (cond.to_owned(), reads.to_owned(), held)
}

const SKIPS: &str = "package a\n\nimport \"testing\"\n\n\
func TestDB(t *testing.T) {\n\tif os.Getenv(\"DB\") == \"\" {\n\t\tt.Skip(\"no db\")\n\t}\n}\n\n\
func TestLake(t *testing.T) {\n\tif _, ok := os.LookupEnv(\"LAKE\"); !ok {\n\t\tt.SkipNow()\n\t}\n}\n\n\
func TestToken(t *testing.T) {\n\tif os.Getenv(\"TOKEN\") == \"\" {\n\t\treturn\n\t}\n}\n";

#[test]
fn a_skip_or_an_early_return_under_an_if_gates_the_test_it_is_in() {
    let want =
        [site("os.Getenv(\"DB\") == \"\"", "", 1), site("!ok", "", 1), site("os.Getenv(\"TOKEN\") == \"\"", "", 1)];
    assert_eq!(sites(SKIPS), want);
}

#[test]
fn a_helper_that_skips_holds_back_the_tests_that_call_it_and_one_that_returns_holds_back_none() {
    let text = "package a\n\n\
func needDB(t *testing.T) string {\n\tif os.Getenv(\"DB\") == \"\" {\n\t\tt.Skip(\"no db\")\n\t}\n\treturn \"\"\n}\n\n\
func url() string {\n\tif os.Getenv(\"URL\") == \"\" {\n\t\treturn \"\"\n\t}\n\treturn \"x\"\n}\n\n\
func TestA(t *testing.T) {\n\tneedDB(t)\n}\n\nfunc TestB(t *testing.T) {\n\t_ = needDB(t)\n}\n\n\
func TestC(t *testing.T) {\n\t_ = url()\n}\n";
    let want = [site("os.Getenv(\"DB\") == \"\"", "", 2), site("os.Getenv(\"URL\") == \"\"", "", 0)];
    assert_eq!(sites(text), want);
}

#[test]
fn an_if_that_fails_the_test_or_returns_before_its_end_is_no_gate() {
    let text = "package a\n\n\
func TestA(t *testing.T) {\n\tif os.Getenv(\"DB\") == \"\" {\n\t\tt.Fatal(\"no db\")\n\t}\n\
\tif os.Getenv(\"X\") == \"\" {\n\t\treturn\n\t\tt.Log(1)\n\t}\n}\n";
    assert_eq!(sites(text), Vec::<(String, String, usize)>::new());
}

#[test]
fn a_build_constraint_on_one_tag_of_its_own_holds_back_every_test_in_the_file() {
    let text = "//go:build integration && linux\n\npackage a\n\n\
func TestA(t *testing.T) {}\n\nfunc TestB(t *testing.T) {}\n\nfunc helper() {}\n";
    assert_eq!(sites(text), [site("//go:build integration && linux", "unset integration", 2)]);
}

#[test]
fn a_constraint_of_the_toolchain_a_negation_or_a_choice_is_no_gate() {
    for constraint in ["linux && amd64", "!integration", "integration || e2e", "ignore", "go1.21", "a && b"] {
        let text = format!("//go:build {constraint}\n\npackage a\n\nfunc TestA(t *testing.T) {{}}\n");
        let found = sites(&text);
        assert!(found.iter().all(|(_, reads, _)| reads.is_empty()), "{constraint}: {found:?}");
    }
    // A comment after the package clause constrains nothing.
    let late = "package a\n\n//go:build integration\n\nfunc TestA(t *testing.T) {}\n";
    assert!(sites(late).iter().all(|(_, reads, _)| reads.is_empty()));
}

/// Each name `text` binds, as the checks see it.
fn bound(text: &str) -> Vec<String> {
    let t = tree(text);
    captures(&GO, "a_test.go", &t, text, cap().assignments)
        .iter()
        .filter_map(|m| Some(text_of(&m.get("name")?, text).to_owned()))
        .collect()
}

#[test]
fn the_first_name_of_a_call_is_bound_and_its_error_is_not() {
    let text = "package a\n\nvar top = os.Getenv(\"TOP\")\n\nfunc f() {\n\tsrc, err := os.ReadFile(\"a.go\")\n\
\turl, ok := os.LookupEnv(\"URL\")\n\ta, b := 1, 2\n}\n";
    assert_eq!(bound(text), ["top", "src", "url", "ok"]);
}

/// Each call in `text` that reads a file, as `.name` when qualified.
fn reads(text: &str) -> Vec<String> {
    let t = tree(text);
    let reads = cap().reads.unwrap();
    descendants(t.root_node())
        .into_iter()
        .filter_map(|n| (cap().callee)(n, text))
        .filter(|c| (reads.read)(c))
        .map(|c| format!("{}{}", if c.qualified { "." } else { "" }, c.name))
        .collect()
}

#[test]
fn files_are_read_through_os_and_its_kin_and_not_by_a_bare_name() {
    let text = "package a\n\nfunc f() {\n\tos.ReadFile(\"a.go\")\n\tioutil.ReadFile(\"b.go\")\n\tos.Open(\"c.go\")\n\
\tReadFile(\"d.go\")\n\tos.Stat(\"e.go\")\n}\n";
    assert_eq!(reads(text), [".ReadFile", ".ReadFile", ".Open"]);
}

/// Each assertion in `text`, as written, and whether it bans.
fn assertions(text: &str) -> Vec<(String, bool)> {
    let t = tree(text);
    let reads = cap().reads.unwrap();
    descendants(t.root_node())
        .into_iter()
        .filter(|n| (reads.assertion)(*n, text))
        .map(|n| (text_of(&n, text).to_owned(), (reads.negated)(n, text)))
        .collect()
}

#[test]
fn testify_and_an_if_that_fails_the_test_assert_and_a_ban_is_told_from_a_pin() {
    let text = "package a\n\nfunc TestA(t *testing.T) {\n\tassert.Contains(t, s, \"x\")\n\
\trequire.NotContains(t, s, \"y\")\n\tassert.False(t, strings.Contains(s, \"z\"))\n\
\tif !strings.Contains(s, \"w\") {\n\t\tt.Error(\"missing\")\n\t}\n\
\tif strings.Contains(s, \"v\") {\n\t\tt.Fatalf(\"has %s\", \"v\")\n\t}\n\
\tif strings.Index(s, \"u\") == -1 {\n\t\tt.Fail()\n\t}\n}\n";
    let want = [
        ("assert.Contains(t, s, \"x\")", false),
        ("require.NotContains(t, s, \"y\")", true),
        ("assert.False(t, strings.Contains(s, \"z\"))", true),
        ("!strings.Contains(s, \"w\")", false),
        ("strings.Contains(s, \"v\")", true),
        ("strings.Index(s, \"u\") == -1", false),
    ];
    assert_eq!(assertions(text), want.map(|(a, b)| (a.to_owned(), b)));
}

#[test]
fn an_if_that_logs_or_skips_and_a_call_of_another_library_assert_nothing() {
    let text = "package a\n\nfunc TestA(t *testing.T) {\n\tif !strings.Contains(s, \"w\") {\n\t\tt.Log(\"missing\")\n\t}\n\
\tcheck.Contains(t, s, \"x\")\n}\n";
    assert_eq!(assertions(text), Vec::<(String, bool)>::new());
}

/// Each branch in `text`: its subject and its tag, where the pack reads one.
fn branches(text: &str) -> Vec<(String, String)> {
    let t = tree(text);
    let d = GO.caps.dispatch.unwrap();
    let mut out: Vec<(String, String)> = captures(&GO, "a.go", &t, text, d.branches)
        .iter()
        .filter_map(|m| Some(((d.subject)(m.get("subject")?, text)?, (d.tag)(m.get("tag")?, text)?)))
        .collect();
    out.sort();
    out.dedup();
    out
}

fn pairs(list: &[(&str, &str)]) -> Vec<(String, String)> {
    list.iter().map(|(s, t)| ((*s).to_owned(), (*t).to_owned())).collect()
}

#[test]
fn a_switch_reads_every_value_of_every_case_and_an_equality_either_way_round() {
    let text = "package a\n\nfunc f(c *Cmd) int {\n\tswitch c.Name {\n\tcase \"add\", \"plus\":\n\t\treturn 1\n\
\tcase `rm`:\n\t\treturn 2\n\t}\n\tif c.Kind() == \"call\" || \"name\" != c.Kind() {\n\t\treturn 3\n\t}\n\treturn 0\n}\n";
    let want = [("c.Kind", "call"), ("c.Kind", "name"), ("c.Name", "add"), ("c.Name", "plus"), ("c.Name", "rm")];
    assert_eq!(branches(text), pairs(&want));
}

#[test]
fn constants_sentinels_types_and_sentences_are_no_tags() {
    let text = "package a\n\nfunc f(err error, op token.Token, v any, s string) {\n\tif err == io.EOF || op == token.ADD {\n\t}\n\
\tswitch v.(type) {\n\tcase string:\n\t}\n\tswitch op {\n\tcase KindA:\n\t}\n\tif s == \"not a tag at all\" {\n\t}\n\
\tif os.Getenv(\"X\") == \"y\" {\n\t}\n}\n";
    assert_eq!(branches(text), Vec::<(String, String)>::new());
}

/// Each table's keys and the shape of its first value.
fn tables(text: &str) -> Vec<(Vec<String>, Option<crate::lang::dispatch::Shape>)> {
    let t = tree(text);
    let d = GO.caps.dispatch.unwrap();
    captures(&GO, "a.go", &t, text, d.tables.unwrap())
        .iter()
        .filter_map(|m| m.get("table"))
        .map(|table| {
            let entries = (d.entries)(table, text);
            (entries.iter().map(|e| e.key.clone()).collect(), entries.first().and_then(|e| e.shape))
        })
        .collect()
}

#[test]
fn a_map_literal_keyed_by_strings_is_a_table_and_a_struct_or_slice_is_not() {
    use crate::lang::dispatch::Shape;
    let text = "package a\n\nvar labels = map[string]string{\"add\": \"Add\", \"rm\": \"Remove\", \"a b\": \"x\"}\n\
var handlers = map[string]func(){\"add\": func() {}}\nvar rows = map[string]Row{\"a\": {Name: \"x\"}}\n\
var cfg = Config{Name: \"add\"}\nvar list = []string{\"add\", \"rm\"}\n";
    let want = vec![
        (vec!["add".to_owned(), "rm".to_owned()], Some(Shape::String)),
        (vec!["add".to_owned()], Some(Shape::Function)),
        (vec!["a".to_owned()], Some(Shape::Object)),
    ];
    assert_eq!(tables(text), want);
}

#[test]
fn a_lookup_indexes_by_a_subject() {
    let text = "package a\n\nfunc f(n *Node) {\n\t_ = handlers[n.Kind]\n\t_ = xs[0]\n}\n";
    let t = tree(text);
    let d = GO.caps.dispatch.unwrap();
    let found: Vec<String> = captures(&GO, "a.go", &t, text, d.lookups)
        .iter()
        .filter_map(|m| (d.subject)(m.get("subject")?, text))
        .collect();
    assert_eq!(found, ["n.Kind"]);
}
