//! STUB (cli agent). How a run is shown: text for a person, JSON for a
//! scorecard, SARIF 2.1.0 for code scanning.
use std::collections::BTreeMap;

use crate::checks::finding::Finding;

/// Everything a format needs. `findings` carry their baseline state.
pub struct View<'a> {
    pub root: &'a str,
    pub version: &'a str,
    pub files: usize,
    pub findings: &'a [Finding],
    pub ran: &'a [String],
    pub waived: &'a BTreeMap<String, u32>,
    /// Baseline entries that fell.
    pub shrunk: usize,
    /// `check`: show only what is above the mark, and say FAIL.
    pub gating: bool,
}

pub fn text(_view: &View) -> String {
    String::new()
}

pub fn json(_view: &View) -> String {
    String::new()
}

pub fn sarif(_view: &View) -> String {
    String::new()
}
