//! The baseline's merge driver (#90): three versions of the file — the common
//! ancestor, ours, theirs — merged key by key, with no scan of a half-merged
//! tree. Per key:
//!
//! - changed on one side only: that side (a removal, an `--accept-new` addition);
//! - lowered or removed on both: the lower, measure by measure (`measures`),
//!   an entry removed on either gone;
//! - a floor raised on both: the higher.
//!
//! The result is never weaker than either side. Anything else — both sides
//! raised an entry to different values, one raised it while the other lowered
//! it, or a floor fell — is a conflict: two reviewed decisions the driver will
//! not choose between. It is written with conflict markers, each side's lines
//! valid JSON as they stand, and the driver fails.
use std::collections::{BTreeMap, BTreeSet};

use super::{BASELINE_VERSION, Baseline, Entry, entry_member, floor_member};

/// A key both sides moved where neither move contains the other: ours, theirs.
pub type Conflict<T> = (Option<T>, Option<T>);

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Merged {
    /// Every key that merged cleanly.
    pub baseline: Baseline,
    pub entry_conflicts: BTreeMap<String, Conflict<Entry>>,
    pub floor_conflicts: BTreeMap<String, Conflict<u64>>,
    /// Entries lowered on both sides, merged to the lower of the two. The merged
    /// code may hold fewer still: under `baseline.strict` (#87) `check` fails
    /// until `tidemark baseline` lowers them.
    pub lowered_on_both: usize,
}

impl Merged {
    pub fn conflicts(&self) -> usize {
        self.entry_conflicts.len() + self.floor_conflicts.len()
    }
}

/// How a key merges: `Some(value)` (None = absent), or `None`, a conflict.
type Pick<T> = Option<Option<T>>;

/// Decides a key both sides moved, from the ancestor's, ours and theirs.
type Both<T> = fn(Option<&T>, Option<&T>, Option<&T>) -> Pick<T>;

/// One side moved, or both alike: no judgement needed. Else `both` decides.
fn pick<T: PartialEq + Clone>(o: Option<&T>, a: Option<&T>, b: Option<&T>, both: Both<T>) -> Pick<T> {
    if a == b || b == o {
        return Some(a.cloned());
    }
    if a == o {
        return Some(b.cloned());
    }
    both(o, a, b)
}

/// Whether `x` is the ancestor's entry lowered — fewer findings, a smaller
/// measure at a rank — or gone. An entry the ancestor did not have was added.
fn lowered(o: Option<&Entry>, x: Option<&Entry>) -> bool {
    let Some(o) = o else { return false };
    x.is_none_or(|x| o.m.is_some() == x.m.is_some() && !o.rose_to(x))
}

/// The same count and largest measure on both, but one side lists every
/// measure (#180) and the other, written by an older Tidemark, could not: one
/// decision, not two. Where the ancestor listed them both sides could, and the
/// one that no longer does has equal measures: a decision of its own.
fn one_decision(o: Option<&Entry>, a: Option<&Entry>, b: Option<&Entry>) -> bool {
    o.is_none_or(|o| o.ms.is_empty()) && a.zip(b).is_some_and(|(a, b)| a.alike_but_for_measures(b))
}

/// Both sides moved an entry: lowered on both, the lower; else a conflict.
fn both_entries(o: Option<&Entry>, a: Option<&Entry>, b: Option<&Entry>) -> Pick<Entry> {
    let clean = (lowered(o, a) && lowered(o, b)) || one_decision(o, a, b);
    clean.then(|| a.zip(b).map(|(a, b)| a.lower(b)))
}

/// Both sides moved a floor: raised (or added) on both, the higher; a floor
/// that fell or went is an `--accept-new` and conflicts with any other move.
fn both_floors(o: Option<&u64>, a: Option<&u64>, b: Option<&u64>) -> Pick<u64> {
    let was = o.unwrap_or(&0);
    match (a, b) {
        (Some(a), Some(b)) if a >= was && b >= was => Some(Some(*a.max(b))),
        _ => None,
    }
}

/// One object of the file merged key by key: the clean keys, and the conflicts.
fn merge_map<T: PartialEq + Clone>(
    [o, a, b]: [&BTreeMap<String, T>; 3],
    both: Both<T>,
) -> (BTreeMap<String, T>, BTreeMap<String, Conflict<T>>) {
    let keys: BTreeSet<&String> = [o, a, b].into_iter().flat_map(BTreeMap::keys).collect();
    let (mut clean, mut conflicts) = (BTreeMap::new(), BTreeMap::new());
    for k in keys {
        let (ko, ka, kb) = (o.get(k), a.get(k), b.get(k));
        match pick(ko, ka, kb, both) {
            Some(v) => clean.extend(v.map(|v| (k.clone(), v))),
            None => conflicts.extend([(k.clone(), (ka.cloned(), kb.cloned()))]),
        }
    }
    (clean, conflicts)
}

/// Merge `ours` and `theirs`, both descended from `base` (empty when the
/// file is new on both sides).
pub fn merge(base: &Baseline, ours: &Baseline, theirs: &Baseline) -> Merged {
    let (entries, entry_conflicts) = merge_map([&base.entries, &ours.entries, &theirs.entries], both_entries);
    let (floors, floor_conflicts) = merge_map([&base.floors, &ours.floors, &theirs.floors], both_floors);
    // Kept, and different on all three: `both_entries` took the lower.
    let lowered_on_both = entries
        .keys()
        .filter(|k| {
            let (o, a, b) = (base.entries.get(*k), ours.entries.get(*k), theirs.entries.get(*k));
            a.is_some() && b.is_some() && a != b && a != o && b != o
        })
        .count();
    Merged { baseline: Baseline { entries, floors }, entry_conflicts, floor_conflicts, lowered_on_both }
}

/// One member's line on each side, before commas; None where a side has none.
type Row = (Option<String>, Option<String>);

/// The rows of one object: clean keys on both sides, conflicts on theirs.
fn rows<T: Clone>(
    clean: &BTreeMap<String, T>,
    conflicts: &BTreeMap<String, Conflict<T>>,
    line: fn(&str, T) -> Result<String, serde_json::Error>,
) -> Result<Vec<Row>, serde_json::Error> {
    let mut all: BTreeMap<&String, Conflict<T>> =
        clean.iter().map(|(k, v)| (k, (Some(v.clone()), Some(v.clone())))).collect();
    all.extend(conflicts.iter().map(|(k, c)| (k, c.clone())));
    all.into_iter()
        .map(|(k, (a, b))| Ok((a.map(|a| line(k, a)).transpose()?, b.map(|b| line(k, b)).transpose()?)))
        .collect()
}

/// A comma after every member of a side but its last, so each side reads as JSON.
fn with_commas(rows: &mut [Row]) {
    for ours in [true, false] {
        let last = rows.iter_mut().rposition(|r| side(r, ours).is_some());
        for (i, r) in rows.iter_mut().enumerate() {
            if let Some(l) = side(r, ours).filter(|_| Some(i) != last) {
                l.push(',');
            }
        }
    }
}

fn side(r: &mut Row, ours: bool) -> Option<&mut String> {
    if ours { r.0.as_mut() } else { r.1.as_mut() }
}

/// Rows equal on both sides as they are; a run of differing rows as one hunk.
fn push_rows(out: &mut String, rows: &[Row]) {
    let mut hunk: (Vec<&str>, Vec<&str>) = (Vec::new(), Vec::new());
    let flush = |out: &mut String, hunk: &mut (Vec<&str>, Vec<&str>)| {
        if hunk.0.is_empty() && hunk.1.is_empty() {
            return;
        }
        out.push_str("<<<<<<< ours\n");
        hunk.0.drain(..).for_each(|l| out.push_str(&format!("    {l}\n")));
        out.push_str("=======\n");
        hunk.1.drain(..).for_each(|l| out.push_str(&format!("    {l}\n")));
        out.push_str(">>>>>>> theirs\n");
    };
    for (a, b) in rows {
        if a == b {
            flush(out, &mut hunk);
            if let Some(l) = a {
                out.push_str(&format!("    {l}\n"));
            }
        } else {
            hunk.0.extend(a.as_deref());
            hunk.1.extend(b.as_deref());
        }
    }
    flush(out, &mut hunk);
}

/// The file with conflict markers: the clean merge, and each conflicting key
/// as ours and theirs. Choosing either side of every hunk leaves a baseline
/// that reads; then `tidemark baseline` lowers it to the merged code.
pub fn conflicted(m: &Merged) -> Result<String, serde_json::Error> {
    let mut entries = rows(&m.baseline.entries, &m.entry_conflicts, |k, e| entry_member(k, &e))?;
    let mut floors = rows(&m.baseline.floors, &m.floor_conflicts, floor_member)?;
    with_commas(&mut entries);
    with_commas(&mut floors);
    let mut out = format!("{{\n  \"version\": {BASELINE_VERSION},\n  \"entries\": {{\n");
    push_rows(&mut out, &entries);
    if floors.is_empty() {
        out.push_str("  }\n}\n");
        return Ok(out);
    }
    out.push_str("  },\n  \"floors\": {\n");
    push_rows(&mut out, &floors);
    out.push_str("  }\n}\n");
    Ok(out)
}

#[cfg(test)]
mod tests;
