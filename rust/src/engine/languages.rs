//! Which languages each check reads (#89), worked out from what each check
//! declares it needs (`Check::reads`) and what each pack offers (`Caps`).
//! Printed by `tidemark languages` into `docs/checks.md`, where a test holds
//! it to this; and named in the report, for the languages a run met.
use std::collections::BTreeSet;

use crate::checks::context::SourceFile;
use crate::checks::{self, Check, Reads};
use crate::lang::{self, Pack};

/// Whether `check` reads files in `pack`'s language; None when it reads no
/// source file through a pack at all.
pub fn reads(check: &dyn Check, pack: &Pack) -> Option<bool> {
    match check.reads() {
        Reads::Code(needs) => Some(needs.iter().all(|n| n.met(&pack.caps))),
        Reads::NoSource => None,
    }
}

/// The Markdown table, a row per check that reads source and a column per
/// pack, then the checks that read none.
pub fn table() -> String {
    let packs = lang::packs();
    let mut lines = vec![
        format!("| Check | Needs | {} |", packs.iter().map(|p| p.id).collect::<Vec<_>>().join(" | ")),
        format!("|---|---|{}", "---|".repeat(packs.len())),
    ];
    let mut none = Vec::new();
    for check in checks::all() {
        let Reads::Code(needs) = check.reads() else {
            none.push(format!("`{}`", check.id()));
            continue;
        };
        let names: Vec<&str> = needs.iter().map(|n| n.name).collect();
        let needs = if names.is_empty() { "—".to_owned() } else { format!("`{}`", names.join("`, `")) };
        let cells: Vec<&str> =
            packs.iter().map(|p| if reads(*check, p) == Some(true) { "yes" } else { "**no**" }).collect();
        lines.push(format!("| `{}` | {needs} | {} |", check.id(), cells.join(" | ")));
    }
    lines.push(String::new());
    let sheets: Vec<String> =
        checks::all().iter().filter(|c| c.stylesheets()).map(|c| format!("`{}`", c.id())).collect();
    lines.push(format!(
        "The scripts of `.astro`, `.svelte` and `.vue` files are read as `javascript`; their markup, only by `hidden-unicode`, as text ([Component files](#component-files)). Stylesheets (`.css`, and the `<style>` blocks of those files and of `.html`) are no pack's, so they are in no column: only {} reads their styles.",
        sheets.join(", ")
    ));
    lines.push(String::new());
    lines.push(format!("No source file through a language: {}.", none.join(", ")));
    lines.push(String::new());
    lines.join("\n")
}

/// Per check that ran, the languages among `sources` it skipped, by pack id:
/// a check with no findings there did not look.
pub fn unread(ran: &[String], sources: &[SourceFile]) -> Vec<(&'static str, Vec<&'static str>)> {
    let present: BTreeSet<&'static str> = sources.iter().map(|f| f.pack.id).collect();
    let packs: Vec<&Pack> = lang::packs().iter().copied().filter(|p| present.contains(p.id)).collect();
    ran.iter()
        .filter_map(|id| checks::by_id(id))
        .filter_map(|c| {
            let skipped: Vec<&'static str> =
                packs.iter().filter(|p| reads(c, p) == Some(false)).map(|p| p.id).collect();
            (!skipped.is_empty()).then_some((c.id(), skipped))
        })
        .collect()
}

#[cfg(test)]
#[path = "tests_languages.rs"]
mod tests;
