//! A small glob: `**` crosses directories, `*` and `?` do not; a glob with no
//! slash matches a basename anywhere. Enough for the path lists a config names;
//! not a shell. Every other character is literal — there are no classes.

/// Whether repository-relative `path` (forward slashes) matches any of `globs`.
pub fn matches_any(path: &str, globs: &[String]) -> bool {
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

/// Backtracking match of the whole of `path`. Config globs and paths are
/// short, so the worst case of a pattern full of stars does not matter.
fn matches(pattern: &[char], path: &[char]) -> bool {
    match pattern {
        [] => path.is_empty(),
        // `**/` is zero or more whole directories.
        ['*', '*', '/', rest @ ..] => {
            matches(rest, path)
                || path
                    .iter()
                    .enumerate()
                    .any(|(i, c)| *c == '/' && path.get(i + 1..).is_some_and(|after| matches(rest, after)))
        }
        // `**` anywhere else is the rest, slashes included.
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

#[cfg(test)]
mod tests {
    use super::matches_any;

    fn m(path: &str, glob: &str) -> bool {
        matches_any(path, &[glob.to_owned()])
    }

    #[test]
    fn double_star_crosses_directories_single_star_does_not() {
        assert!(m("a/b/c/x.ts", "a/**/x.ts"));
        assert!(m("a/x.ts", "a/**/x.ts"), "`**/` is zero or more directories");
        assert!(!m("a/b/x.ts", "a/*.ts"));
        assert!(m("a/x.ts", "a/*.ts"));
        assert!(m("docs/a/b.md", "docs/**"));
        assert!(!m("docsx/a.md", "docs/**"));
    }

    #[test]
    fn a_bare_name_matches_a_basename_anywhere() {
        assert!(m("deep/in/conftest.py", "conftest.py"));
        assert!(m("conftest.py", "conftest.py"));
        assert!(m("src/x.test.ts", "*.test.*"));
        assert!(!m("src/x.ts", "*.test.*"));
        assert!(m("types/a.d.ts", "*.d.ts"));
        assert!(!m("a/conftest.py/b.py", "conftest.py"), "a basename, not a directory");
    }

    #[test]
    fn question_mark_is_one_character_but_not_a_slash() {
        assert!(m("a/b.ts", "a/?.ts"));
        assert!(!m("a/bc.ts", "a/?.ts"));
        assert!(!m("ab.ts", "a?b.ts"));
        assert!(!m("a/b.ts", "a?b.ts"));
    }

    #[test]
    fn everything_else_is_literal() {
        assert!(!m("abts", "a.ts"));
        assert!(m("a+b(1).ts", "a+b(1).ts"));
        assert!(!m("aab.ts", "a+b.ts"));
        assert!(m("[x].ts", "[x].ts"));
        assert!(!m("x.ts", "[x].ts"));
        assert!(!m("src/a.ts", "a.ts/"));
    }

    #[test]
    fn the_whole_path_must_match() {
        assert!(!m("src/a.tsx", "src/*.ts"));
        assert!(!m("x/src/a.ts", "src/*.ts"), "a glob with a slash is anchored at the root");
        assert!(!matches_any("a.ts", &[]));
        assert!(matches_any("a.ts", &["b.ts".to_owned(), "a.ts".to_owned()]));
    }
}
