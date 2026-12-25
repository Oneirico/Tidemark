//! Files, config, baseline, waivers, imported SARIF and LCOV, and the run.
pub mod baseline;
pub mod config;
pub mod coverage;
pub mod explain;
pub mod files;
pub mod health;
pub mod impact;
pub mod inventory;
pub mod languages;
pub mod overview;
pub mod renames;
pub mod run;
pub mod sarif;
pub mod schema;
pub mod uri;
pub mod waivers;

#[cfg(test)]
mod tests_components;
#[cfg(test)]
mod tests_hidden_unicode;
#[cfg(test)]
mod tests_stylesheets;

use std::fmt;

/// Every way the engine refuses to answer. Each says which file, and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// `.tidemark/config.json` is unreadable or wrong; one line per problem.
    Config(String),
    /// `.tidemark/baseline.json` is unreadable, malformed or of another version.
    Baseline(String),
    /// An `--import`ed SARIF file is unreadable or not SARIF 2.1.0.
    Sarif(String),
    /// A configured layer's LCOV file is missing, malformed or names no source (#92).
    Coverage(String),
    /// Reading or writing a file failed.
    Io(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Config(m) | Error::Baseline(m) | Error::Sarif(m) | Error::Coverage(m) | Error::Io(m) => {
                f.write_str(m)
            }
        }
    }
}

impl std::error::Error for Error {}
