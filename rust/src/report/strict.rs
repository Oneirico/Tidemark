//! Strict mode (#87) in the text report: the entries that fell while the
//! committed mark still holds them, and the one command that lowers it.
use super::View;
use crate::engine::baseline::Fell;

// A long list is one command's work all the same.
const MAX_STALE: usize = 20;

/// Strict mode (#87): each entry that fell, then the one command that fixes it.
pub(super) fn stale_text(view: &View) -> Vec<String> {
    let n = view.shrunk.len();
    let mut lines = vec![format!(
        "  FAIL (strict): {n} baseline entr{} fell but the mark was not lowered:",
        if n == 1 { "y" } else { "ies" }
    )];
    lines.extend(view.shrunk.iter().take(MAX_STALE).map(|f| format!("    {} ({})", f.key, change(f))));
    if n > MAX_STALE {
        lines.push(format!("    …and {} more", n - MAX_STALE));
    }
    lines.push("  Run `tidemark baseline` and commit .tidemark/baseline.json (shrink-only).".to_owned());
    lines
}

/// How an entry fell: its file gone, its largest measure down, fewer findings,
/// or as many and the first of the smaller ones (#180) that is down.
fn change(f: &Fell) -> String {
    match (f.was.m, f.now.m) {
        _ if f.now.n == 0 => "gone".to_owned(),
        (Some(w), Some(m)) if m < w => format!("{w} -> {m}"),
        _ if f.now.n < f.was.n => format!("{} -> {}", f.was.n, f.now.n),
        // Equal measures now are not listed: each is the largest.
        _ => {
            let now = f.now.ms.iter().copied().chain(f.now.m.into_iter().cycle());
            let smaller = f.was.ms.iter().zip(now).find(|(w, m)| m < *w);
            smaller.map_or_else(|| format!("{} -> {}", f.was.n, f.now.n), |(w, m)| format!("{w} -> {m}"))
        }
    }
}
