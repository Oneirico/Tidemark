//! The `health` capability for this pack (see ../health.rs): none. Shell has
//! no `functions` capability to measure, and no idiom for "not implemented";
//! its TODO markers and placeholder text are found without one.
use crate::lang::health::Health;

pub(in crate::lang) static CAP: Option<&Health> = None;
