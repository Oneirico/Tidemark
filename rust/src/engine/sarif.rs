//! STUB (engine-baseline agent). Any tool's SARIF 2.1.0, ratcheted (#23).
use std::path::{Path, PathBuf};

use crate::checks::finding::Finding;
use crate::engine::Error;
use crate::engine::config::Config;

pub struct Imported {
    pub findings: Vec<Finding>,
    /// `sarif:<driver>` of every run read, even one with no results.
    pub drivers: Vec<String>,
}

/// Read each `--import` file as findings relative to `root`.
pub fn import_sarif(_root: &Path, _paths: &[PathBuf], _config: &Config) -> Result<Imported, Error> {
    Err(Error::Sarif("stub".to_owned()))
}
