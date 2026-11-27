//! Fenced code copied from a source file: a block whose shingles one source
//! file mostly holds. The blocks are few and the source is large, so the
//! blocks are indexed and each source file is read once against them.
//!
//! A block shows how to run a script, or what it prints, as often as it
//! copies one, and the script says the same in its usage comment or string:
//! so a source file's comments are left out, and a block whose fence names a
//! language is compared only with files in it (a `bash` block that runs a
//! `.mjs` script copies none of it).
use std::collections::BTreeSet;

use super::{Doc, ID, mirrored};
use crate::checks::context::{Ctx, SourceFile};
use crate::checks::finding::{Finding, Severity};
use crate::checks::shingles::{self, Index, Shingles};
use crate::lang::markdown::Kind;
use crate::lang::{Pack, pack_of_fence};

use super::settings::Mirror;

/// A block shorter than this many shingles (eleven words) is a usage line or
/// a signature, which a document may show.
const MIN_SHINGLES: usize = 4;

/// The share of a block one source file must hold for the block to be a copy.
const CONTAINMENT: f64 = 0.5;

struct Block<'d> {
    doc: &'d str,
    line: u32,
    /// The language its fence names, if it names one.
    pack: Option<&'static Pack>,
    shingles: Shingles,
}

pub(super) fn copied(ctx: &Ctx, docs: &[Doc], list: &[Mirror], used: &mut [bool]) -> Vec<Finding> {
    let blocks = blocks_of(docs);
    if blocks.is_empty() {
        return Vec::new();
    }
    let best = best_sources(ctx, &blocks);
    let mut seen: BTreeSet<(&str, &str)> = BTreeSet::new();
    let mut out = Vec::new();
    for (block, (n, source)) in blocks.iter().zip(best) {
        let Some(source) = source else { continue };
        let share = shingles::containment(n, block.shingles.len(), block.shingles.len());
        if share < CONTAINMENT || !seen.insert((block.doc, source)) || mirrored(list, used, source, block.doc) {
            continue;
        }
        let pct = (share * 100.0).round();
        let message = format!(
            "this code block is {pct}% {source}: the copy drifts from the code. Link to the source, or show a smaller example."
        );
        let key = format!("copies {source}");
        out.push(Finding::new(ID, "copied-code", Severity::Low, block.doc, block.line, &key, &message));
    }
    out
}

/// Every code block of a document that is not a template, long enough to compare.
fn blocks_of<'d>(docs: &'d [Doc]) -> Vec<Block<'d>> {
    docs.iter()
        .filter(|d| !d.template)
        .flat_map(|d| {
            d.doc.blocks.iter().filter_map(|b| {
                let Kind::Code { info, .. } = &b.kind else { return None };
                Some(Block {
                    doc: d.rel,
                    line: b.lines.start,
                    pack: info.as_deref().and_then(pack_of_fence),
                    shingles: shingles::shingles(&shingles::words(&b.text)),
                })
            })
        })
        .filter(|b| b.shingles.len() >= MIN_SHINGLES)
        .collect()
}

/// Per block, how much of it the source file that holds the most of it
/// holds, and that file; the first file on a tie.
fn best_sources<'c>(ctx: &'c Ctx, blocks: &[Block]) -> Vec<(usize, Option<&'c str>)> {
    let sets: Vec<Shingles> = blocks.iter().map(|b| b.shingles.clone()).collect();
    let index = Index::new(&sets);
    // A test that holds a document's example pins the copy to the code
    // rather than letting it drift, so only what the tests test is compared.
    let files: Vec<&SourceFile> = ctx.files.iter().filter(|f| !f.is_test).collect();
    let shared = ctx.each(&files, |f| index.shared_with(&shingles::shingles(&shingles::words(&f.code().join("\n")))));
    let mut best: Vec<(usize, Option<&str>)> = vec![(0, None); blocks.len()];
    for (file, counts) in files.iter().zip(&shared) {
        for (block, n) in counts {
            let other = blocks.get(*block).and_then(|b| b.pack).is_some_and(|p| p.id != file.pack.id);
            if other {
                continue;
            }
            if let Some(b) = best.get_mut(*block).filter(|b| *n > b.0) {
                *b = (*n, Some(file.rel.as_str()));
            }
        }
    }
    best
}
