//! What a pack offers the checks. Every capability is optional: a check asks
//! the file's pack and skips the file when its language has none (#44, #45).
//! Each capability's types live in its own module; each pack sets its own in
//! `<pack>/<capability>.rs`.
use super::{
    classes, dispatch, functions, gates, health, literals, modules, mutation, records, seams, styles, testing, text,
};

pub struct Caps {
    /// Where functions begin and end (`size`, `complexity`, `stubs`, …).
    pub functions: Option<&'static functions::Functions>,
    /// Decisions, boolean operators, nesting, stubs (`complexity`, `stubs`).
    pub health: Option<&'static health::Health>,
    /// What an import names (`layers`, `calls`, `cycles`, `deferred-imports`,
    /// `dependencies`).
    pub modules: Option<&'static modules::Modules>,
    /// Escape hatches, environment reads, error handlers (`escape-hatches`,
    /// `env`, `config-in-code`, `error-handling`).
    pub text: Option<&'static text::Text>,
    /// What a test is, and what it asserts (`test-count`, `test-assertions`,
    /// `test-sleeps`, `test-tautology`, `test-mirror`, `test-mocks`,
    /// `property-runs`).
    pub testing: Option<&'static testing::Testing>,
    /// Comparisons with a tag, and tables keyed by one (`tag-dispatch`).
    pub dispatch: Option<&'static dispatch::Dispatch>,
    /// What a test file reaches for (`dark-tests`, `source-pins`, `test-only-code`).
    pub gates: Option<&'static gates::Gates>,
    /// Where a bug that keeps the text may be planted (`mutate`, #42).
    pub mutation: Option<&'static mutation::Mutation>,
    /// Data shapes and the names of their fields (`shapes`).
    pub records: Option<&'static records::Records>,
    /// Abstractions, what implements them, and calls (`single-implementation`).
    pub seams: Option<&'static seams::Seams>,
    /// The literal values written in style objects (`style-literals`).
    pub styles: Option<&'static styles::Styles>,
    /// The strings, and objects of literals, written as values (`literals`).
    pub literals: Option<&'static literals::Literals>,
    /// Class-like types, their kinds and methods (the JSON inventory, #71).
    pub classes: Option<&'static classes::Classes>,
}
