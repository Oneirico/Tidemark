//! Tidemark: a ratcheting quality gate (ADR-0001), rebuilt in Rust over
//! tree-sitter syntax trees (ADR-0003).
//!
//! The dependency points one way: cli → report → engine → checks → lang.
//! `lang` imports nothing of Tidemark's.
#![cfg_attr(
    test,
    allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)
)]

pub mod checks;
pub mod cli;
pub mod engine;
pub mod lang;
pub mod report;
