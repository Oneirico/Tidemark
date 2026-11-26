//! The `dispatch` capability for shell (see ../dispatch.rs): none. A script's
//! `case "$1" in` is how it reads its own command line, and `[ "$x" = a ]`
//! mostly reads the environment (`config-in-code`'s); shell has no interface
//! to route a vocabulary through, so the cure this check names does not exist.
use crate::lang::dispatch::Dispatch;

pub(in crate::lang) static CAP: Option<&Dispatch> = None;
