//! What a check reports. A finding's `key` is line-independent: it names what
//! was found, never where, so moving code does not make old debt look new.
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    High,
    Medium,
    Low,
}

impl Severity {
    pub const ALL: [Severity; 3] = [Severity::High, Severity::Medium, Severity::Low];

    /// One step down: what a finding in tooling (dev scripts, CI) is worth.
    pub fn down(self) -> Severity {
        match self {
            Severity::High => Severity::Medium,
            Severity::Medium | Severity::Low => Severity::Low,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Severity::High => "high",
            Severity::Medium => "medium",
            Severity::Low => "low",
        }
    }
}

/// Where a file sits: shipped code, or tooling around it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Scope {
    #[default]
    Runtime,
    Tooling,
}

/// Set by the ratchet: inherited debt, or above the mark.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BaselineState {
    New,
    Unchanged,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Finding {
    pub check: String,
    pub rule: String,
    pub severity: Severity,
    pub file: String,
    /// 1-based; 0 when the finding is about the whole file.
    pub line: u32,
    pub key: String,
    pub scope: Scope,
    pub message: String,
    /// For a measured finding (a file's length): the measure the baseline keeps.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub measure: Option<u64>,
    /// May not be recorded wholesale by `--accept-new` (a leaked secret).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub no_accept: bool,
    /// Shown and baselined, never gating: a check that only reports (#93).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub advisory: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub baseline: Option<BaselineState>,
}

impl Finding {
    /// A finding with the fields every check sets; the rest at their defaults.
    pub fn new(
        check: &str,
        rule: &str,
        severity: Severity,
        file: &str,
        line: u32,
        key: &str,
        message: &str,
    ) -> Finding {
        Finding {
            check: check.to_owned(),
            rule: rule.to_owned(),
            severity,
            file: file.to_owned(),
            line,
            key: key.to_owned(),
            scope: Scope::Runtime,
            message: message.to_owned(),
            measure: None,
            no_accept: false,
            advisory: false,
            baseline: None,
        }
    }

    /// The baseline key: `check|rule|file|key`.
    pub fn baseline_key(&self) -> String {
        [self.check.as_str(), &self.rule, &self.file, &self.key].join("|")
    }

    /// Above the mark, and so gating; an advisory finding never is.
    pub fn is_new(&self) -> bool {
        self.baseline == Some(BaselineState::New) && !self.advisory
    }
}
