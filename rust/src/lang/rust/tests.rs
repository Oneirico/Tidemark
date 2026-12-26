//! The Rust grammar read against Rust source: valid code the released grammar
//! called a syntax error (#204), and the nearest code that is one. What each
//! capability finds is tested through the checks that use it.
use std::time::Duration;

use crate::lang::{RUST, parse};

/// Whether each text on its own is a syntax error.
fn broken(texts: &[&'static str]) -> Vec<&'static str> {
    let is_broken = |text: &&str| !parse(&RUST, "a.rs", text, Duration::from_secs(5)).issues.is_empty();
    texts.iter().copied().filter(is_broken).collect()
}

const VALID: &[&str] = &[
    // An attribute on a field of a struct pattern
    "fn f(s: S) { let S { a, #[cfg(unix)] b } = s; }",
    "fn f(s: S) { match s { S { #[allow(unused)] a, #[cfg(unix)] ref b, #[cfg(unix)] c: 3, .. } => {} } }",
    // A type of an `extern` block with a visibility, as wasm_bindgen reads it
    "extern \"C\" { pub type F; type G; pub(crate) type H; }",
    // A lifetime first among a trait object's bounds
    "type F = dyn 'static + Fn(u8) -> bool;",
    "fn f(x: Box<dyn 'static + Send + Fn(&str)>) {}",
    // Empty lists of generic parameters and arguments
    "fn g<>(c: &C<>) { g::<>() }",
    "type Hours = RangedI8<-25, 25>;",
    "fn f(x: *const u8) { x as *const Gray::<T>; }",
    "fn f() where (): Same<T> {}",
    "struct S<T> where T: Copy;",
    "fn f() { let g = |a: u8, b,| a; }",
    "fn f(a: u8, b: u32) -> bool { a as u32 <= b }",
    "fn f() { let x = str![\"a\"]; }",
    "fn f(k: K) { match k { raw @ (K::A | K::B) => g(raw) } }",
    "fn f() { m!(a ~ b => ~c); }",
];

const INVALID: &[&str] = &[
    "fn f(s: S) { let S { a, #[cfg(unix)] } = s; }",
    "fn f(s: S) { let S { a, #[cfg(unix)] .. } = s; }",
    "extern \"C\" { pub type; }",
    "type F = dyn + Fn(u8) -> bool;",
    "fn g<,>() {}",
    "fn f() { g::<,>() }",
    "type Hours = RangedI8<-, 25>;",
    "struct S<T> where T: Copy",
    "fn f() { let g = |,| 1; }",
    "fn f() { let g = |a,,| 1; }",
    "fn f(a: u8) -> bool { a as u32 <= }",
    "fn f(k: K) { match k { raw @ => 1 } }",
    "fn f() { crate::(); }",
];

#[test]
fn valid_rust_the_released_grammar_rejected_parses_clean() {
    assert_eq!(broken(VALID), Vec::<&str>::new());
}

#[test]
fn broken_rust_near_those_forms_is_still_an_error() {
    assert_eq!(broken(INVALID), INVALID);
}
