//! Rust's dispatch: a `match` on a string or on variants past a catch-all,
//! spread over files, and beside it what looks like it and is not.
use super::tests::{file, keys, run};

/// `n` files, each matching `subject` over `arms` and a last arm `rest`.
fn matches(n: usize, arms: &[&str], rest: &str) -> Vec<(String, String)> {
    (0..n)
        .map(|i| {
            let body: String = arms.iter().map(|a| format!("        {a} => {i},\n")).collect();
            (
                format!("src/m{i}.rs"),
                format!(
                    "pub fn f{i}(c: &Cmd) -> u8 {{\n    match c.kind() {{\n{body}        {rest} => 0,\n    }}\n}}\n"
                ),
            )
        })
        .collect()
}

#[test]
fn a_match_on_a_parsed_command_in_three_modules_is_one_vocabulary() {
    let files = matches(3, &["\"add\"", "\"list\"", "\"rm\""], "_");
    assert_eq!(
        keys(&run(&files)),
        ["src/m0.rs:low:add|list|rm=1", "src/m1.rs:low:add|list|rm=1", "src/m2.rs:low:add|list|rm=1"]
    );
}

#[test]
fn a_match_on_a_parsed_command_inside_one_module_is_not_dispatch() {
    let text = "pub fn run(c: &Cmd) -> u8 {\n    match c.name.as_str() {\n        \"add\" => 1,\n        \"list\" => 2,\n\
                \"rm\" => 3,\n        _ => 0,\n    }\n}\n";
    assert!(run(&[file("src/cli.rs", text)]).is_empty());
}

#[test]
fn variants_past_a_catch_all_spread_over_modules_are_dispatch_and_an_exhaustive_match_is_not() {
    let arms = ["Kind::Add", "Kind::List", "Kind::Rm"];
    assert_eq!(run(&matches(3, &arms, "_")).len(), 3);
    // Without a catch-all, a new variant fails the build at every match.
    assert!(run(&matches(3, &arms, "Kind::Other")).is_empty());
}
