//! Where the map could be wrong without saying so (#56): a file no pack
//! reads that a test imports, code whose imports no pack follows, and a
//! deleted file.
use super::tests::{draw, modified, owned, paths, settings, tree};
use super::*;

#[test]
fn a_test_importing_a_file_no_pack_reads_is_reached_when_it_changes_and_the_import_is_not_unresolved() {
    let t = tree(&[
        ("web/src/data.json", "{}"),
        ("web/src/page.css", ".x {}"),
        ("web/src/page.ts", "import \"./page.css\";\nexport const p = 1;\n"),
        ("web/test/data.test.ts", "import d from \"../src/data.json\";\nimport { p } from \"../src/page\";\n"),
    ]);
    let m = draw(&t, &modified(&["web/src/data.json", "web/src/page.css"]), &settings(Vec::new()));
    assert_eq!(
        paths(&m),
        [(
            "web/test/data.test.ts".to_owned(),
            vec![
                owned(&["web/test/data.test.ts", "web/src/data.json"]),
                owned(&["web/test/data.test.ts", "web/src/page.ts", "web/src/page.css"]),
            ]
        )]
    );
    assert!(m.unresolved.is_empty(), "{:?}", m.unresolved);
    assert!(m.unreached.is_empty(), "a file no pack reads is not source: {:?}", m.unreached);
}

#[test]
fn the_nearest_false_positive_a_relative_import_of_a_file_the_tree_lacks_is_still_unresolved() {
    let t = tree(&[("web/test/data.test.ts", "import d from \"../src/gone.json\";\n")]);
    let m = draw(&t, &modified(&["web/test/data.test.ts"]), &settings(Vec::new()));
    let blind: Vec<(&str, &str)> = m.unresolved.iter().map(|u| (u.file.as_str(), u.target.as_str())).collect();
    assert_eq!(blind, [("web/test/data.test.ts", "../src/gone.json")]);
}

#[test]
fn changed_code_whose_imports_no_pack_follows_is_unmapped_not_unreached() {
    // Every pack now names a module for a file: what the map does not follow
    // is a path the code builds when it runs, and what that may name.
    let t = tree(&[
        ("src/lib.rs", "pub fn f() {}\n"),
        ("scripts/run.sh", "source \"$1\"\n"),
        ("scripts/test/helper.sh", "echo hi\n"),
        ("web/src/alone.ts", "export const a = 1;\n"),
    ]);
    let changed = modified(&["scripts/run.sh", "scripts/test/helper.sh", "src/lib.rs", "web/src/alone.ts"]);
    let m = draw(&t, &changed, &settings(Vec::new()));
    assert_eq!(m.unmapped, ["scripts/run.sh", "scripts/test/helper.sh"], "a helper too");
    assert_eq!(m.unreached, ["src/lib.rs", "web/src/alone.ts"], "another language is not what `$1` names");
    assert!(m.tests.is_empty());
}

#[test]
fn a_deleted_files_kind_is_read_from_its_path_and_a_deleted_test_is_not_affected() {
    let t = tree(&[("web/src/a.ts", "export const a = 1;\n")]);
    let changed = [
        ("web/src/b.ts", Status::Deleted),
        ("web/test/b.test.ts", Status::Deleted),
        ("web/test/helpers/render.ts", Status::Deleted),
        ("web/db/001.sql", Status::Deleted),
    ];
    let m = draw(&t, &changed, &settings(Vec::new()));
    let kinds: Vec<(&str, Kind)> = m.changed.iter().map(|c| (c.file.as_str(), c.kind)).collect();
    assert_eq!(
        kinds,
        [
            ("web/db/001.sql", Kind::Other),
            ("web/src/b.ts", Kind::Source),
            ("web/test/b.test.ts", Kind::Test),
            ("web/test/helpers/render.ts", Kind::Support),
        ]
    );
    assert!(m.tests.is_empty() && m.unreached.is_empty() && m.unmapped.is_empty());
}
