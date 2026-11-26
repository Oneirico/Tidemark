//! The engine's glob (src/engine/glob.rs), for the checks that name files in
//! their settings. A copy, because a check may not import the engine (the
//! dependency points one way); one copy is to be moved below both.

/// Whether repository-relative `path` matches any of `globs`: `**` crosses
/// directories, `*` and `?` do not, and a glob with no slash is a basename.
pub(in crate::checks) fn matches_any(path: &str, globs: &[String]) -> bool {
    let path: Vec<char> = path.chars().collect();
    globs.iter().any(|g| {
        let mut pattern: Vec<char> = Vec::new();
        if !g.contains('/') {
            pattern.extend("**/".chars());
        }
        pattern.extend(g.chars());
        matches(&pattern, &path)
    })
}

fn matches(pattern: &[char], path: &[char]) -> bool {
    match pattern {
        [] => path.is_empty(),
        ['*', '*', '/', rest @ ..] => {
            matches(rest, path)
                || path
                    .iter()
                    .enumerate()
                    .any(|(i, c)| *c == '/' && path.get(i + 1..).is_some_and(|after| matches(rest, after)))
        }
        ['*', '*', rest @ ..] => (0..=path.len()).any(|i| path.get(i..).is_some_and(|after| matches(rest, after))),
        ['*', rest @ ..] => {
            let run = path.iter().take_while(|c| **c != '/').count();
            (0..=run).any(|i| path.get(i..).is_some_and(|after| matches(rest, after)))
        }
        ['?', rest @ ..] => match path {
            [c, after @ ..] if *c != '/' => matches(rest, after),
            _ => false,
        },
        [p, rest @ ..] => match path {
            [c, after @ ..] if c == p => matches(rest, after),
            _ => false,
        },
    }
}
