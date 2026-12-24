use std::collections::BTreeMap;

use super::*;
use crate::engine::baseline::Entry;

fn args(v: &[&str]) -> Result<Args, String> {
    parse(&v.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>(), Path::new("/repo"))
}

#[test]
fn options_parse_and_a_bad_one_is_a_usage_error() {
    let a = args(&["--tests", "a/**,b/**", "--max", "3", "--record", "--accept-new", "--format", "json"]).unwrap();
    assert_eq!(a.tests, Some(vec!["a/**".to_owned(), "b/**".to_owned()]));
    assert_eq!((a.max, a.record, a.accept_new, a.json, a.plan), (Some(3), true, true, true, false));
    assert_eq!(args(&["--root", "sub"]).unwrap().root, PathBuf::from("/repo/sub"));
    assert_eq!(args(&["--max", "0"]).unwrap_err(), "--max must be a positive integer");
    assert_eq!(args(&["--max", "1.5"]).unwrap_err(), "--max must be a positive integer");
    assert_eq!(args(&["--format", "sarif"]).unwrap_err(), "--format must be text or json");
    assert_eq!(args(&["--tests", "--plan"]).unwrap_err(), "--tests needs a value");
    assert_eq!(
        args(&["--only", "x"]).unwrap_err(),
        "unknown option \"--only\"; `tidemark mutate --help` lists the options"
    );
}

fn entry(n: u32) -> Entry {
    Entry { n, m: None }
}

fn survivor(key: &str) -> Finding {
    Finding::new("mutation", "survived", crate::checks::finding::Severity::Medium, "t.js", 0, key, "m")
}

#[test]
fn recording_follows_this_run_for_mutants_it_ran_and_keeps_the_rest() {
    let was = Baseline {
        entries: BTreeMap::from([
            ("mutation|survived|t.js|killed now".to_owned(), entry(1)),
            ("mutation|survived|t.js|not run".to_owned(), entry(1)),
            ("parse|syntax|a.js|x".to_owned(), entry(2)),
        ]),
        floors: BTreeMap::from([("test-count|t.js|tests".to_owned(), 4)]),
    };
    let executed: BTreeSet<String> = ["mutation|survived|t.js|killed now", "mutation|survived|t.js|new one"]
        .map(str::to_owned)
        .into_iter()
        .collect();
    let mut fresh = vec![survivor("new one")];
    compare(&mut fresh, Some(&was), Some(&["mutation".to_owned()]));
    let shrunk = recorded(Some(&was), &fresh, &executed, false);
    let keys: Vec<&str> = shrunk.entries.keys().map(String::as_str).collect();
    assert_eq!(keys, ["mutation|survived|t.js|not run", "parse|syntax|a.js|x"]);
    assert_eq!(shrunk.floors, was.floors);
    let accepted = recorded(Some(&was), &fresh, &executed, true);
    assert!(accepted.entries.contains_key("mutation|survived|t.js|new one"));
    assert!(!accepted.entries.contains_key("mutation|survived|t.js|killed now"));
}

#[test]
fn every_option_listed_is_taken_and_a_mistyped_one_names_the_nearest() {
    for option in OPTIONS {
        assert!(args(&[option]).err().is_none_or(|e| !e.contains("unknown")), "{option}");
    }
    let e = args(&["--rot", "x"]).unwrap_err();
    assert_eq!(e, "unknown option \"--rot\"; did you mean --root? `tidemark mutate --help` lists the options");
    assert!(args(&["--help", "--rot"]).unwrap().help);
    assert!(args(&["--root", "--help"]).unwrap_err().contains("needs a value"));
}
