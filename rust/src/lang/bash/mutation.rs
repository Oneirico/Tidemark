//! The `mutation` capability for shell (see ../mutation.rs): none, as in the
//! JavaScript. A script's tests run the script; the bug worth planting there
//! is an operator turned, which `mutate` plants in any language.
use crate::lang::mutation::Mutation;

pub(in crate::lang) static CAP: Option<&Mutation> = None;
