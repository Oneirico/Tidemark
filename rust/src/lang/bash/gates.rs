//! The `gates` capability for this pack (see ../gates.rs).
use crate::lang::gates::Gates;

pub(in crate::lang) static CAP: Option<&Gates> = None;
