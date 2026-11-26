//! The `dispatch` capability for this pack (see ../dispatch.rs).
use crate::lang::dispatch::Dispatch;

pub(in crate::lang) static CAP: Option<&Dispatch> = None;
