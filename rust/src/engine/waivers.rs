//! STUB (engine-files agent). `tidemark: allow <check> <reason>` on the line,
//! or alone on the line above, waives that check there.
use std::collections::BTreeMap;
use std::path::Path;

use crate::checks::context::SourceFile;
use crate::checks::finding::Finding;

pub struct Waived {
    pub kept: Vec<Finding>,
    /// `check/rule` → findings waived: the measure of whether a rule is wrong.
    pub waived: BTreeMap<String, u32>,
}

/// Drop the findings a reasoned waiver covers; add a `waivers/no-reason`
/// finding for each waiver without a reason. `files` are the run's; a finding
/// in another file (an imported tool's, in a YAML) is read from `root`.
pub fn apply_waivers(_root: &Path, findings: Vec<Finding>, _files: &[SourceFile]) -> Waived {
    Waived { kept: findings, waived: BTreeMap::new() }
}
