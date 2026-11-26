//! The `modules` capability for this pack (see ../modules.rs).
use crate::lang::modules::Modules;

pub(in crate::lang) static CAP: Option<&Modules> = None;
