use super::*;

fn alias(map: &[(&str, &[&str], bool)], base: Option<&str>) -> Alias {
    let map = map
        .iter()
        .map(|(key, paths, external)| Pattern {
            key: (*key).to_owned(),
            paths: paths.iter().map(|p| (*p).to_owned()).collect(),
            external: *external,
        })
        .collect();
    Alias { map, base: base.map(str::to_owned) }
}

fn owned(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| (*s).to_owned()).collect()
}

#[test]
fn an_exact_key_beats_a_pattern_and_the_longest_fixed_start_wins() {
    let a = alias(
        &[
            ("@/*", &["web/src/*"], false),
            ("@/lib/*", &["web/lib/*", "web/vendor/*"], false),
            ("config", &["web/config/index"], false),
        ],
        None,
    );
    assert_eq!(aliased(&a, "@/cart"), Some((owned(&["web/src/cart"]), true)));
    // Every target, in the order written: the first that is a file wins.
    assert_eq!(aliased(&a, "@/lib/money"), Some((owned(&["web/lib/money", "web/vendor/money"]), true)));
    assert_eq!(aliased(&a, "config"), Some((owned(&["web/config/index"]), true)));
}

#[test]
fn the_nearest_false_positive_a_package_no_key_matches_is_not_aliased() {
    let a = alias(&[("@/*", &["web/src/*"], false), ("config", &["web/config"], false)], None);
    assert_eq!(aliased(&a, "@scope/pkg"), None);
    assert_eq!(aliased(&a, "react"), None);
    assert_eq!(aliased(&a, "config/sub"), None, "an exact key answers only itself");
}

#[test]
fn a_catch_all_or_a_key_into_node_modules_matches_but_a_miss_is_no_evidence() {
    let a = alias(&[("*", &["web/types/*"], false), ("react", &[], true)], None);
    assert_eq!(aliased(&a, "lodash"), Some((owned(&["web/types/lodash"]), false)));
    assert_eq!(aliased(&a, "react"), Some((Vec::new(), false)));
}

#[test]
fn the_nearest_config_is_the_closest_folder_and_tsconfig_wins_within_one() {
    let configs = ["tsconfig.json", "apps/web/jsconfig.json", "apps/web/tsconfig.json", "apps/api/jsconfig.json"];
    let has = |p: &str| configs.iter().find(|c| **c == p).copied();
    let names = ["tsconfig.json", "jsconfig.json"];
    assert_eq!(nearest("apps/web/src/a/b.ts", &names, &has), Some("apps/web/tsconfig.json"));
    assert_eq!(nearest("apps/api/src/b.js", &names, &has), Some("apps/api/jsconfig.json"));
    assert_eq!(nearest("tools/x.ts", &names, &has), Some("tsconfig.json"));
    assert_eq!(nearest("x.ts", &names, &has), Some("tsconfig.json"));
    assert_eq!(nearest("x.ts", &names, &|_| None), None);
}

#[test]
fn configs_reads_manifests_and_aliases_and_follows_extends_once_each() {
    let files = owned(&[
        "apps/web/src/a.ts",
        "apps/web/tsconfig.json",
        "configs/shared.json",
        "configs/strict.json",
        "data/big.json",
        "package.json",
        "pyproject.toml",
    ]);
    let text = |rel: &str| -> Option<String> {
        Some(
            match rel {
                "apps/web/tsconfig.json" => r#"{ "extends": "../../configs/shared" }"#,
                "configs/shared.json" => r#"{ "extends": ["./strict.json", "./gone.json"] }"#,
                "configs/strict.json" => "{}",
                "package.json" => r#"{ "name": "root" }"#,
                "pyproject.toml" => "[project]\nname = \"x\"\n",
                _ => return None,
            }
            .to_owned(),
        )
    };
    let mut reads = Vec::new();
    let got = configs(&files, &mut |rel| {
        reads.push(rel.to_owned());
        text(rel)
    });
    let paths: Vec<&str> = got.iter().map(|(p, _)| p.as_str()).collect();
    assert_eq!(
        paths,
        ["apps/web/tsconfig.json", "configs/shared.json", "configs/strict.json", "package.json", "pyproject.toml"]
    );
    reads.sort();
    let before = reads.len();
    reads.dedup();
    assert_eq!(reads.len(), before, "no file is read twice");
    assert!(!reads.contains(&"data/big.json".to_owned()), "a JSON file no config names is not read");
}
