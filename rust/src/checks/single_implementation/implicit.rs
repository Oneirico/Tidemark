//! What implements an abstraction without naming it (`Seams::members`, Go's
//! interfaces): every type whose members, gathered across every file and
//! through what it embeds, include all of the abstraction's own. Names are
//! bare and methods match by name, so this finds more implementations than
//! there are, never fewer of those it can see: the check stays silent sooner.
use std::collections::{BTreeMap, BTreeSet};

use super::{Declared, Parsed};
use crate::lang::seams::{Implements, Member};

#[derive(Default)]
struct Own {
    methods: BTreeSet<String>,
    embeds: BTreeSet<String>,
}

/// Adds to `implemented`, for each abstraction with members, each other type
/// that has them all. A type that is itself an abstraction is built on it: it
/// counts as many. A type the code also names (an assertion) is one
/// implementation, not two.
pub(super) fn add(files: &[Parsed], declared: &Declared, implemented: &mut BTreeMap<String, Vec<Implements>>) {
    let types = gather(files);
    let full: BTreeMap<&str, BTreeSet<&str>> = types.keys().map(|t| (t.as_str(), methods(t, &types))).collect();
    for seam in declared.keys() {
        let Some(need) = full.get(seam).filter(|n| !n.is_empty()) else { continue };
        let known = implemented.entry((*seam).to_owned()).or_default();
        let found = full.iter().filter(|(by, has)| *by != seam && need.is_subset(has)).map(|(by, _)| *by);
        let new: Vec<&str> = found.filter(|by| !known.iter().any(|k| k.by == *by)).collect();
        known.extend(new.into_iter().map(|by| Implements {
            seam: (*seam).to_owned(),
            by: by.to_owned(),
            open: declared.contains_key(by),
            object: false,
        }));
    }
}

/// Every type's own members, from every file whose pack reads them.
fn gather(files: &[Parsed]) -> BTreeMap<String, Own> {
    let mut types: BTreeMap<String, Own> = BTreeMap::new();
    for p in files {
        let Some(members) = p.seams.members else { continue };
        for node in &p.nodes {
            for (ty, member) in members(*node, &p.file.text) {
                let own = types.entry(ty).or_default();
                match member {
                    Member::Method(m) => own.methods.insert(m),
                    Member::Embeds(e) => own.embeds.insert(e),
                };
            }
        }
    }
    types
}

/// Every method `ty` has: its own, and those of what it embeds, at any depth.
fn methods<'a>(ty: &'a str, types: &'a BTreeMap<String, Own>) -> BTreeSet<&'a str> {
    let mut out = BTreeSet::new();
    let mut seen = BTreeSet::new();
    let mut stack = vec![ty];
    while let Some(at) = stack.pop() {
        let Some(own) = types.get(at).filter(|_| seen.insert(at)) else { continue };
        out.extend(own.methods.iter().map(String::as_str));
        stack.extend(own.embeds.iter().map(String::as_str));
    }
    out
}
