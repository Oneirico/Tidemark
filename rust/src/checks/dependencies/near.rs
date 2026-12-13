//! `near-miss` (#86): two direct dependencies of one registry, anywhere in
//! the repository, one typing slip apart (`reqeusts` beside `requests`). A
//! slip installs whatever someone registered under the wrong name, which is
//! what typosquatting counts on. Read offline: the registry is the Action's
//! to ask (docs/action.md), never the binary's.
//!
//! A slip is one changed character (not a digit for a digit: `boto2` and
//! `boto3` are versions), two neighbours swapped, or one character added or
//! dropped inside the name. One added at either end is not: `vue` and `vuex`,
//! `react` and `preact`, `attr` and `attrs` are families, not typos. Two real
//! packages a slip apart (`pg` and `pq`) are listed under `alike` with the
//! reason both are meant.
use std::collections::BTreeMap;

use super::ID;
use super::index::{Index, normal};
use crate::checks::context::Ctx;
use crate::checks::fields::{Object, Problems};
use crate::checks::finding::{Finding, Severity};
use crate::lang::packages::Registry;

pub(super) const KEYS: &[&str] = &["names", "because"];

/// A pair both meant, as written in the config.
pub(super) type Alike = (String, String);

/// An `alike` entry: exactly two names and the reason, which people read.
pub(super) fn alike(p: &mut Problems, object: &Object, at: &str) -> Option<Alike> {
    p.unknown(object, KEYS, at);
    let names = p.required(object, "names", at);
    p.present(object, "because", at)?;
    match names.as_slice() {
        [a, b] => Some((a.clone(), b.clone())),
        _ => {
            p.add(&format!("{at}.names"), "must name exactly two packages");
            None
        }
    }
}

/// Whether `a` and `b` are one slip apart (see the module's comment).
pub(super) fn one_slip(a: &str, b: &str) -> bool {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    if a.len() == b.len() {
        let differ: Vec<usize> = (0..a.len()).filter(|&i| a.get(i) != b.get(i)).collect();
        return match differ.as_slice() {
            [i] => !(a.get(*i).is_some_and(char::is_ascii_digit) && b.get(*i).is_some_and(char::is_ascii_digit)),
            [i, j] => *j == i + 1 && a.get(*i) == b.get(*j) && a.get(*j) == b.get(*i),
            _ => false,
        };
    }
    let (short, long) = if a.len() < b.len() { (a, b) } else { (b, a) };
    if long.len() != short.len() + 1 || short.len() < 2 {
        return false;
    }
    (1..long.len() - 1).any(|i| long.iter().take(i).chain(long.iter().skip(i + 1)).eq(short.iter()))
}

/// One finding per pair a slip apart, in the first manifest (by path) that
/// declares either; the key is the pair, sorted.
pub(super) fn near_misses(ctx: &Ctx, index: &Index, alike: &[Alike]) -> Vec<Finding> {
    let mut names: BTreeMap<Registry, BTreeMap<String, &str>> = BTreeMap::new();
    let mut read: Vec<_> = index.manifests.iter().filter(|m| ctx.others.binary_search(&m.rel).is_ok()).collect();
    read.sort_by(|a, b| a.rel.cmp(&b.rel));
    for m in read {
        let of = names.entry(m.registry).or_default();
        for dep in &m.deps {
            of.entry(normal(m.registry, dep)).or_insert(m.rel.as_str());
        }
    }
    names.iter().flat_map(|(registry, of)| pairs(*registry, of, alike)).collect()
}

/// The pairs one slip apart among one registry's names, less those allowed.
fn pairs(registry: Registry, of: &BTreeMap<String, &str>, alike: &[Alike]) -> Vec<Finding> {
    let allowed = |a: &str, b: &str| {
        alike.iter().any(|(x, y)| {
            let (x, y) = (normal(registry, x), normal(registry, y));
            (x == a && y == b) || (x == b && y == a)
        })
    };
    let all: Vec<(&String, &&str)> = of.iter().collect();
    let mut out = Vec::new();
    for (i, (a, at_a)) in all.iter().enumerate() {
        let near = all.iter().skip(i + 1).filter(|(b, _)| one_slip(a, b) && !allowed(a, b));
        out.extend(near.map(|(b, at_b)| finding(a, b, at_a, at_b)));
    }
    out
}

fn finding(a: &str, b: &str, at_a: &str, at_b: &str) -> Finding {
    let file = at_a.min(at_b);
    let elsewhere = if at_a == at_b { String::new() } else { format!(" ({a} in {at_a}, {b} in {at_b})") };
    let message = format!(
        "declares {a} and {b}, one slip apart{elsewhere}: a typo installs whatever is registered under the wrong name — fix it, or list the pair under `alike` with the reason both are meant"
    );
    Finding::new(ID, "near-miss", Severity::Medium, file, 0, &format!("{a}~{b}"), &message)
}
