//! What a pack offers the checks. Every capability is optional: a check asks
//! the file's pack and skips the file when its language has none (#44, #45).
//! Each capability's types live in its own module; each pack sets its own in
//! `<pack>/<capability>.rs`.
use super::{
    classes, dispatch, functions, gates, health, literals, mcp, modules, mutation, records, routes, seams, styles,
    testing, text,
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
    /// The descriptions an MCP server registers for its tools and prompts (`mcp-tools`).
    pub mcp: Option<&'static mcp::Mcp>,
    /// The routes of an HTTP API a file registers (`http-api`).
    pub routes: Option<&'static routes::Routes>,
}

/// What a check needs of a pack to read a file in its language: a capability,
/// or one optional part of it. A check declares its needs (`Check::reads`);
/// `docs/checks.md`'s table of languages and the report's list of skipped
/// languages are worked out from them, never from a pack's name (#89).
#[derive(Clone, Copy)]
pub struct Need {
    /// The capability's field in `Caps`, and the part's within it.
    pub name: &'static str,
    has: fn(&Caps) -> bool,
}

impl Need {
    /// Whether `caps` has it.
    pub fn met(self, caps: &Caps) -> bool {
        (self.has)(caps)
    }
    pub const FUNCTIONS: Need = Need { name: "functions", has: |c| c.functions.is_some() };
    pub const HEALTH: Need = Need { name: "health", has: |c| c.health.is_some() };
    pub const MODULES: Need = Need { name: "modules", has: |c| c.modules.is_some() };
    /// A file's node in the import graph, where a loop is a defect (`cycles`).
    pub const CYCLES: Need =
        Need { name: "modules.cycles", has: |c| c.modules.is_some_and(|m| m.module_id.is_some() && m.cycles) };
    /// Imports run when a function is called (`deferred-imports`).
    pub const LOCAL_IMPORTS: Need =
        Need { name: "modules.local", has: |c| c.modules.is_some_and(|m| m.local.is_some()) };
    /// Third-party packages (`dependencies`).
    pub const PACKAGES: Need =
        Need { name: "modules.packages", has: |c| c.modules.is_some_and(|m| m.packages.is_some()) };
    pub const TEXT: Need = Need { name: "text", has: |c| c.text.is_some() };
    pub const ENV_READS: Need = Need { name: "text.env_reads", has: |c| c.text.is_some_and(|t| t.env_reads.is_some()) };
    pub const HANDLERS: Need = Need { name: "text.handler", has: |c| c.text.is_some_and(|t| t.handler.is_some()) };
    pub const TESTING: Need = Need { name: "testing", has: |c| c.testing.is_some() };
    pub const ASSERTS: Need = Need { name: "testing.asserts", has: |c| c.testing.is_some_and(|t| t.asserts.is_some()) };
    pub const MOCKS: Need = Need { name: "testing.mocks", has: |c| c.testing.is_some_and(|t| t.mocks.is_some()) };
    pub const PROPERTY_RUNS: Need = Need { name: "testing.runs", has: |c| c.testing.is_some_and(|t| t.runs.is_some()) };
    pub const DISPATCH: Need = Need { name: "dispatch", has: |c| c.dispatch.is_some() };
    pub const GATES: Need = Need { name: "gates", has: |c| c.gates.is_some() };
    pub const SKIPS: Need = Need { name: "gates.skips", has: |c| c.gates.is_some_and(|g| g.skips.is_some()) };
    pub const READS: Need = Need { name: "gates.reads", has: |c| c.gates.is_some_and(|g| g.reads.is_some()) };
    pub const TEST_IMPORTS: Need =
        Need { name: "gates.imports", has: |c| c.gates.is_some_and(|g| g.imports.is_some()) };
    pub const RECORDS: Need = Need { name: "records", has: |c| c.records.is_some() };
    pub const SEAMS: Need = Need { name: "seams", has: |c| c.seams.is_some() };
    pub const STYLES: Need = Need { name: "styles", has: |c| c.styles.is_some() };
    pub const LITERALS: Need = Need { name: "literals", has: |c| c.literals.is_some() };
    pub const MCP: Need = Need { name: "mcp", has: |c| c.mcp.is_some() };
    pub const ROUTES: Need = Need { name: "routes", has: |c| c.routes.is_some() };
}
