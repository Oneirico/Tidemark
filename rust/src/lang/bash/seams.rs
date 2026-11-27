//! The `seams` capability for this pack (see ../seams.rs): the shell has no
//! interfaces, and a function's callers are commands, not calls.
use crate::lang::seams::Seams;

pub(in crate::lang) static CAP: Option<&Seams> = None;
