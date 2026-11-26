//! `tidemark mutate` (#42): its arguments and its report. The work is in
//! `crate::mutate`. Not yet rebuilt (#61, step 4).
use std::path::Path;
use std::process::ExitCode;

pub(super) fn main(_argv: &[String], _cwd: &Path) -> ExitCode {
    eprintln!("tidemark: \"mutate\" is not rebuilt yet (#61)");
    ExitCode::from(2)
}
