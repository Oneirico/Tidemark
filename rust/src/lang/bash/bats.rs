//! bats' `@test "name" {`, which the Bash grammar does not know. bats itself
//! reads a `.bats` file by turning each such line into a function before Bash
//! sees it; Tidemark does the same, in place: `@test "adds two" {` reads as
//! `@test()          {`, so a test is a `function_definition` named `@test`
//! whose body is a `compound_statement`, and every byte stays where it was.
//! The test's own name is read back from the file (`header`).

/// The text the grammar reads for a `.bats` file; None for any other file,
/// or one without a test.
pub(super) fn prepare(path: &str, text: &str) -> Option<String> {
    if !path.ends_with(".bats") {
        return None;
    }
    let mut out = String::with_capacity(text.len());
    let mut changed = false;
    for line in text.split_inclusive('\n') {
        match header(line) {
            Some((at, name)) => {
                // `@test` and what leads it, `()`, then blanks over the name up to the `{`.
                let open = at + MARK.len();
                let close = open + name.len();
                out.push_str(line.get(..open)?);
                out.push_str("()");
                out.push_str(&" ".repeat(close.checked_sub(open + 2)?));
                out.push_str(line.get(close..)?);
                changed = true;
            }
            None => out.push_str(line),
        }
    }
    changed.then_some(out)
}

const MARK: &str = "@test";

/// Where a test's header line puts `@test`, and what lies between it and the
/// `{` that ends the line: the name, with the blanks around it. The form
/// bats' own preprocessor takes: `@test`, a blank, a name, a blank, `{`.
pub(super) fn header(line: &str) -> Option<(usize, &str)> {
    let at = line.len() - line.trim_start_matches([' ', '\t']).len();
    let rest = line.get(at..)?.strip_prefix(MARK)?;
    let rest = rest.trim_end_matches(['\n', '\r', ' ', '\t']).strip_suffix('{')?;
    let blank = |c: Option<char>| matches!(c, Some(' ' | '\t'));
    let named = !rest.trim().is_empty() && blank(rest.chars().next()) && blank(rest.chars().last());
    named.then_some((at, rest))
}

/// A test's name, as bats reports it: the words between `@test` and `{`, with
/// the quotes around them removed. None when `line` is not a test's header.
pub(super) fn name(line: &str) -> Option<String> {
    let (_, between) = header(line)?;
    let name = between.trim();
    let unquoted = ['"', '\''].iter().find_map(|q| name.strip_prefix(*q)?.strip_suffix(*q));
    Some(unquoted.unwrap_or(name).to_owned())
}
