use super::super::tests::tree;
use super::{Link, Tree, links};

/// The link of `a` and `b` in a tree of these files.
fn link(entries: &[(&str, &str)], a: &str, b: &str) -> Link {
    let t = tree(entries);
    let input = Tree { files: &t.files, tree: &t.tree, manifests: &t.manifests, roots: &[], workers: 1 };
    links(&input, &[(a, b)]).pop().unwrap()
}

#[test]
fn two_files_no_import_joins_have_none_and_an_import_either_way_is_one() {
    let entries = [
        ("a.ts", "import { b } from './b';\nexport const a = b;\n"),
        ("b.ts", "export const b = 1;\n"),
        ("c.ts", "export const c = 1;\n"),
    ];
    assert_eq!(link(&entries, "a.ts", "b.ts"), Link::Import);
    assert_eq!(link(&entries, "b.ts", "a.ts"), Link::Import);
    assert_eq!(link(&entries, "a.ts", "c.ts"), Link::None);
}

#[test]
fn one_file_between_is_named_and_two_files_that_import_the_same_third_are_not_linked_by_it() {
    let entries = [
        ("a.ts", "import './mid';\n"),
        ("mid.ts", "import './b';\n"),
        ("b.ts", "import './types';\n"),
        ("c.ts", "import './types';\n"),
        ("types.ts", "export type T = 1;\n"),
    ];
    assert_eq!(link(&entries, "b.ts", "a.ts"), Link::Through("mid.ts".to_owned()));
    assert_eq!(link(&entries, "b.ts", "c.ts"), Link::None);
    assert_eq!(link(&entries, "a.ts", "types.ts"), Link::None, "two files between are too far to say why");
}

#[test]
fn files_of_two_languages_cannot_import_each_other_and_that_is_known() {
    let entries = [("api/shape.ts", "export const n = 1;\n"), ("worker/shape.py", "n = 1\n")];
    assert_eq!(link(&entries, "api/shape.ts", "worker/shape.py"), Link::None);
}

#[test]
fn a_file_whose_imports_are_not_followed_is_unknown_and_data_that_is_imported_is_linked() {
    let entries = [
        ("a.ts", "import data from './data.json';\n"),
        ("data.json", "{}\n"),
        ("conf/limits.yaml", "a: 1\n"),
        ("broken.sh", "source \"$DIR/lib.sh\"\n"),
        ("lib.sh", "x=1\n"),
        ("other.sh", "y=1\n"),
    ];
    assert_eq!(link(&entries, "a.ts", "conf/limits.yaml"), Link::Unknown);
    assert_eq!(link(&entries, "a.ts", "data.json"), Link::Import);
    assert_eq!(link(&entries, "broken.sh", "lib.sh"), Link::Unknown, "a path built when the script runs may name it");
    assert_eq!(link(&entries, "broken.sh", "other.sh"), Link::None);
}

#[test]
fn an_import_that_names_the_other_but_was_not_followed_is_unknown() {
    // No pyproject.toml: nothing says that `app/` is a source root.
    let entries = [
        ("app/run.py", "from agent import go\n"),
        ("app/agent.py", "def go(): pass\n"),
        ("app/agents.py", "def stop(): pass\n"),
    ];
    assert_eq!(link(&entries, "app/run.py", "app/agent.py"), Link::Unknown);
    assert_eq!(link(&entries, "app/run.py", "app/agents.py"), Link::None);
}
