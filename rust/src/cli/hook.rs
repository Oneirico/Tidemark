//! `tidemark hook edit|stop`: Claude Code's hooks (#54). Not yet rebuilt (#61, step 4).
use std::path::Path;
use std::process::ExitCode;

pub(super) fn main(_argv: &[String], _cwd: &Path) -> ExitCode {
    eprintln!("tidemark: \"hook\" is not rebuilt yet (#61)");
    ExitCode::from(2)
}
