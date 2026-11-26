//! The `mutation` capability for Rust (see ../mutation.rs): none yet. A
//! statement guarded by `if false { … }` often stops compiling — a value it
//! moved is used after, a `?` changes type — and a mutant the compiler refuses
//! tells nothing; `mutate` still turns operators in Rust.
use crate::lang::mutation::Mutation;

pub(in crate::lang) static CAP: Option<&Mutation> = None;
