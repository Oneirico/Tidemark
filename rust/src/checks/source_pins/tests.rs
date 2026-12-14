use std::path::{Path, PathBuf};

use super::*;
use crate::checks::finding::Scope;

fn keys(files: &[(&str, &str)]) -> Vec<String> {
    let sources: Vec<SourceFile> = files
        .iter()
        .map(|(rel, text)| {
            let pack = crate::lang::pack_of(rel).unwrap();
            let is_test = rel.starts_with("test/") || rel.starts_with("tests/");
            SourceFile::new(PathBuf::from(rel), (*rel).to_owned(), pack, is_test, Scope::Runtime, (*text).to_owned())
        })
        .collect();
    let ctx = Ctx::new(Path::new("."), &sources);
    let mut out: Vec<String> = SourcePins
        .run(&ctx, &serde_json::Map::new())
        .into_iter()
        .filter_map(|o| match o {
            Output::Finding(f) => Some(format!("{}:{}:{}={}", f.file, f.rule, f.key, f.measure.unwrap_or(0))),
            _ => None,
        })
        .collect();
    out.sort();
    out
}

const GATE: &str = "export async function lookup(req) {\n  await assertAllowed(req);\n  return find(req.id);\n}\n";

#[test]
fn javascript_one_runtime_files_text_asserted_is_a_pin_per_target_measured_by_its_pins() {
    let test = r#"import { readFileSync } from "node:fs";
const src = readFileSync(new URL("../src/gate.ts", import.meta.url), "utf8");
const body = src.slice(src.indexOf("lookup"));
test("the gate is asked", () => {
  assert.match(body, /await assertAllowed\(req\);/);
  assert.ok(src.includes("find(req.id)"));
});
const read = (p) =>
  readFileSync(new URL(`../src/${p}`, import.meta.url), "utf8");
test("through a helper", () => { assert.match(read("other.ts"), /x = 1/); });
"#;
    let files = [("src/gate.ts", GATE), ("src/other.ts", "export const x = 1;\n"), ("test/gate.test.ts", test)];
    assert_eq!(keys(&files), ["test/gate.test.ts:pin:src/gate.ts=2", "test/gate.test.ts:pin:src/other.ts=1"]);
}

#[test]
fn javascript_a_ban_a_walk_a_fixture_and_a_parsed_ast_are_not_pins() {
    let test = r#"import { readFileSync, readdirSync } from "node:fs";
const src = readFileSync("src/gate.ts", "utf8");
test("never logs", () => { assert.doesNotMatch(src, /console\./); assert.ok(!src.includes("eval(")); });
test("no file logs", () => { for (const f of readdirSync("src")) assert.doesNotMatch(readFileSync(`src/${f}`, "utf8"), /console/); });
test("the linter flags the fixture", () => { const text = readFileSync("test/fixtures/bad.ts", "utf8"); assert.match(lint(text), /eval/); });
const ast = ts.createSourceFile("g.ts", readFileSync("src/gate.ts", "utf8"));
test("walks the AST", () => { assert.equal(ast.statements.length, 1); });
test("calls the code", async () => { await assert.rejects(lookup({ id: "x" }), /denied/); });
test("expects absence", () => { expect(src).not.toContain("debugger"); expect(src.indexOf("TODO")).toBe(-1); });
"#;
    let files = [("src/gate.ts", GATE), ("test/fixtures/bad.ts", "eval(x);\n"), ("test/guard.test.ts", test)];
    assert_eq!(keys(&files), Vec::<String>::new());
}

#[test]
fn a_loop_over_named_files_pins_each() {
    let test = "const CONTROLS = [\"src/a.ts\", \"src/b.ts\"];\ntest(\"each says const\", () => { for (const p of CONTROLS) assert.match(readFileSync(p, \"utf8\"), /const/); });\n";
    let files =
        [("src/a.ts", "export const a = 1;\n"), ("src/b.ts", "export const b = 2;\n"), ("test/both.test.ts", test)];
    assert_eq!(keys(&files), ["test/both.test.ts:pin:src/a.ts=1", "test/both.test.ts:pin:src/b.ts=1"]);
}

#[test]
fn a_path_held_by_a_name_is_followed_into_the_read() {
    // The line scanner followed only lists and parenthesised groups; a plain
    // string bound to a name and read later pins the file just the same.
    let test = "const GATE = \"src/gate.ts\";\ntest(\"g\", () => { expect(readFileSync(GATE, \"utf8\")).toContain(\"find\"); });\n";
    assert_eq!(keys(&[("src/gate.ts", GATE), ("test/g.test.ts", test)]), ["test/g.test.ts:pin:src/gate.ts=1"]);
}

#[test]
fn a_helper_reading_a_fixed_file_pins_it_where_it_is_asserted() {
    let test = "function gateSource() {\n  return readFileSync(\"src/gate.ts\", \"utf8\");\n}\ntest(\"g\", () => { assert.match(gateSource(), /find/); });\ntest(\"h\", () => { assert.equal(lookup(1), 2); });\n";
    assert_eq!(keys(&[("src/gate.ts", GATE), ("test/h.test.ts", test)]), ["test/h.test.ts:pin:src/gate.ts=1"]);
}

#[test]
fn a_path_no_file_of_the_run_is_names_nothing() {
    // The line scanner reported an unresolved literal under its own name;
    // no file of the run is a file the repository excludes, or one the test
    // writes before reading it — neither is production code pinned.
    let test = "writeFileSync(\"out/gen.ts\", generate());\ntest(\"g\", () => { assert.match(readFileSync(\"out/gen.ts\", \"utf8\"), /x/); });\n";
    assert_eq!(keys(&[("test/gen.test.ts", test)]), Vec::<String>::new());
}

const PY_TEST: &str = r#"SRC = Path(__file__).parent.parent / "pkg"
def test_gated():
    text = (SRC / "server.py").read_text()
    assert "gate_answer(answer, context)" in text
    assert "print(" not in text
def test_every_file():
    assert all("eval(" not in p.read_text() for p in SRC.rglob("*.py"))
"#;

#[test]
fn python_reads_are_pins_and_bans_are_not() {
    let files = [("pkg/server.py", "answer = gate_answer(answer, context)\n"), ("tests/test_gate.py", PY_TEST)];
    assert_eq!(keys(&files), ["tests/test_gate.py:pin:pkg/server.py=1"]);
}

#[test]
fn python_a_unittest_assertion_on_read_text_is_a_pin_and_assert_not_in_is_not() {
    let test = "class T(TestCase):\n    def setUp(self):\n        self.text = open(\"pkg/server.py\").read()\n    def test_a(self):\n        src = open(\"pkg/server.py\").read()\n        self.assertIn(\"gate\", src)\n        self.assertNotIn(\"print\", src)\n";
    assert_eq!(
        keys(&[("pkg/server.py", "x = 1\n"), ("tests/test_t.py", test)]),
        ["tests/test_t.py:pin:pkg/server.py=1"]
    );
}

#[test]
fn julia_reads_are_pins_and_negations_are_not() {
    let test = "src = read(joinpath(@__DIR__, \"..\", \"src\", \"Solve.jl\"), String)\n@test occursin(\"solve(x)\", src)\n@test !occursin(\"@eval\", src)\n@test solve(2) == 2\n";
    assert_eq!(
        keys(&[("src/Solve.jl", "solve(x) = x\n"), ("test/runtests.jl", test)]),
        ["test/runtests.jl:pin:src/Solve.jl=1"]
    );
}

#[test]
fn a_reassigned_name_no_longer_holds_the_text() {
    let test = "let src = readFileSync(\"src/gate.ts\", \"utf8\");\nsrc = lookup(1);\ntest(\"g\", () => { assert.match(src, /x/); });\n";
    assert_eq!(keys(&[("src/gate.ts", GATE), ("test/r.test.ts", test)]), Vec::<String>::new());
}

#[test]
fn the_closest_file_ending_with_the_literal_is_the_target() {
    let by_rel: HashMap<&str, &SourceFile> = HashMap::new();
    assert_eq!(resolve("gate.ts", "test/a.test.ts", &by_rel), None);
    let files = [("a/src/gate.ts", GATE), ("b/src/gate.ts", GATE), ("b/test/x.test.ts", "")];
    let sources: Vec<SourceFile> = files
        .iter()
        .map(|(rel, text)| {
            let pack = crate::lang::pack_of(rel).unwrap();
            SourceFile::new(PathBuf::from(rel), (*rel).to_owned(), pack, false, Scope::Runtime, (*text).to_owned())
        })
        .collect();
    let by_rel: HashMap<&str, &SourceFile> = sources.iter().map(|f| (f.rel.as_str(), f)).collect();
    assert_eq!(resolve("src/gate.ts", "b/test/x.test.ts", &by_rel), Some("b/src/gate.ts"));
    assert_eq!(resolve("../src/gate.ts", "a/test/x.test.ts", &by_rel), Some("a/src/gate.ts"));
    assert_eq!(resolve("../../src/gate.ts", "b/test/x.test.ts", &by_rel), Some("b/src/gate.ts"));
}

#[test]
fn settings_are_refused_by_name() {
    let mut s = serde_json::Map::new();
    assert_eq!(SourcePins.validate(&s), Ok(()));
    s.insert("tests".into(), serde_json::json!([]));
    assert_eq!(SourcePins.validate(&s), Err("tests: unknown setting".to_owned()));
}

#[test]
fn python_a_walk_that_leaves_one_file_out_does_not_pin_it_and_a_read_of_it_does() {
    // #116: the walk reads what it finds; `door.py` is named only to skip it.
    let test = r#"SRC = Path(__file__).resolve().parents[1] / "src" / "pkg"
DOOR = {"door.py"}
def test_only_the_door_constructs_a_cursor():
    found = [f"{p.name}:{n}" for p in SRC.rglob("*.py") if p.name not in DOOR
             for n, line in enumerate(p.read_text().splitlines(), 1) if re.search(r"Cursor\(", line)]
    assert found == []
"#;
    let files = [("src/pkg/door.py", "c = Cursor()\n"), ("src/pkg/other.py", "x = 1\n")];
    let walk = [files[0], files[1], ("tests/test_door.py", test)];
    assert_eq!(keys(&walk), Vec::<String>::new());
    let pin = "def test_door():\n    assert \"Cursor(\" in (SRC / \"door.py\").read_text()\n";
    let read = [files[0], files[1], ("tests/test_door.py", pin)];
    assert_eq!(keys(&read), ["tests/test_door.py:pin:src/pkg/door.py=1"]);
}

#[test]
fn javascript_a_walk_that_filters_one_file_out_does_not_pin_it_and_a_read_of_it_does() {
    let test = r#"test("no raw colours", () => {
  const offenders = readdirSync("src").map((f) => "src/" + f)
    .filter((f) => !f.endsWith("tokens.ts"))
    .filter((f) => /#[0-9a-f]{3}/.test(readFileSync(f, "utf8")));
  assert.deepEqual(offenders, []);
});
"#;
    let files = [("src/tokens.ts", "export const red = \"#f00\";\n"), ("src/a.ts", "export const a = 1;\n")];
    assert_eq!(keys(&[files[0], files[1], ("test/tokens.test.ts", test)]), Vec::<String>::new());
    let pin = "test(\"t\", () => { assert.match(readFileSync(\"src/tokens.ts\", \"utf8\"), /red/); });\n";
    assert_eq!(keys(&[files[0], files[1], ("test/tokens.test.ts", pin)]), ["test/tokens.test.ts:pin:src/tokens.ts=1"]);
}

// A walk behind a helper, the test file's own or a sibling's, reads what it finds too.
const TOKENS: [(&str, &str); 2] =
    [("src/tokens.ts", "export const red = \"#f00\";\n"), ("src/a.ts", "export const a = 1;\n")];
const SOURCES: &str = r#"function sources(dir) {
  return readdirSync(dir).flatMap((name) => {
    const full = path.join(dir, name);
    return statSync(full).isDirectory() ? sources(full) : [full];
  });
}
"#;
const OFFENDERS: &str = r#"test("no raw colours", () => {
  const offenders = tree("src")
    .filter((f) => !f.endsWith("tokens.ts"))
    .filter((f) => /#[0-9a-f]{3}/.test(readFileSync(f, "utf8")));
  assert.deepEqual(offenders, []);
});
"#;
const PIN: &str = "test(\"t\", () => { assert.match(readFileSync(\"src/tokens.ts\", \"utf8\"), /red/); });\n";

#[test]
fn javascript_a_walk_through_a_local_helper_does_not_pin_the_file_it_leaves_out_and_a_read_beside_it_does() {
    let walk = format!("{SOURCES}const tree = (d) => sources(d);\n{OFFENDERS}");
    assert_eq!(keys(&[TOKENS[0], TOKENS[1], ("test/tokens.test.ts", &walk)]), Vec::<String>::new());
    let both = format!("{walk}{PIN}");
    assert_eq!(
        keys(&[TOKENS[0], TOKENS[1], ("test/tokens.test.ts", &both)]),
        ["test/tokens.test.ts:pin:src/tokens.ts=1"]
    );
}

#[test]
fn javascript_a_walk_through_an_imported_helper_does_not_pin_and_a_helper_that_does_not_walk_does() {
    let helper = format!("export {SOURCES}");
    let test = format!("import {{ sources as tree }} from \"./helpers\";\n{OFFENDERS}");
    let walk = [TOKENS[0], TOKENS[1], ("test/helpers.ts", helper.as_str()), ("test/tokens.test.ts", &test)];
    assert_eq!(keys(&walk), Vec::<String>::new());
    // The same name, no walk: the literal is the file the test reads.
    let fixed = "export function sources(dir) { return [dir + \"/tokens.ts\"]; }\n";
    let read = [TOKENS[0], TOKENS[1], ("test/helpers.ts", fixed), ("test/tokens.test.ts", &test)];
    assert_eq!(keys(&read), ["test/tokens.test.ts:pin:src/tokens.ts=1"]);
}

#[test]
fn python_a_walk_through_a_sibling_helper_does_not_pin_and_a_read_beside_it_does() {
    let helper = "def sources(root):\n    return sorted(root.rglob(\"*.py\"))\n";
    let test = r#"from helpers import sources
def test_only_the_door_constructs_a_cursor():
    found = [p.name for p in sources(SRC) if p.name != "door.py" and "Cursor(" in p.read_text()]
    assert found == []
"#;
    let files = [("src/pkg/door.py", "c = Cursor()\n"), ("src/pkg/other.py", "x = 1\n"), ("tests/helpers.py", helper)];
    let walk = [files[0], files[1], files[2], ("tests/test_door.py", test)];
    assert_eq!(keys(&walk), Vec::<String>::new());
    let both = format!("{test}def test_door():\n    assert \"Cursor(\" in (SRC / \"door.py\").read_text()\n");
    let read = [files[0], files[1], files[2], ("tests/test_door.py", both.as_str())];
    assert_eq!(keys(&read), ["tests/test_door.py:pin:src/pkg/door.py=1"]);
}

#[test]
fn rust_a_runtime_files_text_asserted_is_a_pin_and_a_fixture_or_a_ban_is_not() {
    let test = "const GATE: &str = include_str!(\"../src/gate.rs\");\n\
                #[test]\nfn gated() {\n    assert!(GATE.contains(\"assert_allowed(req)?\"));\n    assert!(!GATE.contains(\"unwrap()\"));\n\
                let src = std::fs::read_to_string(\"src/other.rs\").unwrap();\n    assert!(src.contains(\"x = 1\"));\n\
                assert_eq!(render(), include_str!(\"fixtures/expected.txt\"));\n\
                assert!(parse(include_str!(\"../src/other.rs\")).is_ok());\n}\n";
    let files = [
        ("src/gate.rs", "pub fn lookup(req: Req) -> R { assert_allowed(req)?; find(req) }\n"),
        ("src/other.rs", "pub const X: u8 = 1;\n"),
        ("tests/gate.rs", test),
    ];
    assert_eq!(keys(&files), ["tests/gate.rs:pin:src/gate.rs=1", "tests/gate.rs:pin:src/other.rs=1"]);
}
