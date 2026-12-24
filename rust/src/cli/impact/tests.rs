use std::path::Path;

use super::*;

fn args(list: &[&str]) -> Result<Args, String> {
    let argv: Vec<String> = list.iter().map(|s| (*s).to_owned()).collect();
    parse(&argv, Path::new("/repo"))
}

#[test]
fn impact_takes_a_base_a_root_and_an_output_relative_to_where_it_runs() {
    let a = args(&["--base", "main", "--root", "sub", "--output", "map.json"]).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(a.base.as_deref(), Some("main"));
    assert_eq!(a.root, Path::new("/repo/sub"));
    assert_eq!(a.output.as_deref(), Some(Path::new("/repo/map.json")));
}

#[test]
fn impact_without_a_base_or_with_an_unknown_flag_is_refused_and_help_needs_none() {
    assert_eq!(args(&[]).err().as_deref(), Some("impact needs --base <commit>: the map is of one change"));
    assert_eq!(args(&["--base"]).err().as_deref(), Some("--base needs a value"));
    assert_eq!(
        args(&["--base", "main", "--format", "text"]).err().as_deref(),
        Some("unknown option \"--format\"; `tidemark impact --help` lists the options")
    );
    assert!(args(&["--help"]).is_ok_and(|a| a.help));
}

#[test]
fn every_option_listed_is_taken_and_a_mistyped_one_names_the_nearest() {
    for option in OPTIONS {
        assert!(args(&[option]).err().is_none_or(|e| !e.contains("unknown")), "{option}");
    }
    let e = args(&["--rot", "x"]).unwrap_err();
    assert_eq!(e, "unknown option \"--rot\"; did you mean --root? `tidemark impact --help` lists the options");
    assert!(args(&["--help", "--rot"]).unwrap().help);
    assert!(args(&["--root", "--help"]).unwrap_err().contains("needs a value"));
}
