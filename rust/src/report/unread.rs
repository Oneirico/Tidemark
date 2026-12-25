//! What a run could not judge, said in the text report so that no findings
//! there is not taken for clean.
use super::View;
use crate::engine::coverage::Shares;
use crate::engine::languages::unread;

// A layer that says no line's test leaves padding unjudged there (#106):
// said in the gate as well, so a pass never hides it.
pub(super) fn unmeasured_text(shares: &Shares) -> Vec<String> {
    let names: Vec<&str> = shares.layers.iter().filter(|l| !l.per_test).map(|l| l.name.as_str()).collect();
    if names.is_empty() {
        return Vec::new();
    }
    let names = names.join(", ");
    vec![format!(
        "
coverage/padded unmeasured in {names}: no per-test coverage (coverage.layers.<name>.tests)"
    )]
}

/// Once per run (#89): the checks that skipped a language the run read, so
/// no findings there is not taken for clean.
pub(super) fn unread_text(view: &View) -> Vec<String> {
    let skipped = unread(view.ran, view.inventory.unwrap_or_default());
    if skipped.is_empty() {
        return Vec::new();
    }
    let mut lines =
        vec!["\nnot read (the language's pack lacks what the check needs; docs/checks.md#languages)".to_owned()];
    lines.extend(skipped.into_iter().map(|(check, packs)| format!("  {check}: {}", packs.join(", "))));
    lines
}
