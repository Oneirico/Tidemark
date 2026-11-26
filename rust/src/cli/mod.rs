//! STUB (cli agent). Arguments, commands, exit codes: 0 clean · 1 findings
//! above the mark · 2 usage or config error.
use std::process::ExitCode;

pub fn main(_args: &[String]) -> ExitCode {
    ExitCode::from(2)
}
