//! The `health` capability for this pack (see ../health.rs).
use crate::lang::health::Health;

pub(in crate::lang) static CAP: Option<&Health> = None;
