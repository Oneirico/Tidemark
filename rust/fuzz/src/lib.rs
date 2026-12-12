//! What the fuzz targets share: a scratch root on disk for the readers that
//! take a path, and a full run over files held in memory.
use std::collections::BTreeMap;
use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use tidemark::engine::config::{Config, load_config};
use tidemark::engine::run::{RunOptions, RunResult, Tree, run_with};

/// A directory of this process's own, made once: libFuzzer runs one input at
/// a time, so each target may overwrite what it put there.
pub fn scratch() -> &'static Path {
    static DIR: OnceLock<PathBuf> = OnceLock::new();
    DIR.get_or_init(|| {
        let dir = std::env::temp_dir().join(format!("tidemark-fuzz-{}", std::process::id()));
        made(&dir.join(".tidemark"));
        dir
    })
}

/// A target with nowhere to write cannot fuzz anything: stop, loudly.
fn made(dir: &Path) {
    if let Err(e) = std::fs::create_dir_all(dir) {
        unreachable!("cannot make {}: {e}", dir.display());
    }
}

/// The config of an empty repository: every check on, with its defaults.
pub fn defaults() -> Config {
    let empty = std::env::temp_dir().join(format!("tidemark-fuzz-empty-{}", std::process::id()));
    made(&empty);
    match load_config(&empty) {
        Ok(config) => config,
        Err(e) => unreachable!("the empty config is refused: {e}"),
    }
}

/// Every check `config` enables over `blobs`, on one thread. A run may refuse
/// (an error is an answer); it must not panic or hang.
pub fn run(config: Config, blobs: &BTreeMap<String, Vec<u8>>) -> Option<RunResult> {
    let options = RunOptions { threads: NonZeroUsize::new(1), ..RunOptions::default() };
    run_with(scratch(), config, Tree::Memory(blobs), &options).ok()
}

/// One file, at `path`, holding `text`.
pub fn one(path: &str, text: &[u8]) -> BTreeMap<String, Vec<u8>> {
    BTreeMap::from([(path.to_owned(), text.to_vec())])
}
