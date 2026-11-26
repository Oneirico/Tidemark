//! STUB (engine-files agent). `.tidemark/config.json`; missing file = defaults.
use std::collections::BTreeMap;
use std::path::Path;

use crate::checks::finding::Severity;
use crate::engine::Error;

pub const CONFIG_DIR: &str = ".tidemark";
pub const CONFIG_FILE: &str = "config.json";
pub const BASELINE_FILE: &str = "baseline.json";

/// A check switched off (`false`), or on with its settings (`{}` or `true` = defaults).
#[derive(Clone, Debug, PartialEq)]
pub enum CheckSetting {
    Off,
    On {
        exclude: Vec<String>,
        /// Everything but `exclude`, already accepted by the check's `validate`.
        settings: serde_json::Map<String, serde_json::Value>,
    },
}

/// `sarif.<driver>`: how an imported tool's findings are read.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SarifSettings {
    pub severity: BTreeMap<String, Severity>,
    pub exclude: Vec<String>,
    pub no_accept: Option<bool>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    pub own_domains: Vec<String>,
    /// Defaults extended by the file, or replaced when its list starts with "!defaults".
    pub exclude: Vec<String>,
    pub tests: Vec<String>,
    pub tooling: Vec<String>,
    /// Only the checks the file names; an unnamed check is on with its defaults.
    pub checks: BTreeMap<String, CheckSetting>,
    pub sarif: BTreeMap<String, SarifSettings>,
    /// Kept as written until `mutate` is rebuilt (#61 step 4).
    pub mutate: serde_json::Value,
}

impl Config {
    /// The setting for `id`: what the file says, else on with defaults.
    pub fn check(&self, id: &str) -> CheckSetting {
        self.checks.get(id).cloned().unwrap_or(CheckSetting::On { exclude: Vec::new(), settings: serde_json::Map::new() })
    }
}

/// Read `root/.tidemark/config.json`. Unknown keys, at any depth, are refused,
/// as is a check id no check has.
pub fn load_config(_root: &Path) -> Result<Config, Error> {
    Err(Error::Config("stub".to_owned()))
}
