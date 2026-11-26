//! What a pack offers the checks. Every capability is optional: a check asks
//! the file's pack and skips the file when its language has none (#44, #45).
//! Each capability's types live in its own module; each pack sets its own in
//! `<pack>/<capability>.rs`.
use super::{dispatch, functions, health, modules, testing, text};

pub struct Caps {
    /// Where functions begin and end (`size`, `complexity`, `stubs`, …).
    pub functions: Option<&'static functions::Functions>,
    /// Decisions, boolean operators, nesting, stubs (`complexity`, `stubs`).
    pub health: Option<&'static health::Health>,
    /// What an import names (`layers`, `calls`, `cycles`).
    pub modules: Option<&'static modules::Modules>,
    /// Escape hatches, environment reads, error handlers (`escape-hatches`,
    /// `env`, `config-in-code`, `error-handling`).
    pub text: Option<&'static text::Text>,
    /// What a test is, and what it asserts (`test-*`, `dark-tests`, `source-pins`).
    pub testing: Option<&'static testing::Testing>,
    /// Comparisons with a tag, and tables keyed by one (`tag-dispatch`).
    pub dispatch: Option<&'static dispatch::Dispatch>,
}
