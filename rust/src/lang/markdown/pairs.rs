//! Which backtick run closes which, and which `]` closes which `[`, found in
//! one pass each before the prose is read, so that a paragraph of unmatched
//! brackets or backticks costs a pass rather than a search from every one.
use std::collections::{BTreeMap, HashMap};

/// Opening run's offset → (closing run's offset, run length).
pub(super) type CodePairs = BTreeMap<usize, (usize, usize)>;
/// `[`'s offset → its `]`'s offset.
pub(super) type BracketPairs = BTreeMap<usize, usize>;

/// A run of backticks opens a code span closed by the next run of the same
/// length; a run with no such partner is text (CommonMark §6.1).
pub(super) fn code(bytes: &[u8]) -> CodePairs {
    let runs = runs(bytes);
    let next = next_of_length(&runs);
    let mut out = CodePairs::new();
    let mut k = 0;
    while let Some(&(at, n)) = runs.get(k) {
        let partner = next.get(k).copied().flatten();
        if let Some(&(close, _)) = partner.and_then(|j| runs.get(j)) {
            out.insert(at, (close, n));
        }
        // What a span holds opens nothing: carry on after its closing run.
        k = partner.map_or(k + 1, |j| j + 1);
    }
    out
}

/// Each run of backticks: its offset and length.
fn runs(bytes: &[u8]) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut i = 0;
    while let Some(&b) = bytes.get(i) {
        let n =
            if b == b'`' { bytes.get(i..).unwrap_or_default().iter().take_while(|&&c| c == b'`').count() } else { 0 };
        if n > 0 {
            out.push((i, n));
        }
        i += n.max(1);
    }
    out
}

/// For each run, the index of the next run of its length, found right to left.
fn next_of_length(runs: &[(usize, usize)]) -> Vec<Option<usize>> {
    let mut next = vec![None; runs.len()];
    let mut seen: HashMap<usize, usize> = HashMap::new();
    for (k, (_, n)) in runs.iter().enumerate().rev() {
        if let Some(slot) = next.get_mut(k) {
            *slot = seen.get(n).copied();
        }
        seen.insert(*n, k);
    }
    next
}

/// Brackets matched by nesting, skipping escaped ones and those in code spans.
pub(super) fn brackets(bytes: &[u8], code: &CodePairs) -> BracketPairs {
    let mut out = BracketPairs::new();
    let mut open: Vec<usize> = Vec::new();
    let mut i = 0;
    while let Some(&b) = bytes.get(i) {
        match b {
            b'\\' => i += 1,
            b'`' => {
                if let Some(&(close, n)) = code.get(&i) {
                    i = close + n - 1;
                }
            }
            b'[' => open.push(i),
            b']' => {
                if let Some(start) = open.pop() {
                    out.insert(start, i);
                }
            }
            _ => {}
        }
        i += 1;
    }
    out
}
