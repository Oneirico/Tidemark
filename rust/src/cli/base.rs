//! `--base <commit>` and `--changed` (#51–#53): judge against the mark at a
//! commit, or only the files that differ from it, through the read-only git
//! reader. Not yet rebuilt (#61, step 4).
use super::Args;
use crate::engine::Error;

pub(super) fn gate(_args: &Args) -> Result<u8, Error> {
    Err(Error::Config("--base and --changed are not rebuilt yet (#61)".to_owned()))
}
