//! `duplication` (#40): a function's body copied into another function, in
//! the same file or another. Two copies drift apart: a fix reaches one, and
//! the bug stays in the other. Duplicated code is what agents add most, and
//! a native check sees it on every runner, with no tool to download.
//!
//! A body is its tokens as written, comments left out (`tokens`); a run of
//! `WIDTH` tokens is a shingle, and a pair of bodies is a copy when the
//! smaller has at least `minTokens` tokens and the other holds `minShare`
//! percent of its shingles. Only function bodies are read, so imports and
//! top-level tables never pair; literals are kept, so two tables of similar
//! literals differ; a shingle in many bodies is boilerplate and not counted
//! (`shingles::COMMON`). Test files and tests are not read: a test repeats
//! its setup on purpose. Nor is a file whose first lines say it is generated.
//!
//! One finding per pair, filed on the later copy (by path, then line), keyed
//! by the other copy's path and both functions' names, and a hash of the two
//! bodies' tokens: never a line, so moving either copy does not make it new.
//! Reads every file, so `--changed` skips it.
//!
//! Each side of a copy also goes out as `Copied`, not a finding: the health
//! score (`tidemark/health@2`) deducts for it on both functions (#95).
use serde_json::{Map, Value};

use super::context::{Ctx, SourceFile};
use super::fields::{Problems, integer};
use super::finding::{Finding, Severity};
use super::machine_written::generated;
use super::shingles::{self, Index, Shingles, fnv1a};
use super::size::line_of;
use super::{Check, Output};
use crate::lang::Span;
use crate::lang::functions::functions_of;
use crate::lang::testing::tests_of;

mod tokens;

#[cfg(test)]
mod tests;

pub struct Duplication;

const ID: &str = "duplication";
const KNOWN: &[&str] = &["minTokens", "minShare"];

/// Tokens per shingle: a shared run this long is a copied phrase, not a
/// common idiom (`if err != nil { return err }` is shorter).
const WIDTH: usize = 10;

/// jscpd's default, which adopters already know: a smaller body is a line or
/// two, cheaper to repeat than to name.
const MIN_TOKENS: u64 = 50;
/// A copy with a name or a literal changed still shares most of its runs.
const MIN_SHARE: u64 = 80;

struct Settings {
    min_tokens: usize,
    min_share: u64,
}

fn read(settings: &Map<String, Value>) -> Result<Settings, String> {
    let mut p = Problems::default();
    p.unknown(settings, KNOWN, "");
    let mut count = |key: &str, default: u64, range: (u64, u64)| match settings.get(key) {
        None => default,
        Some(v) => v.as_u64().filter(|n| (range.0..=range.1).contains(n)).unwrap_or_else(|| {
            p.add(key, &format!("must be an integer from {} to {}", range.0, range.1));
            default
        }),
    };
    let min_tokens = count("minTokens", MIN_TOKENS, (WIDTH as u64, u64::MAX));
    let min_share = count("minShare", MIN_SHARE, (1, 100));
    p.into_result(Settings { min_tokens: usize::try_from(min_tokens).unwrap_or(usize::MAX), min_share })
}

impl Check for Duplication {
    fn id(&self) -> &'static str {
        ID
    }
    fn title(&self) -> &'static str {
        "Code is written once"
    }
    fn description(&self) -> &'static str {
        "A function's body copied into another function: two copies drift apart. Tokens as written, comments left out; test files and generated files are not read."
    }
    fn reads(&self) -> super::Reads {
        super::Reads::Code(&[super::Need::FUNCTIONS])
    }
    fn per_file(&self) -> bool {
        false
    }
    fn validate(&self, settings: &Map<String, Value>) -> Result<(), String> {
        read(settings).map(|_| ())
    }
    fn settings(&self) -> Value {
        let mut tokens = integer(WIDTH as u64, "The fewest tokens the smaller body of a copy has to be reported.");
        let mut share = integer(1, "The share, in percent, of the smaller body's runs of tokens the other holds.");
        if let (Some(t), Some(s)) = (tokens.as_object_mut(), share.as_object_mut()) {
            t.insert("default".to_owned(), MIN_TOKENS.into());
            s.insert("default".to_owned(), MIN_SHARE.into());
            s.insert("maximum".to_owned(), 100.into());
        }
        serde_json::json!({ "minTokens": tokens, "minShare": share })
    }
    fn run(&self, ctx: &Ctx, settings: &Map<String, Value>) -> Vec<Output> {
        let Ok(s) = read(settings) else { return Vec::new() };
        let read: Vec<&SourceFile> = ctx
            .files
            .iter()
            .filter(|f| !f.is_test && f.pack.caps.functions.is_some() && !generated(f.raw.iter().map(String::as_str)))
            .collect();
        let bodies: Vec<Body> = ctx.each(&read, |f| bodies(f, s.min_tokens)).into_iter().flatten().collect();
        let mut out = Vec::new();
        for (a, b, _, share) in copies(&bodies, &s) {
            out.push(Output::Finding(finding(a, b, share)));
            // Both sides, for the health score: a fix that reaches one copy
            // leaves the other, whichever the finding is filed on.
            out.extend([a, b].map(|x| Output::Copied {
                file: x.rel.clone(),
                key: x.name.clone(),
                line: line_of(x.span.start_line),
                share,
            }));
        }
        out
    }
}

/// One function's body, large enough to be compared.
struct Body {
    rel: String,
    name: String,
    /// The whole definition: what nests in what.
    span: Span,
    tokens: usize,
    /// Stable: a hash of the body's tokens, for the key.
    hash: u64,
    shingles: Shingles,
}

impl Body {
    /// The same function, or one defined inside the other.
    fn nests(&self, other: &Body) -> bool {
        self.rel == other.rel && (inside(&self.span, &other.span) || inside(&other.span, &self.span))
    }
}

/// Each function of `file` with at least `min` tokens in its body, but a
/// test: one in a file that is not a test file (Rust's `#[cfg(test)]`).
fn bodies(file: &SourceFile, min: usize) -> Vec<Body> {
    let Some(tree) = file.parsed().tree.as_ref() else { return Vec::new() };
    let tests: Vec<Span> = tests_of(file.pack, tree, &file.text).iter().map(|t| Span::of(&t.node)).collect();
    let all = tokens::tokens(file);
    let mut out = Vec::new();
    for f in functions_of(file.pack, tree, &file.text) {
        let body = tokens::within(&all, &f.body);
        if body.len() < min.max(WIDTH) || tests.iter().any(|t| inside(&f.span, t)) {
            continue;
        }
        let hashes: Vec<u64> = body.iter().map(|t| t.hash).collect();
        let shingles = hashes.windows(WIDTH).map(hash_of).collect();
        out.push(Body {
            rel: file.rel.clone(),
            name: f.name,
            span: f.span,
            tokens: body.len(),
            hash: hash_of(&hashes),
            shingles,
        });
    }
    out
}

/// Whether `a` lies within `b`.
fn inside(a: &Span, b: &Span) -> bool {
    a.start_byte >= b.start_byte && a.end_byte <= b.end_byte
}

/// One stable hash of a run of hashes.
fn hash_of(run: &[u64]) -> u64 {
    fnv1a(&run.iter().flat_map(|h| h.to_le_bytes()).collect::<Vec<_>>())
}

/// A pair of bodies past `minShare`: the shingles they share, and the share.
type Pair<'b> = (&'b Body, &'b Body, usize, u64);

/// Each pair of bodies past `minShare`, but a function and one inside it.
fn candidates<'b>(bodies: &'b [Body], s: &Settings) -> Vec<Pair<'b>> {
    let sets: Vec<Shingles> = bodies.iter().map(|b| b.shingles.clone()).collect();
    let mut out = Vec::new();
    for ((a, b), shared) in Index::new(&sets).pairs() {
        let (Some(x), Some(y)) = (bodies.get(a), bodies.get(b)) else { continue };
        let share = shingles::containment(shared, x.shingles.len(), y.shingles.len());
        let pct = (share * 100.0).floor() as u64;
        if pct >= s.min_share && !x.nests(y) {
            out.push((x, y, shared, pct));
        }
    }
    out
}

/// The copies to report. Of pairs whose sides nest in each other's (a copied
/// function and the closure inside it), the one sharing most is kept, and of
/// those the tighter: one finding per copy.
fn copies<'b>(bodies: &'b [Body], s: &Settings) -> Vec<Pair<'b>> {
    let mut candidates = candidates(bodies, s);
    candidates.sort_by_key(|(x, y, shared, _)| (std::cmp::Reverse(*shared), x.tokens + y.tokens));
    let mut kept: Vec<Pair> = Vec::new();
    for c in candidates {
        let (x, y) = (c.0, c.1);
        let overlaps = |k: &Pair| (x.nests(k.0) && y.nests(k.1)) || (x.nests(k.1) && y.nests(k.0));
        if !kept.iter().any(overlaps) {
            kept.push(c);
        }
    }
    kept
}

/// The finding on the later of `a` and `b`, naming the earlier.
fn finding(a: &Body, b: &Body, share: u64) -> Finding {
    let place = |x: &Body| (x.rel.clone(), x.span.start_byte);
    let (here, there) = if place(a) > place(b) { (a, b) } else { (b, a) };
    let mut both = [here.hash, there.hash];
    both.sort_unstable();
    let bytes: Vec<u8> = both.iter().flat_map(|h| h.to_le_bytes()).collect();
    let key = format!("{} copies {}:{} #{:016x}", here.name, there.rel, there.name, fnv1a(&bytes));
    let line = u32::try_from(there.span.start_line.saturating_add(1)).unwrap_or(u32::MAX);
    let message = format!(
        "{} repeats {share}% of {} at {}:{line} ({} tokens): two copies drift apart, and a fix reaches only one. Name the shared code once and call it from both.",
        here.name,
        there.name,
        there.rel,
        here.tokens.min(there.tokens)
    );
    let at = u32::try_from(here.span.start_line.saturating_add(1)).unwrap_or(u32::MAX);
    Finding::new(ID, "copied", Severity::Medium, &here.rel, at, &key, &message)
}
