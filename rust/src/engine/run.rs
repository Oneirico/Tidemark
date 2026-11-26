//! STUB (cli agent). One run: config, files once, every enabled check, the
//! imports, the waivers, the tooling downgrade.
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::checks::finding::Finding;
use crate::engine::Error;
use crate::engine::config::Config;

#[derive(Clone, Debug, Default)]
pub struct RunOptions {
    /// `--only`: these checks and no others.
    pub only: Option<Vec<String>>,
    /// `--import`: SARIF files.
    pub imports: Vec<PathBuf>,
}

pub struct RunResult {
    pub config: Config,
    pub files: usize,
    pub findings: Vec<Finding>,
    pub waived: BTreeMap<String, u32>,
    /// Check ids that ran, `sarif:<driver>` for imports, and always `waivers`.
    pub ran: Vec<String>,
    /// `check|file|key` → value.
    pub floors: BTreeMap<String, u64>,
}

pub fn run_checks(_root: &Path, _options: &RunOptions) -> Result<RunResult, Error> {
    Err(Error::Config("stub".to_owned()))
}
