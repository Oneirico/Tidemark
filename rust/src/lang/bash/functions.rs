//! The `functions` capability for this pack (see ../functions.rs).
use crate::lang::functions::Functions;

pub(in crate::lang) static CAP: Option<&Functions> = None;
