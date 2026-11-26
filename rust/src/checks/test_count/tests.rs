use super::harness::outputs;
use super::*;

fn floors(files: &[(&str, &str)]) -> Vec<(String, String, u64)> {
    outputs(&TestCount, serde_json::json!({}), files)
        .into_iter()
        .filter_map(|o| match o {
            Output::Floor { file, key, value } => Some((file, key, value)),
            Output::Finding(_) => None,
        })
        .collect()
}

fn floor(file: &str, value: u64) -> (String, String, u64) {
    (file.to_owned(), "tests".to_owned(), value)
}

#[test]
fn each_test_file_floors_its_definitions_in_every_language() {
    let found = floors(&[
        (
            "test/a.test.js",
            "describe(\"g\", () => {\n  it(\"a\", () => {});\n  test.each([1, 2])(\"b %i\", () => {});\n  it.skip(\"c\", () => {});\n  const s = \"it(\";\n});\n",
        ),
        ("tests/test_a.py", "def test_a():\n    pass\n\nasync def test_b():\n    pass\n\ndef helper():\n    pass\n"),
        ("test/runtests.jl", "@testset \"g\" begin\n  @test 1 == 1\n  @test_throws ErrorException f()\nend\n"),
    ]);
    assert_eq!(found, [floor("test/a.test.js", 3), floor("tests/test_a.py", 2), floor("test/runtests.jl", 2)]);
}

#[test]
fn runtime_files_helpers_and_shell_have_no_floor() {
    let found = floors(&[
        ("src/a.js", "it(\"looks like a test\", () => {});\n"),
        ("test/helpers.js", "export const make = () => ({});\n"),
        ("test/run.sh", "it() { :; }\nit x\n"),
    ]);
    assert!(found.is_empty(), "{found:?}");
}

#[test]
fn settings_are_refused_by_name() {
    let mut s = serde_json::Map::new();
    s.insert("min".into(), serde_json::json!(1));
    assert_eq!(TestCount.validate(&s), Err("min: unknown setting".to_owned()));
}
