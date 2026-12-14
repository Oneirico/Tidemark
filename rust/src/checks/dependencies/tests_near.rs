use super::near::one_slip;
use super::tests::{Repo, run};
use super::{Dependencies, ID, new_dependencies_of};
use crate::checks::Check;
use crate::checks::finding::BaselineState;
use crate::engine::run::{RunOptions, run_checks};

/// The `near-miss` findings' `file key`.
fn near(files: &[(&str, &str)], settings: &str) -> Vec<String> {
    let all = run(files, settings);
    all.into_iter().filter(|(rule, _, _)| rule == "near-miss").map(|(_, file, key)| format!("{file} {key}")).collect()
}

#[test]
fn a_slip_is_a_change_a_swap_or_an_inner_insertion() {
    for (a, b) in [("requests", "reqeusts"), ("requests", "reqests"), ("lodash", "lodahs"), ("express", "expresss")] {
        assert!(one_slip(a, b) && one_slip(b, a), "{a} {b}");
    }
    for (a, b) in [
        ("vue", "vuex"),
        ("react", "preact"),
        ("boto", "boto3"),
        ("boto2", "boto3"),
        ("requests", "requests"),
        ("left-pad", "right-pad"),
    ] {
        assert!(!one_slip(a, b), "{a} {b}");
    }
    assert!(one_slip("pg", "pq"), "a change in a short name is still a slip");
}

#[test]
fn a_dependency_a_slip_from_another_fails_across_manifests() {
    let got = near(
        &[
            ("requirements.txt", "requests==2.32\nreqeusts==1.0\n"),
            ("package.json", r#"{ "dependencies": { "lodash": "4" } }"#),
            ("web/package.json", r#"{ "devDependencies": { "lodahs": "1" } }"#),
            ("fixtures/package.json", r#"{ "dependencies": { "lodasj": "1" } }"#),
        ],
        "{}",
    );
    assert_eq!(got, ["package.json lodahs~lodash", "requirements.txt reqeusts~requests"]);
}

#[test]
fn families_other_registries_and_allowed_pairs_pass() {
    let files = [
        ("package.json", r#"{ "dependencies": { "vue": "3", "vuex": "4", "react": "18", "preact": "10" } }"#),
        ("pyproject.toml", "[project]\nname = \"a\"\ndependencies = [\"boto3\", \"boto\", \"Foo_Bar\", \"foo-bar\"]\n"),
        ("Cargo.toml", "[package]\nname = \"b\"\n[dependencies]\nlodahs = \"1\"\n"),
        ("go.mod", "module example.com/app\nrequire (\n\tgithub.com/lib/pg v1.0.0\n\tgithub.com/lib/pq v1.10.9\n)\n"),
        ("lib/package.json", r#"{ "dependencies": { "lodash": "4" } }"#),
    ];
    assert_eq!(
        near(&files, "{}"),
        ["go.mod github.com/lib/pg~github.com/lib/pq"],
        "pg and pq are a slip until allowed"
    );
    let allow = r#"{ "alike": [{ "names": ["github.com/lib/pq", "github.com/lib/pg"], "because": "two drivers" }] }"#;
    assert_eq!(near(&files, allow), Vec::<String>::new());
}

#[test]
fn alike_needs_two_names_and_a_reason() {
    let ok = |s: &str| Dependencies.validate(&serde_json::from_str(s).unwrap()).is_ok();
    assert!(ok(r#"{ "alike": [{ "names": ["pg", "pq"], "because": "both drivers" }] }"#));
    assert!(!ok(r#"{ "alike": [{ "names": ["pg", "pq"] }] }"#));
    assert!(!ok(r#"{ "alike": [{ "names": ["pg"], "because": "x" }] }"#));
    assert!(!ok(r#"{ "alike": [{ "names": ["pg", "pq"], "because": "x", "why": "y" }] }"#));
}

#[test]
fn new_dependencies_are_listed_with_their_manifest_and_ecosystem() {
    let repo = Repo(std::env::temp_dir().join(format!("tidemark-deps-new-{}", std::process::id())));
    let files = [
        ("package.json", r#"{ "dependencies": { "left-pad": "1" } }"#),
        ("svc/go.mod", "module example.com/svc\nrequire github.com/spf13/cobra v1.8.0\n"),
        ("requirements.txt", "Flask>=3\n"),
    ];
    for (rel, text) in &files {
        let path = repo.0.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    let options = RunOptions { only: Some(vec![ID.to_owned()]), ..RunOptions::default() };
    let mut found = run_checks(&repo.0, &options).unwrap().findings;
    found.iter_mut().for_each(|f| f.baseline = Some(BaselineState::New));
    let got: Vec<(&str, &str, &str)> =
        new_dependencies_of(&found).into_iter().map(|d| (d.name, d.manifest, d.ecosystem)).collect();
    assert_eq!(
        got,
        [
            ("left-pad", "package.json", "npm"),
            ("flask", "requirements.txt", "PyPI"),
            ("github.com/spf13/cobra", "svc/go.mod", "Go")
        ]
    );
    let mut old = found.clone();
    old.iter_mut().for_each(|f| f.baseline = Some(BaselineState::Unchanged));
    assert!(new_dependencies_of(&old).is_empty(), "what the baseline holds is not new");
}
