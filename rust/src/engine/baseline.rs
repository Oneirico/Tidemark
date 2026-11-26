//! STUB (engine-baseline agent). The mark: the debt a repository already had.
use std::collections::BTreeMap;
use std::path::Path;

use crate::checks::finding::Finding;
use crate::engine::Error;

pub const BASELINE_VERSION: u32 = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Entry {
    /// How many findings the key had.
    pub n: u32,
    /// For a measured key, the largest measure.
    pub m: Option<u64>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Baseline {
    /// `check|rule|file|key` → entry.
    pub entries: BTreeMap<String, Entry>,
    /// `check|file|key` → a count that may not fall.
    pub floors: BTreeMap<String, u64>,
}

/// None when there is no file. A file that is not exactly a version-2 baseline
/// (a missing count, an unknown field, a negative or fractional number) is an error.
pub fn read_baseline(_path: &Path) -> Result<Option<Baseline>, Error> {
    Err(Error::Baseline("stub".to_owned()))
}

/// Sorted keys, two-space JSON, trailing newline; creates `.tidemark/`.
pub fn write_baseline(_path: &Path, _baseline: &Baseline) -> Result<(), Error> {
    Err(Error::Io("stub".to_owned()))
}

/// Set each finding's `baseline` state; return the keys of `was` that fell
/// (gone, fewer, or measuring less). `ran`: checks this run ran; entries of
/// others are left alone. None = every check ran.
pub fn compare(_findings: &mut [Finding], _was: Option<&Baseline>, _ran: Option<&[String]>) -> Vec<String> {
    Vec::new()
}

/// The entries to write: shrink-only unless `accept_new`; no baseline records everything.
pub fn next_entries(_findings: &[Finding], _was: Option<&Baseline>, _accept_new: bool, _ran: Option<&[String]>) -> BTreeMap<String, Entry> {
    BTreeMap::new()
}

/// A `fell` finding (state New) for every floor the run fell below; a missing measurement counts as 0.
pub fn compare_floors(_now: &BTreeMap<String, u64>, _was: Option<&Baseline>, _ran: Option<&[String]>) -> Vec<Finding> {
    Vec::new()
}

/// Floors to write: each rises to now; one falls only with `accept_new`.
pub fn next_floors(_now: &BTreeMap<String, u64>, _was: Option<&Baseline>, _accept_new: bool, _ran: Option<&[String]>) -> BTreeMap<String, u64> {
    BTreeMap::new()
}
