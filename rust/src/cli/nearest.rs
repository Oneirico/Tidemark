//! The known names nearest to one that is not known: for a mistyped command,
//! option or check. `dependencies` compares names too (`near.rs`), by another
//! rule: there a letter added at an end is a family (`vue`, `vuex`) and must
//! not match; here (`check`, `checks`) it is the likeliest slip.

/// No more than this many are named: a longer list is no suggestion.
const MOST: usize = 3;

/// Edits that turn `a` into `b`: a character added, dropped or changed, or
/// two neighbours swapped.
fn distance(a: &str, b: &str) -> usize {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let at = |row: &[usize], i: usize| row.get(i).copied().unwrap_or(usize::MAX / 2);
    let mut before: Vec<usize> = Vec::new();
    let mut last: Vec<usize> = (0..=b.len()).collect();
    for (i, x) in a.iter().enumerate() {
        let mut row = vec![i + 1];
        for (j, y) in b.iter().enumerate() {
            let mut least = (at(&last, j + 1) + 1).min(at(&row, j) + 1).min(at(&last, j) + usize::from(x != y));
            let swapped = i.checked_sub(1).and_then(|i| a.get(i)) == Some(y)
                && j.checked_sub(1).and_then(|j| b.get(j)) == Some(x);
            if swapped {
                least = least.min(at(&before, j - 1) + 1);
            }
            row.push(least);
        }
        before = std::mem::replace(&mut last, row);
    }
    at(&last, b.len())
}

/// How far a name may be and still be meant: a third of what was typed, so a
/// word of one or two letters is near nothing but itself in another case.
fn allowed(word: &str) -> usize {
    (word.chars().count() / 3).min(3)
}

/// The names nearest to `word`, when any is near enough. Case and leading
/// dashes are not compared: `-Root` is `--root`.
pub(super) fn nearest<'a>(word: &str, known: &[&'a str]) -> Vec<&'a str> {
    let bare = |s: &str| s.trim_start_matches('-').to_lowercase();
    let word = bare(word);
    let near: Vec<(usize, &str)> =
        known.iter().map(|k| (distance(&word, &bare(k)), *k)).filter(|(d, _)| *d <= allowed(&word)).collect();
    let least = near.iter().map(|(d, _)| *d).min();
    near.into_iter().filter(|(d, _)| Some(*d) == least).map(|(_, k)| k).take(MOST).collect()
}

/// What joins an unknown name to where the list is: `; did you mean a, b or c?`,
/// or a semicolon when nothing is near.
pub(super) fn did_you_mean(near: &[&str]) -> String {
    match near {
        [] => ";".to_owned(),
        [one] => format!("; did you mean {one}?"),
        [most @ .., last] => format!("; did you mean {} or {last}?", most.join(", ")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_edits_and_a_swap_as_one() {
        for (a, b, n) in
            [("size", "size", 0), ("siez", "size", 1), ("siz", "size", 1), ("", "abc", 3), ("ca", "abc", 3)]
        {
            assert_eq!((distance(a, b), distance(b, a)), (n, n), "{a} {b}");
        }
    }

    #[test]
    fn names_the_nearest_and_every_one_as_near() {
        let known = ["check", "checks", "report", "--root", "mcp"];
        assert_eq!(nearest("chekc", &known), ["check"]);
        assert_eq!(nearest("reprot", &known), ["report"]);
        assert_eq!(nearest("-Root", &known), ["--root"]);
        assert_eq!(nearest("MCP", &known), ["mcp"]);
        assert_eq!(nearest("abcx", &["abcd", "abce", "zzzz"]), ["abcd", "abce"]);
    }

    #[test]
    fn a_word_near_nothing_names_nothing() {
        let known = ["init", "check", "mcp", "size"];
        for word in ["lint", "cp", "x", "", "--", "deploy"] {
            assert!(nearest(word, &known).is_empty(), "{word}");
        }
        assert_eq!(did_you_mean(&[]), ";");
        assert_eq!(did_you_mean(&["a", "b", "c"]), "; did you mean a, b or c?");
    }
}
