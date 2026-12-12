use super::*;
use crate::lang::pack_of;

fn manifest(of: &str) -> &'static Manifest {
    pack_of(of).and_then(|p| p.caps.modules?.manifest).unwrap_or_else(|| unreachable!("{of} reads a manifest"))
}

fn owned(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| (*s).to_owned()).collect()
}

fn mount(name: &str, map: &[(&str, &[&str])]) -> Mount {
    Mount { name: name.to_owned(), map: map.iter().map(|(k, v)| ((*k).to_owned(), owned(v))).collect() }
}

#[test]
fn a_named_mount_answers_its_name_and_subpaths_and_not_a_name_it_only_starts() {
    let m =
        mount("@s/pkg", &[(".", &["p/src/index"]), ("./sub/*", &["p/src/sub/*.ts"]), ("./sub/deep/*", &["p/deep/*"])]);
    assert_eq!(mounted(&m, "@s/pkg"), Some(owned(&["p/src/index"])));
    assert_eq!(mounted(&m, "@s/pkg/sub/a"), Some(owned(&["p/src/sub/a.ts"])));
    // The longest fixed start wins, as Node picks among patterns.
    assert_eq!(mounted(&m, "@s/pkg/sub/deep/b"), Some(owned(&["p/deep/b"])));
    assert_eq!(mounted(&m, "@s/pkg/other"), Some(Vec::new()), "answered, with no path: unresolved");
    assert_eq!(mounted(&m, "@s/pkg-extra"), None);
    assert_eq!(mounted(&m, "react"), None);
}

#[test]
fn a_root_answers_every_name_under_its_folder() {
    assert_eq!(mounted(&Mount::root("svc/src"), "pkg/mod"), Some(owned(&["svc/src/pkg/mod"])));
    assert_eq!(mounted(&Mount::root(""), "pkg"), Some(owned(&["pkg"])));
}

#[test]
fn package_json_exports_conditions_patterns_and_a_built_path_tried_as_its_source() {
    let js = manifest("a.ts");
    let text = r#"{ "name": "@s/core", "exports": {
        ".": { "types": "./dist/index.d.ts", "default": "./dist/index.js" },
        "./money": "./src/money.ts",
        "./util/*": ["./src/util/*.ts"],
        "./hidden": null } }"#;
    let mounts = (js.read)("packages/core/package.json", text);
    assert_eq!(
        mounts,
        [mount(
            "@s/core",
            &[
                (
                    ".",
                    &[
                        "packages/core/dist/index.js",
                        "packages/core/src/index.js",
                        "packages/core/dist/index",
                        "packages/core/src/index"
                    ]
                ),
                ("./hidden", &[]),
                ("./money", &["packages/core/src/money.ts"]),
                ("./util/*", &["packages/core/src/util/*.ts"]),
            ]
        )]
    );
    assert_eq!((js.bare)("@s/core/money"), Some("@s/core/money".to_owned()));
    assert_eq!((js.bare)("./money"), None);
}

#[test]
fn package_json_without_exports_uses_main_then_index_and_one_without_a_name_mounts_nothing() {
    let js = manifest("a.js");
    let mounts = (js.read)("lib/package.json", r#"{ "name": "lib", "main": "./main.js" }"#);
    assert_eq!(
        mounts,
        [mount("lib", &[(".", &["lib/main.js", "lib/index", "lib/src/index"]), ("./*", &["lib/*", "lib/src/*"])])]
    );
    assert!((js.read)("package.json", r#"{ "private": true }"#).is_empty());
    assert!((js.read)("package.json", "not json").is_empty());
}

#[test]
fn pyproject_roots_from_setuptools_poetry_and_hatch_and_always_the_projects_own_folder() {
    let py = manifest("a.py");
    let roots = |path: &str, text: &str| -> Vec<String> {
        (py.read)(path, text).into_iter().flat_map(|m| m.map).flat_map(|(_, v)| v).collect()
    };
    let setuptools = "[tool.setuptools.packages.find]\nwhere = [\"src\"]  # the layout\n";
    assert_eq!(roots("svc/pyproject.toml", setuptools), ["svc/*", "svc/src/*"]);
    let package_dir = "[tool.setuptools]\npackage-dir = {\"\" = \"lib\"}\n";
    assert_eq!(roots("pyproject.toml", package_dir), ["*", "lib/*"]);
    let poetry = "[tool.poetry]\npackages = [{ include = \"w\", from = \"src\" }]\n";
    assert_eq!(roots("w/pyproject.toml", poetry), ["w/*", "w/src/*"]);
    let hatch = "[tool.hatch.build.targets.wheel]\npackages = [\"src/app\"]\n";
    assert_eq!(roots("pyproject.toml", hatch), ["*", "src/*"]);
    // A `where` elsewhere, or one that climbs out, names no root.
    assert_eq!(
        roots("pyproject.toml", "[other]\nwhere = [\"src\"]\n[tool.setuptools.packages.find]\nwhere = [\"../x\"]\n"),
        ["*"]
    );
    assert_eq!((py.bare)("pkg.mod"), Some("pkg/mod".to_owned()));
    assert_eq!((py.bare)(".mod"), None);
}
