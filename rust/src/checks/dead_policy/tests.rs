use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

use super::{DeadPolicy, ID};
use crate::checks::Check;
use crate::engine::run::{RunOptions, run_checks};

struct Repo(PathBuf);

impl Drop for Repo {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn findings(files: &[(&str, &str)], settings: &str) -> Vec<String> {
    static N: AtomicU32 = AtomicU32::new(0);
    let n = N.fetch_add(1, Ordering::SeqCst);
    let repo = Repo(std::env::temp_dir().join(format!("tidemark-dead-policy-{}-{n}", std::process::id())));
    let _ = std::fs::remove_dir_all(&repo.0);
    let config = format!(r#"{{ "checks": {{ "{ID}": {settings} }} }}"#);
    let base = [
        ("src/app.ts", "export {};\n"),
        ("src/api/routes.ts", "export {};\n"),
        ("docs/guide.md", "# G\n"),
        ("web/assets/logo.svg", "<svg/>\n"),
        (".tidemark/config.json", config.as_str()),
    ];
    for (rel, text) in base.iter().chain(files) {
        let path = repo.0.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    let options = RunOptions { only: Some(vec![ID.to_owned()]), ..RunOptions::default() };
    let run = run_checks(&repo.0, &options).unwrap();
    run.findings.into_iter().map(|f| format!("{}:{} {}", f.file, f.line, f.key)).collect()
}

#[test]
fn a_path_that_matches_nothing_fails() {
    let owners = "# owners\n/src/gone/ @team\nsrc/api/*.ts @api\n/docs/old.md @docs\n";
    let attributes = "assets/*.svg binary\n";
    let got = findings(&[(".github/CODEOWNERS", owners), ("web/.gitattributes", attributes), ("web/x.txt", "x")], "{}");
    assert_eq!(got, [".github/CODEOWNERS:2 dead-pattern:/src/gone/", ".github/CODEOWNERS:4 dead-pattern:/docs/old.md"]);
}

#[test]
fn a_generic_pattern_a_negation_or_a_class_passes() {
    let owners =
        "* @all\n*.go @go\ndist @build\n**/vendor/ @x\n!/src/gone/\n/src/[ab]/ @x\ndocs/ @docs\n/src/api/ @api\n";
    assert_eq!(findings(&[("CODEOWNERS", owners)], "{}"), Vec::<String>::new());
    assert_eq!(findings(&[("dev/templates/CODEOWNERS", "/src/gone/ @x\n")], "{}"), Vec::<String>::new(), "a template");
    let modules = "[submodule \"libs/x\"]\n\tpath = libs/x\n\turl = u\n";
    assert_eq!(findings(&[("CODEOWNERS", "/libs/x/src/ @x\n"), (".gitmodules", modules)], "{}"), Vec::<String>::new());
    // #169: a folder the walk skips is there, though its files are not listed.
    let vendored = [("CODEOWNERS", "/rust/vendor/ @x\n/rust/gone/ @x\n"), ("rust/vendor/g/LICENSE", "x")];
    assert_eq!(findings(&vendored, "{}"), ["CODEOWNERS:2 dead-pattern:/rust/gone/"]);
    // An ignore list is judged only when named.
    let ignore = "/src/generated/\n";
    assert_eq!(findings(&[(".prettierignore", ignore)], "{}"), Vec::<String>::new());
    let got = findings(&[(".prettierignore", ignore)], r#"{ "files": [".prettierignore"] }"#);
    assert_eq!(got, [".prettierignore:1 dead-pattern:/src/generated/"]);
}

#[test]
fn a_misspelt_setting_is_refused() {
    let settings = serde_json::json!({ "file": [] });
    assert!(DeadPolicy.validate(settings.as_object().unwrap()).is_err());
}
