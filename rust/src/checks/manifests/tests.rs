use super::*;

#[test]
fn package_json_names_itself_and_every_kind_of_dependency() {
    let got = package_json(
        r#"{ "name": "a", "dependencies": { "b": "1" }, "devDependencies": { "c": "1" }, "peerDependencies": { "d": "1" } }"#,
    );
    assert_eq!(got, Declared { own: vec!["a".into()], deps: vec!["b".into(), "c".into(), "d".into()] });
    assert_eq!(package_json("not json"), Declared::default());
}

#[test]
fn cargo_reads_tables_renames_and_the_library_name() {
    let got = cargo(
        "[package]\nname = \"gate\"\n[lib]\nname = \"gate_lib\"\n[dependencies]\nserde_json = \"1\"\nfoo = { package = \"real-foo\" }\n\
         [dependencies.regex]\nversion = \"1\"\n[target.'cfg(unix)'.dev-dependencies]\nlibc.workspace = true # pinned\n",
    );
    assert_eq!(got.own, ["gate", "gate-lib"]);
    assert_eq!(got.deps, ["serde-json", "foo", "real-foo", "regex", "libc"]);
}

#[test]
fn pyproject_reads_only_dependency_lists_strictly() {
    let text = "[project]\nname = \"My_Pkg\"\ndescription = \"A fast tool\"\ndependencies = [\n  \"Requests[socks]>=2\", # web\n  \"PyYAML\",\n]\n\
                [project.optional-dependencies]\nfast = [\"ujson\"]\n[dependency-groups]\ndev = [\"pytest\", { include-group = \"lint\" }]\n\
                [build-system]\nrequires = [\"hatchling\"]\n[tool.poetry.group.dev.dependencies]\npython = \"^3.11\"\nblack = \"*\"\n";
    let got = pyproject(text);
    assert_eq!(got.own, ["my-pkg"]);
    assert_eq!(got.deps, ["requests", "pyyaml", "ujson", "pytest", "hatchling", "black"]);
    assert!(pyproject_generous(text).contains(&"a".to_owned()), "generous reads every quoted word");
}

#[test]
fn requirements_and_julia_projects() {
    assert_eq!(requirements("# c\n-r base.txt\nFoo_Bar[x]>=1\n\n"), ["foo-bar"]);
    let got = julia_project("name = \"P\"\n[deps]\nA = \"u\"\n[compat]\njulia = \"1\"\n[extras]\nTest = \"u\"\n");
    assert_eq!(got, Declared { own: vec!["P".into()], deps: vec!["A".into(), "Test".into()] });
}
