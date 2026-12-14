//! `go.mod` read for the change map's mounts and `dependencies`' names.
use super::gomod::{MANIFEST, PACKAGES, module, module_id};
use crate::lang::mounts::mounted;

#[test]
fn a_file_is_its_folders_package_and_a_folder_is_itself() {
    assert_eq!(module_id("internal/db/db.go"), "internal/db");
    assert_eq!(module_id("internal/db/db_test.go"), "internal/db");
    assert_eq!(module_id("main.go"), "");
    assert_eq!(module_id("internal/db"), "internal/db");
}

#[test]
fn the_module_line_mounts_its_folder_and_nothing_else_does() {
    assert_eq!(
        module("// header\nmodule \"example.com/app\" // the app\n\ngo 1.22\n").as_deref(),
        Some("example.com/app")
    );
    assert_eq!(module("go 1.22\nrequire example.com/module v1.0.0\n"), None);
    let mounts = (MANIFEST.read)("svc/go.mod", "module example.com/svc\n");
    let [mount] = &mounts[..] else { panic!("{mounts:?}") };
    let spec = |t: &str| (MANIFEST.bare)(t).unwrap();
    assert_eq!(mounted(mount, &spec("example.com/svc/internal/db")), Some(vec!["svc/internal/db".to_owned()]));
    assert_eq!(mounted(mount, &spec("example.com/svc")), Some(vec!["svc".to_owned()]));
    // The nearest false positive: a module whose path the repository's starts.
    assert_eq!(mounted(mount, &spec("example.com/svcx/api")), None);
    assert_eq!(mounted(mount, &spec("fmt")), None);
    assert_eq!((MANIFEST.bare)("./util"), None);
    let root = (MANIFEST.read)("go.mod", "module example.com/app\n");
    assert_eq!(mounted(&root[0], &spec("example.com/app/pkg")), Some(vec!["pkg".to_owned()]));
}

#[test]
fn an_import_names_each_module_it_may_belong_to_and_the_standard_library_none() {
    assert_eq!(
        (PACKAGES.names)("github.com/spf13/cobra/doc"),
        ["github.com/spf13/cobra/doc", "github.com/spf13/cobra", "github.com/spf13"]
    );
    assert_eq!((PACKAGES.names)("gopkg.in/yaml.v3"), ["gopkg.in/yaml.v3"]);
    for none in ["fmt", "net/http", "C", "./util", "example.com"] {
        assert_eq!((PACKAGES.names)(none), Vec::<String>::new(), "{none}");
    }
}
