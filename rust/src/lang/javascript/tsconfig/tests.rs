use super::*;

fn texts(entries: &[(&str, &str)]) -> Texts {
    entries.iter().map(|(p, t)| ((*p).to_owned(), (*t).to_owned())).collect()
}

/// Each governing config's aliases as (key, paths, external), and its base.
type Seen = Vec<(Vec<(String, Vec<String>, bool)>, Option<String>)>;

fn seen(entries: &[(&str, &str)], path: &str) -> Seen {
    let t = texts(entries);
    let read = read(&[path], &t);
    let aliases = read.into_iter().next().map(|(_, a)| a).unwrap_or_default();
    aliases.into_iter().map(|a| (a.map.into_iter().map(|p| (p.key, p.paths, p.external)).collect(), a.base)).collect()
}

fn pattern(key: &str, paths: &[&str]) -> (String, Vec<String>, bool) {
    (key.to_owned(), paths.iter().map(|p| (*p).to_owned()).collect(), false)
}

#[test]
fn a_config_that_is_not_json_maps_nothing() {
    assert_eq!(seen(&[("tsconfig.json", "{ nope")], "tsconfig.json"), Vec::new());
    assert_eq!(seen(&[("tsconfig.json", "[]")], "tsconfig.json"), Vec::new());
}

#[test]
fn paths_without_base_url_are_relative_to_their_config_and_with_it_to_the_base() {
    let no_base = r#"{ "compilerOptions": { "paths": { "@/*": ["./src/*"], "env": ["./src/env.d.ts"] } } }"#;
    assert_eq!(
        seen(&[("apps/web/tsconfig.json", no_base)], "apps/web/tsconfig.json"),
        vec![(vec![pattern("@/*", &["apps/web/src/*"]), pattern("env", &["apps/web/src/env"])], None)]
    );
    let base = r#"{ "compilerOptions": { "baseUrl": "./src", "paths": { "~/*": ["lib/*", "vendor/*"] } } }"#;
    assert_eq!(
        seen(&[("apps/web/tsconfig.json", base)], "apps/web/tsconfig.json"),
        vec![(vec![pattern("~/*", &["apps/web/src/lib/*", "apps/web/src/vendor/*"])], Some("apps/web/src".to_owned()))]
    );
    let only_base = r#"{ "compilerOptions": { "baseUrl": "." } }"#;
    assert_eq!(seen(&[("tsconfig.json", only_base)], "tsconfig.json"), vec![(Vec::new(), Some(".".to_owned()))]);
}

#[test]
fn a_target_in_node_modules_or_above_the_root_is_outside_the_tree() {
    let text = r#"{ "compilerOptions": { "paths": { "react": ["./node_modules/@types/react"], "x/*": ["../../../*", "./x/*"] } } }"#;
    let got = seen(&[("web/tsconfig.json", text)], "web/tsconfig.json");
    assert_eq!(
        got,
        vec![(
            vec![("react".to_owned(), Vec::new(), true), ("x/*".to_owned(), vec!["web/x/*".to_owned()], true)],
            None
        )]
    );
}

#[test]
fn extends_chains_relative_and_by_list_with_the_nearer_config_overriding() {
    let entries = [
        ("tsconfig.base.json", r#"{ "compilerOptions": { "baseUrl": ".", "paths": { "$/*": ["shared/*"] } } }"#),
        // Its `paths` replace the base's whole, and stay relative to the base's `baseUrl`.
        (
            "configs/web.json",
            r#"{ "extends": "../tsconfig.base", "compilerOptions": { "paths": { "@/*": ["web/src/*"] } } }"#,
        ),
        ("web/tsconfig.json", r#"{ "extends": ["../configs/web.json", "./missing"] }"#),
    ];
    assert_eq!(seen(&entries, "web/tsconfig.json"), vec![(vec![pattern("@/*", &["web/src/*"])], Some(".".to_owned()))]);
    let t = texts(&entries);
    let mut named = refers(&["web/tsconfig.json".to_owned()], &t);
    named.sort();
    assert_eq!(named, ["configs/web.json", "web/missing", "web/missing.json"]);
}

#[test]
fn extends_a_workspace_package_and_not_one_outside_the_tree() {
    let entries = [
        ("packages/tsconfig/package.json", r#"{ "name": "@acme/tsconfig" }"#),
        ("packages/tsconfig/tsconfig.json", r#"{ "compilerOptions": { "baseUrl": "." } }"#),
        ("packages/tsconfig/react.json", r#"{ "compilerOptions": { "paths": { "@ui/*": ["./ui/*"] } } }"#),
        ("a/tsconfig.json", r#"{ "extends": "@acme/tsconfig/react" }"#),
        ("b/tsconfig.json", r#"{ "extends": "@acme/tsconfig" }"#),
        ("c/tsconfig.json", r#"{ "extends": "@tsconfig/node20/tsconfig.json" }"#),
    ];
    assert_eq!(seen(&entries, "a/tsconfig.json"), vec![(vec![pattern("@ui/*", &["packages/tsconfig/ui/*"])], None)]);
    assert_eq!(seen(&entries, "b/tsconfig.json"), vec![(Vec::new(), Some("packages/tsconfig".to_owned()))]);
    assert_eq!(seen(&entries, "c/tsconfig.json"), Vec::new());
}

#[test]
fn a_solution_config_maps_what_its_references_map_and_a_loop_ends() {
    let entries = [
        (
            "web/tsconfig.json",
            r#"{ "files": [], "references": [{ "path": "./tsconfig.node.json" }, { "path": "./app" }] }"#,
        ),
        ("web/tsconfig.node.json", r#"{ "compilerOptions": {} }"#),
        ("web/app/tsconfig.json", r#"{ "compilerOptions": { "paths": { "@/*": ["./src/*"] } } }"#),
        ("loop/tsconfig.json", r#"{ "extends": "./b.json" }"#),
        ("loop/b.json", r#"{ "extends": "./tsconfig.json" }"#),
    ];
    assert_eq!(seen(&entries, "web/tsconfig.json"), vec![(vec![pattern("@/*", &["web/app/src/*"])], None)]);
    assert_eq!(seen(&entries, "loop/tsconfig.json"), Vec::new());
}

#[test]
fn what_a_config_is_called() {
    for yes in ["tsconfig.json", "tsconfig.base.json", "jsconfig.json", "tsconfig.app.json"] {
        assert!(named(yes), "{yes}");
    }
    for no in ["package.json", "tsconfig.ts", "base.json", "my-tsconfig.json"] {
        assert!(!named(no), "{no}");
    }
}
