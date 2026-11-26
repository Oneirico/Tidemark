//! STUB (engine-files agent). Which files a run looks at, read once.
use std::path::Path;

use crate::checks::context::SourceFile;
use crate::engine::Error;
use crate::engine::config::Config;

/// Every source file under `root` that a pack reads and the config does not
/// exclude, sorted by `rel`.
pub fn collect_files(_root: &Path, _config: &Config) -> Result<Vec<SourceFile>, Error> {
    Ok(Vec::new())
}
